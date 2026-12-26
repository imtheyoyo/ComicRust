//! Base de livres ComicRack sur MySQL — lecture (ce module) et, sur demande explicite
//! de l'interface seulement, écriture de fiches ([`write`]).
//!
//! Schéma créé par ComicRack CE (`ComicStorageMySql.CreateTables`) :
//!
//! ```sql
//! create table changes (id varchar(40) primary key, update_counter bigint, delete_counter bigint);
//! create table comics  (id varchar(40) primary key, update_counter bigint, data mediumtext);
//! ```
//!
//! `comics.id` est l'identifiant du livre (le même que les `<Id>` des listes `.cbl`) et
//! `comics.data` sa fiche XML complète (`<ComicBook Id=".." File="..">…`), identique à un
//! `<Book>` de `ComicDB.xml`. Hors de [`write::update_books`], ComicRust ne fait que
//! des `SELECT`.
//!
//! **Suivi des modifications** (comme `ComicStorageBaseSql.Refresh`) : la table `changes`
//! a une seule ligne dont `update_counter` augmente à chaque écriture d'un livre (le
//! livre reçoit la nouvelle valeur dans `comics.update_counter`) et `delete_counter` à
//! chaque suppression. Il suffit donc de relire les livres dont le compteur dépasse le
//! dernier vu, et la liste des identifiants quand `delete_counter` a changé.
//! Par sécurité, toutes les `FULL_CHECK` la liste complète `id, update_counter` est en plus
//! comparée à celle connue : un livre écrit sans que le compteur bouge est rattrapé.

mod config;
pub mod fiches;
pub mod write;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use mysql::prelude::Queryable;
use mysql::{Conn, OptsBuilder};

pub use config::{Cadre, DbConfig, LECTURE_SEULE};
pub use fiches::{preparer_deplacement, verifier_droits_fiches, EcritureFiches};
pub use write::{
    delete_books, net_datetime, net_datetime_utc, patch_comic_book_xml, update_books, BookEdit, Change, DeleteReport,
    FileState, Value, WriteReport, Written,
};

use crate::cbl::ReadingList;
use crate::chemins::{CheminLivre, Conversion, EtatChemin};
use crate::library::LibraryBook;
use crate::Error;

/// Avancement du chargement (lu depuis l'interface).
#[derive(Debug, Default)]
pub struct LoadProgress {
    pub total: AtomicUsize,
    pub done: AtomicUsize,
}

impl LoadProgress {
    pub fn get(&self) -> (usize, usize) {
        (self.done.load(Ordering::Relaxed), self.total.load(Ordering::Relaxed))
    }
}

/// Livres de la base, indexés par identifiant.
#[derive(Debug, Default, Clone)]
pub struct ComicDatabase {
    pub books: Vec<LibraryBook>,
    by_id: HashMap<String, usize>,
    /// Fiches illisibles (XML invalide) : ignorées mais comptées.
    pub unreadable: usize,
    /// Compteurs de la table `changes` au moment de la lecture.
    pub counters: Counters,
    /// `comics.update_counter` de chaque ligne (identifiant en minuscules), fiches
    /// illisibles comprises.
    pub rows: HashMap<String, i64>,
    /// Base ComicRack lue avec une table de correspondance ([`Cadre`]) : chemin d'origine et état du
    /// fichier de chaque livre (identifiant en minuscules). Vide sinon.
    chemins: HashMap<String, CheminLivre>,
}

/// Intervalle de la vérification complète.
pub const FULL_CHECK: Duration = Duration::from_secs(60);

/// `changes.update_counter` et `changes.delete_counter`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counters {
    pub update: i64,
    pub delete: i64,
}

/// Modifications faites dans ComicRack depuis la dernière lecture.
#[derive(Debug, Default, Clone)]
pub struct Changes {
    /// Livres ajoutés ou modifiés (fiche complète).
    pub updated: Vec<LibraryBook>,
    /// Identifiants encore présents (seulement si des livres ont été supprimés).
    pub present: Option<HashSet<String>>,
    pub counters: Counters,
    /// `update_counter` des lignes relues.
    pub rows: Vec<(String, i64)>,
    /// Chemins des livres de `updated` (voir [`ComicDatabase::chemin`]) : identifiant en minuscules.
    pub chemins: HashMap<String, CheminLivre>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.updated.is_empty() && self.present.is_none() && self.rows.is_empty()
    }

    fn convertir(&mut self, conv: &mut Conversion) {
        for b in &mut self.updated {
            if let Some(c) = conv.convertir_livre(b) {
                self.chemins.insert(b.id.to_ascii_lowercase(), c);
            }
        }
    }
}

/// Lit des lignes complètes (`id, update_counter, data`).
fn read_rows(conn: &mut Conn, query: &str, params: mysql::Params, ch: &mut Changes) -> Result<(), Error> {
    let rows: Vec<(String, Option<i64>, Option<String>)> = conn.exec(query, params).map_err(db_err)?;
    for (id, counter, data) in rows {
        ch.rows.push((id.to_ascii_lowercase(), counter.unwrap_or(0)));
        if let Some(Ok(mut book)) = data.as_deref().map(LibraryBook::from_xml) {
            if book.id.is_empty() {
                book.id = id;
            }
            ch.updated.push(book);
        }
    }
    Ok(())
}

/// Bilan d'une actualisation.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Applied {
    pub added: usize,
    pub modified: usize,
    pub removed: usize,
}

fn read_counters(conn: &mut Conn) -> Result<Counters, Error> {
    // ComicRack lit la première ligne (une seule ligne, id = Guid.Empty).
    let row: Option<(Option<i64>, Option<i64>)> =
        conn.query_first("SELECT update_counter, delete_counter FROM changes").map_err(db_err)?;
    let (u, d) = row.unwrap_or_default();
    Ok(Counters { update: u.unwrap_or(0), delete: d.unwrap_or(0) })
}

/// Connexion gardée ouverte pour surveiller les modifications.
pub struct Watcher {
    cfg: DbConfig,
    conn: Option<Conn>,
    seen: Counters,
    rows: HashMap<String, i64>,
    last_full: Instant,
}

impl Watcher {
    /// `db` : la base telle qu'elle a été chargée (compteurs et lignes connues).
    pub fn new(cfg: DbConfig, db: &ComicDatabase) -> Self {
        Self { cfg, conn: None, seen: db.counters, rows: db.rows.clone(), last_full: Instant::now() }
    }

    /// Vérification complète immédiate (sinon faite toutes les `FULL_CHECK`).
    pub fn full_check(&mut self) -> Result<Option<Changes>, Error> {
        self.last_full = Instant::now() - FULL_CHECK;
        self.poll()
    }

    /// Ferme la connexion d'un profil en veille ; l'interrogation suivante la rouvre.
    pub fn liberer(&mut self) {
        self.conn = None;
    }

    /// Interroge la base ; `None` si rien n'a changé. En cas d'erreur, la connexion
    /// est refaite à l'appel suivant.
    pub fn poll(&mut self) -> Result<Option<Changes>, Error> {
        let mut ch = self.poll_brut().map_err(|e| nettoyer(&self.cfg, e))?;
        if let (Some(ch), Some(table)) = (&mut ch, &self.cfg.cadre.correspondances) {
            ch.convertir(&mut table.conversion());
        }
        Ok(ch)
    }

    fn poll_brut(&mut self) -> Result<Option<Changes>, Error> {
        if self.conn.is_none() {
            self.conn = Some(connect(&self.cfg)?);
        }
        let full = self.last_full.elapsed() >= FULL_CHECK;
        let res = Self::poll_on(self.conn.as_mut().unwrap(), self.seen, full.then_some(&self.rows));
        if full {
            self.last_full = Instant::now();
        }
        match res {
            Ok(Some(mut ch)) => {
                self.seen = ch.counters;
                // Lignes relues avec le compteur déjà connu : écritures de ce ComicRust
                // (signalées par `note_written`), pas des modifications extérieures.
                let own: HashSet<String> =
                    ch.rows.iter().filter(|(id, c)| self.rows.get(id) == Some(c)).map(|(id, _)| id.clone()).collect();
                if !own.is_empty() {
                    ch.rows.retain(|(id, _)| !own.contains(id));
                    ch.updated.retain(|b| !own.contains(&b.id.to_ascii_lowercase()));
                    if ch.rows.is_empty() && ch.updated.is_empty() && ch.present.is_none() {
                        return Ok(None);
                    }
                }
                for (id, c) in &ch.rows {
                    self.rows.insert(id.clone(), *c);
                }
                if let Some(present) = &ch.present {
                    if self.rows.keys().all(|id| present.contains(id)) {
                        // Seulement nos propres suppressions (`note_deleted`).
                        ch.present = None;
                        if ch.is_empty() {
                            return Ok(None);
                        }
                    } else {
                        self.rows.retain(|id, _| present.contains(id));
                    }
                }
                Ok(Some(ch))
            }
            Ok(None) => Ok(None),
            Err(e) => {
                self.conn = None;
                Err(e)
            }
        }
    }

    fn poll_on(
        conn: &mut Conn,
        seen: Counters,
        known: Option<&HashMap<String, i64>>,
    ) -> Result<Option<Changes>, Error> {
        let now = read_counters(conn)?;
        let mut ch = Changes { counters: now, ..Default::default() };
        if now.update != seen.update {
            read_rows(
                conn,
                "SELECT id, update_counter, data FROM comics WHERE update_counter > ?",
                (seen.update,).into(),
                &mut ch,
            )?;
        }
        if let Some(known) = known {
            // Vérification complète : lignes nouvelles, modifiées ou disparues.
            let all: Vec<(String, Option<i64>)> =
                conn.query("SELECT id, update_counter FROM comics").map_err(db_err)?;
            let fetched: HashSet<String> = ch.rows.iter().map(|(id, _)| id.clone()).collect();
            // Identifiants tels qu'en base (la clé primaire sert à la recherche).
            let stale: Vec<String> = all
                .iter()
                .filter(|(id, c)| {
                    let low = id.to_ascii_lowercase();
                    known.get(&low) != Some(&c.unwrap_or(0)) && !fetched.contains(&low)
                })
                .map(|(id, _)| id.clone())
                .collect();
            for chunk in stale.chunks(200) {
                let marks = vec!["?"; chunk.len()].join(",");
                let q = format!("SELECT id, update_counter, data FROM comics WHERE id IN ({marks})");
                read_rows(conn, &q, chunk.to_vec().into(), &mut ch)?;
            }
            let present: HashSet<String> = all.into_iter().map(|(id, _)| id.to_ascii_lowercase()).collect();
            if known.keys().any(|id| !present.contains(id)) {
                ch.present = Some(present);
            }
        } else if now.delete != seen.delete {
            let ids: Vec<String> = conn.query("SELECT id FROM comics").map_err(db_err)?;
            ch.present = Some(ids.into_iter().map(|i| i.to_ascii_lowercase()).collect());
        }
        if ch.is_empty() && now == seen {
            return Ok(None);
        }
        Ok(Some(ch))
    }
}

/// Début de l'erreur d'une écriture coupée pendant sa validation : la base l'a peut-être enregistrée.
pub const ECRITURE_INTERROMPUE: &str = "écriture interrompue";

pub(crate) fn erreur_validation(e: impl std::fmt::Display) -> Error {
    Error::Database(format!("{ECRITURE_INTERROMPUE}, fiche à vérifier : {e}"))
}

fn db_err(e: impl std::fmt::Display) -> Error {
    Error::Database(e.to_string())
}

/// Erreur sans mot de passe (au cas où une couche basse le répéterait).
fn nettoyer(cfg: &DbConfig, e: Error) -> Error {
    match e {
        Error::Database(m) => Error::Database(cfg.sans_mot_de_passe(m)),
        e => e,
    }
}

/// Voir [`exiger_cadre`].
static CADRE_EXIGE: AtomicBool = AtomicBool::new(false);

/// Processus serveur : plus aucune connexion MySQL ne s'ouvre sans [`Cadre`] choisi explicitement (lecture
/// seule, ou table de correspondance, même vide). Un appel qui oublierait le cadre échoue au lieu d'ouvrir
/// une session en écriture. Il n'y a pas de retour arrière. Jamais appelé par l'application Windows.
pub fn exiger_cadre() {
    CADRE_EXIGE.store(true, Ordering::SeqCst);
}

/// Attente d'une réponse de MySQL, par défaut : une analyse ou une copie peut lancer de longues requêtes.
const DELAI_REPONSE: Duration = Duration::from_secs(120);

thread_local! {
    static DELAI: std::cell::Cell<Duration> = const { std::cell::Cell::new(DELAI_REPONSE) };
}

/// Exécute `f` avec un autre délai de réponse pour les connexions MySQL que ce fil y ouvre (elles le gardent
/// ensuite). Un serveur qui accepte la connexion et se tait ne retient alors l'appelant que ce temps-là.
pub fn avec_delai<T>(delai: Duration, f: impl FnOnce() -> T) -> T {
    struct Retablir(Duration);
    impl Drop for Retablir {
        fn drop(&mut self) {
            DELAI.set(self.0);
        }
    }
    let _retablir = Retablir(DELAI.replace(delai));
    f()
}

/// Rend au système la mémoire libérée après le chargement d'une base (serveur : une copie par compte est lue puis
/// en grande partie jetée, et la glibc la garderait). Sans effet ailleurs.
pub fn rendre_memoire() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: `malloc_trim` n'a pas de précondition et peut être appelée depuis n'importe quel fil.
    unsafe {
        libc::malloc_trim(0);
    }
}

/// Pourquoi le serveur refuse d'écrire dans une base.
pub const BASE_DE_COMICRACK: &str = "Cette base est celle de ComicRack (table « comics » ou « changes ») : ComicRust \
                                     n'y crée et n'y écrit rien. Choisir une autre base, ou le genre « Celle de \
                                     ComicRack ».";

/// La base contient-elle une table de ComicRack ? Toujours en lecture seule.
pub fn est_comicrack(cfg: &DbConfig) -> Result<bool, Error> {
    let cfg = cfg.clone().avec_cadre(Cadre { lecture_seule: true, ..Cadre::default() });
    tables_de_comicrack(&mut connect(&cfg)?).map_err(|e| nettoyer(&cfg, e))
}

fn tables_de_comicrack(conn: &mut Conn) -> Result<bool, Error> {
    let n: Option<u64> = conn
        .query_first(
            "SELECT COUNT(*) FROM information_schema.tables \
             WHERE table_schema = DATABASE() AND LOWER(table_name) IN ('comics', 'changes')",
        )
        .map_err(db_err)?;
    Ok(n.unwrap_or(0) > 0)
}

/// Seul endroit où une connexion MySQL est ouverte. En lecture seule, l'instruction est exécutée par le
/// pilote à l'ouverture et à chaque remise à zéro de la session ; si elle échoue, il n'y a pas de connexion.
pub(crate) fn connect(cfg: &DbConfig) -> Result<Conn, Error> {
    if CADRE_EXIGE.load(Ordering::SeqCst) && cfg.cadre == Cadre::default() {
        return Err(Error::Database("connexion MySQL refusée : aucun cadre défini pour cette base".into()));
    }
    let init = if cfg.cadre.lecture_seule { vec!["SET SESSION TRANSACTION READ ONLY"] } else { Vec::new() };
    let opts = OptsBuilder::new()
        .init(init)
        .ip_or_hostname(Some(cfg.host.clone()))
        .tcp_port(cfg.port)
        .user(Some(cfg.user.clone()))
        .pass(Some(cfg.password.clone()))
        .db_name(Some(cfg.database.clone()))
        .tcp_connect_timeout(Some(Duration::from_secs(8)))
        .read_timeout(Some(DELAI.get()))
        .prefer_socket(false);
    let mut conn = Conn::new(opts).map_err(|e| {
        let e = cfg.sans_mot_de_passe(e.to_string());
        Error::Database(format!("connexion à {} impossible : {e}", cfg.describe()))
    })?;
    // Serveur : aucune écriture dans la base de ComicRack, quel que soit le chemin suivi (réglage, copie,
    // reprise, effacement). L'application Windows peut garder ses tables à côté de celles de ComicRack.
    if CADRE_EXIGE.load(Ordering::SeqCst)
        && !cfg.cadre.lecture_seule
        && tables_de_comicrack(&mut conn).map_err(|e| nettoyer(cfg, e))?
    {
        return Err(Error::Conflict(BASE_DE_COMICRACK.into()));
    }
    Ok(conn)
}

/// Refus lisible, avant celui du serveur MySQL.
fn verifier_ecriture(cfg: &DbConfig) -> Result<(), Error> {
    if cfg.cadre.lecture_seule {
        return Err(Error::Database(LECTURE_SEULE.into()));
    }
    Ok(())
}

/// Ce que contient une base ComicRack (avant de l'enregistrer comme base commune).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExamenBase {
    /// Version annoncée par le serveur MySQL.
    pub version: String,
    /// Fichier de chaque livre, forme de la base (`None` : fiche sans fichier ou illisible).
    pub chemins: Vec<Option<String>>,
}

/// Lit la version du serveur et les chemins des livres. Toujours en lecture seule, quel que soit le cadre
/// de `cfg` ; ne lit que le début de chaque fiche.
pub fn examiner(cfg: &DbConfig) -> Result<ExamenBase, Error> {
    let cfg = cfg.clone().avec_cadre(Cadre { lecture_seule: true, ..Cadre::default() });
    let mut conn = connect(&cfg)?;
    let lire = |conn: &mut Conn| {
        let version: Option<String> = conn.query_first("SELECT VERSION()").map_err(db_err)?;
        let mut chemins = Vec::new();
        let rows = conn
            .query_iter("SELECT LEFT(data, 8192) FROM comics")
            .map_err(|e| Error::Database(format!("table « comics » illisible : {e}")))?;
        for row in rows {
            let debut: Option<String> = mysql::from_row_opt(row.map_err(db_err)?).map_err(db_err)?;
            chemins.push(debut.as_deref().and_then(fichier_de));
        }
        Ok(ExamenBase { version: version.unwrap_or_default(), chemins })
    };
    lire(&mut conn).map_err(|e| nettoyer(&cfg, e))
}

/// Version annoncée par le serveur MySQL. Toujours en lecture seule.
pub fn version_serveur(cfg: &DbConfig) -> Result<String, Error> {
    let cfg = cfg.clone().avec_cadre(Cadre { lecture_seule: true, ..Cadre::default() });
    let version: Option<String> =
        connect(&cfg)?.query_first("SELECT VERSION()").map_err(|e| nettoyer(&cfg, db_err(e)))?;
    Ok(version.unwrap_or_default())
}

/// Attribut `File` de la première balise d'une fiche (le reste peut être tronqué).
fn fichier_de(xml: &str) -> Option<String> {
    let mut r = quick_xml::Reader::from_str(xml.trim_start_matches('\u{feff}'));
    loop {
        match r.read_event().ok()? {
            quick_xml::events::Event::Start(e) | quick_xml::events::Event::Empty(e) => {
                let a = e.try_get_attribute("File").ok()??;
                return a.unescape_value().ok().map(|v| v.into_owned()).filter(|v| !v.trim().is_empty());
            }
            quick_xml::events::Event::Eof => return None,
            _ => {}
        }
    }
}

/// Vérifie la connexion et renvoie le nombre de livres de la base.
pub fn test_connection(cfg: &DbConfig) -> Result<usize, Error> {
    let mut conn = connect(cfg)?;
    let n: Option<u64> = conn
        .query_first("SELECT COUNT(*) FROM comics")
        .map_err(|e| Error::Database(format!("table « comics » illisible : {e}")))?;
    Ok(n.unwrap_or(0) as usize)
}

/// Fiche complète en base d'un livre, relue au moment de l'appel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// XML `<ComicBook>` (colonne `comics.data`), chemin en forme de la base.
    pub data: String,
    /// `comics.update_counter` de la ligne.
    pub counter: i64,
}

/// Relit les fiches de quelques livres (lecture seule). Clé : identifiant en minuscules ;
/// un livre absent de la base n'a pas d'entrée.
pub fn fetch_records(cfg: &DbConfig, ids: &[String]) -> Result<HashMap<String, Record>, Error> {
    fetch_records_brut(cfg, ids).map_err(|e| nettoyer(cfg, e))
}

fn fetch_records_brut(cfg: &DbConfig, ids: &[String]) -> Result<HashMap<String, Record>, Error> {
    let mut conn = connect(cfg)?;
    let mut out = HashMap::new();
    for chunk in ids.chunks(200) {
        let marks = vec!["?"; chunk.len()].join(",");
        let q = format!("SELECT id, update_counter, data FROM comics WHERE id IN ({marks})");
        let rows: Vec<(String, Option<i64>, Option<String>)> = conn.exec(&q, chunk.to_vec()).map_err(db_err)?;
        for (id, counter, data) in rows {
            if let Some(data) = data {
                out.insert(id.to_ascii_lowercase(), Record { data, counter: counter.unwrap_or(0) });
            }
        }
    }
    Ok(out)
}

/// Ligne brute de `comics` : `id`, `update_counter`, `data` (XML).
type RawRow = (String, Option<i64>, Option<String>);

/// Lignes lues avant d'être analysées en parallèle (borne la mémoire et garde l'avancement fluide).
const LOT_ANALYSE: usize = 1024;

/// Analyse le XML de chaque ligne : (id, compteur, livre). `None` : fiche absente ou illisible.
/// L'identifiant du livre, s'il est vide, est celui de la ligne. Ordre de `lot` conservé.
fn parse_rows(lot: Vec<RawRow>) -> Vec<(String, i64, Option<LibraryBook>)> {
    use rayon::prelude::*;
    lot.into_par_iter().map(parse_row).collect()
}

fn parse_row((id, counter, data): RawRow) -> (String, i64, Option<LibraryBook>) {
    let book = match data.as_deref().map(LibraryBook::from_xml) {
        Some(Ok(mut book)) => {
            if book.id.is_empty() {
                book.id = id.clone();
            }
            Some(book)
        }
        _ => None,
    };
    (id, counter.unwrap_or(0), book)
}

impl ComicDatabase {
    /// Charge toutes les fiches (lecture seule). Avec une table de correspondance, `file` et `missing` de
    /// chaque livre prennent la forme du conteneur et l'état constaté (voir [`ComicDatabase::chemin`]).
    pub fn load(cfg: &DbConfig, progress: Option<&LoadProgress>) -> Result<Self, Error> {
        let mut db = Self::load_brut(cfg, progress).map_err(|e| nettoyer(cfg, e))?;
        if let Some(table) = &cfg.cadre.correspondances {
            let mut conv = table.conversion();
            for b in &mut db.books {
                if let Some(c) = conv.convertir_livre(b) {
                    db.chemins.insert(b.id.to_ascii_lowercase(), c);
                }
            }
        }
        Ok(db)
    }

    fn load_brut(cfg: &DbConfig, progress: Option<&LoadProgress>) -> Result<Self, Error> {
        let mut conn = connect(cfg)?;
        // Compteurs lus avant les livres (comme ComicRack) : une écriture pendant la
        // lecture sera revue à la prochaine actualisation plutôt que perdue.
        let counters = read_counters(&mut conn).unwrap_or_default();
        if let Some(p) = progress {
            let n: Option<u64> = conn.query_first("SELECT COUNT(*) FROM comics").map_err(db_err)?;
            p.total.store(n.unwrap_or(0) as usize, Ordering::Relaxed);
            p.done.store(0, Ordering::Relaxed);
        }
        let mut db = ComicDatabase { counters, ..Default::default() };
        let rows = conn.query_iter("SELECT id, update_counter, data FROM comics").map_err(db_err)?;
        // Lecture séquentielle (une seule connexion), analyse du XML en parallèle par lots :
        // le résultat (ordre compris) est le même qu'une analyse ligne à ligne.
        let mut lot: Vec<RawRow> = Vec::with_capacity(LOT_ANALYSE);
        for row in rows {
            lot.push(mysql::from_row_opt(row.map_err(db_err)?).map_err(db_err)?);
            if lot.len() >= LOT_ANALYSE {
                db.absorb(std::mem::replace(&mut lot, Vec::with_capacity(LOT_ANALYSE)), progress);
            }
        }
        db.absorb(lot, progress);
        Ok(db)
    }

    /// Analyse un lot de lignes (en parallèle) puis l'ajoute dans l'ordre de lecture.
    fn absorb(&mut self, lot: Vec<RawRow>, progress: Option<&LoadProgress>) {
        let n = lot.len();
        for (id, counter, book) in parse_rows(lot) {
            self.rows.insert(id.to_ascii_lowercase(), counter);
            match book {
                Some(book) => self.push(book),
                None => self.unreadable += 1,
            }
        }
        if let Some(p) = progress {
            p.done.fetch_add(n, Ordering::Relaxed);
        }
    }

    pub fn from_books(books: Vec<LibraryBook>) -> Self {
        let mut db = ComicDatabase::default();
        for b in books {
            db.push(b);
        }
        db
    }

    fn push(&mut self, book: LibraryBook) {
        self.by_id.insert(book.id.to_ascii_lowercase(), self.books.len());
        self.books.push(book);
    }

    fn reindex(&mut self) {
        self.by_id = self.books.iter().enumerate().map(|(i, b)| (b.id.to_ascii_lowercase(), i)).collect();
    }

    /// Chemin d'origine et état du fichier d'un livre. `None` : fiche sans fichier, ou base lue sans table
    /// de correspondance.
    pub fn chemin(&self, id: &str) -> Option<&CheminLivre> {
        self.chemins.get(&id.trim().to_ascii_lowercase())
    }

    /// Reconvertit tous les chemins, sans relire la base (`verifier_manquants` : avec
    /// [`conversion_fraiche`](crate::chemins::Correspondances::conversion_fraiche)). Renvoie les
    /// identifiants des livres dont le chemin ou l'état a changé.
    pub fn revoir_chemins(&mut self, conv: &mut Conversion) -> Vec<String> {
        let ids: Vec<String> = self.books.iter().map(|b| b.id.clone()).collect();
        ids.into_iter().filter(|id| self.revoir_chemin(id, conv)).collect()
    }

    /// Comme [`ComicDatabase::revoir_chemins`], pour un livre. Vrai si son chemin ou son état a changé.
    pub fn revoir_chemin(&mut self, id: &str, conv: &mut Conversion) -> bool {
        let id = id.trim().to_ascii_lowercase();
        let Some((ancien, &i)) = self.chemins.get_mut(&id).zip(self.by_id.get(&id)) else { return false };
        let b = &mut self.books[i];
        let manquant = b.missing;
        let avant = (b.file.replace(ancien.base.clone()), ancien.etat);
        if let Some(c) = conv.convertir_livre(b) {
            *ancien = c;
        }
        if ancien.etat == EtatChemin::Inconnu && avant.1 != EtatChemin::Absent {
            b.missing = manquant; // rien de constaté ici : la marque d'une analyse reste
        }
        (&b.file, ancien.etat) != (&avant.0, avant.1)
    }

    /// Chemin d'origine et état de chaque livre qui a un fichier (identifiant en minuscules). Vide sans
    /// table de correspondance.
    pub fn chemins(&self) -> &HashMap<String, CheminLivre> {
        &self.chemins
    }

    /// Donne les livres à modifier, avec le chemin de chacun ([`ComicDatabase::chemins`]). Les identifiants
    /// ne doivent pas changer.
    pub fn habiller_avec(&mut self, f: impl FnOnce(&mut [LibraryBook], &HashMap<String, CheminLivre>)) {
        f(&mut self.books, &self.chemins);
    }

    /// Copie dont chaque livre a son chemin en forme de la base : c'est celle que visent les critères
    /// « dossier » et « chemin complet » des listes de ComicRack.
    pub fn en_forme_de_la_base(&self) -> ComicDatabase {
        let mut copie = self.clone();
        for b in &mut copie.books {
            if let Some(c) = self.chemins.get(&b.id.to_ascii_lowercase()) {
                b.file = Some(c.base.clone());
            }
        }
        copie
    }

    /// Reporte le chemin d'une fiche remplacée. Sans chemin fourni, celui qui est connu reste, sauf si la
    /// fiche n'a plus de fichier.
    fn noter_chemin(&mut self, id: String, fichier: bool, chemin: Option<CheminLivre>) {
        match chemin {
            Some(c) => drop(self.chemins.insert(id, c)),
            None if !fichier => drop(self.chemins.remove(&id)),
            None => {}
        }
    }

    /// Applique les modifications lues par un [`Watcher`].
    pub fn apply(&mut self, mut ch: Changes) -> Applied {
        let mut out = Applied::default();
        self.rows.extend(ch.rows);
        for book in ch.updated {
            let id = book.id.to_ascii_lowercase();
            let chemin = ch.chemins.remove(&id);
            self.noter_chemin(id, book.file.is_some(), chemin);
            match self.by_id.get(&book.id.to_ascii_lowercase()) {
                Some(&i) => {
                    self.books[i] = book;
                    out.modified += 1;
                }
                None => {
                    self.push(book);
                    out.added += 1;
                }
            }
        }
        if let Some(present) = ch.present {
            let before = self.books.len();
            self.books.retain(|b| present.contains(&b.id.to_ascii_lowercase()));
            self.rows.retain(|id, _| present.contains(id));
            self.chemins.retain(|id, _| present.contains(id));
            out.removed = before - self.books.len();
            if out.removed > 0 {
                self.reindex();
            }
        }
        self.counters = ch.counters;
        out
    }

    /// Retire des livres de la base en mémoire (fiches supprimées par ComicRust lui-même).
    /// Renvoie le nombre de livres retirés.
    pub fn remove(&mut self, ids: &[String]) -> usize {
        let gone: HashSet<String> = ids.iter().map(|i| i.trim().to_ascii_lowercase()).collect();
        let before = self.books.len();
        self.books.retain(|b| !gone.contains(&b.id.to_ascii_lowercase()));
        self.rows.retain(|id, _| !gone.contains(id));
        self.chemins.retain(|id, _| !gone.contains(id));
        let n = before - self.books.len();
        if n > 0 {
            self.reindex();
        }
        n
    }

    /// Ne garde en mémoire que les livres retenus par `garder` ; renvoie les identifiants (en
    /// minuscules) des autres. Leurs lignes restent connues (`rows`) : la surveillance de la base ne
    /// les prend pas pour des nouveautés.
    pub fn masquer(&mut self, mut garder: impl FnMut(&LibraryBook) -> bool) -> HashSet<String> {
        let mut masques = HashSet::new();
        self.books.retain(|b| {
            let garde = garder(b);
            if !garde {
                masques.insert(b.id.to_ascii_lowercase());
            }
            garde
        });
        if !masques.is_empty() {
            self.chemins.retain(|id, _| !masques.contains(id));
            self.reindex();
        }
        masques
    }

    pub fn get(&self, id: &str) -> Option<&LibraryBook> {
        self.index_of(id).map(|i| &self.books[i])
    }

    /// Rang du livre dans `books` (identifiant sans casse).
    pub fn get_mut(&mut self, id: &str) -> Option<&mut LibraryBook> {
        let i = self.index_of(id)?;
        self.books.get_mut(i)
    }

    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.by_id.get(&id.trim().to_ascii_lowercase()).copied()
    }

    pub fn len(&self) -> usize {
        self.books.len()
    }

    pub fn is_empty(&self) -> bool {
        self.books.is_empty()
    }

    /// Livre de la base pour chaque entrée d'une liste `.cbl`, par identifiant.
    pub fn resolve_ids<'a>(&'a self, list: &ReadingList) -> Vec<Option<&'a LibraryBook>> {
        list.books.book.iter().map(|e| e.id.as_deref().and_then(|id| self.get(id))).collect()
    }
}

/// Chaîne de connexion de la base MySQL **de test** (variable `COMICRUST_TEST_MYSQL`), pour
/// les tests destructeurs (ils suppriment et recréent les tables `comics` / `changes`) du cœur
/// et de l'application Tauri : garde commune, la seule à utiliser.
///
/// Renvoie `None` (le test doit alors être ignoré) si la variable est absente (message
/// `absent` sur la sortie d'erreur) ou si la base visée n'est pas sûre ([`safe_test_database`] :
/// nom sans « test », ou `base_demo`).
pub fn test_mysql_url(absent: &str) -> Option<String> {
    safe_test_url(std::env::var("COMICRUST_TEST_MYSQL").ok(), absent)
}

/// Cœur de [`test_mysql_url`] : `url` est la valeur de la variable (`None` si absente).
fn safe_test_url(url: Option<String>, absent: &str) -> Option<String> {
    let Some(url) = url else {
        eprintln!("{absent}");
        return None;
    };
    let database = DbConfig::from_connection_string(&url).map(|c| c.database).unwrap_or_default();
    if !safe_test_database(&database) {
        eprintln!("COMICRUST_TEST_MYSQL vise la base « {database} » (nom sans « test » ou base de démonstration) : test MySQL ignoré");
        return None;
    }
    Some(url)
}

/// Nom de base acceptable pour les tests destructeurs : contient « test » (casse ignorée) et
/// n'est jamais `base_demo` (casse ignorée).
pub fn safe_test_database(name: &str) -> bool {
    let n = name.trim().to_lowercase();
    n != "base_demo" && n.contains("test")
}

#[cfg(test)]
mod cadre_tests;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Les tests MySQL de `db` recréent les mêmes tables `comics` / `changes` de la base
    /// de test : ils passent l'un après l'autre.
    pub(crate) fn mysql_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) use super::{safe_test_database, test_mysql_url};

    #[test]
    fn destructive_tests_only_on_a_test_database() {
        assert!(safe_test_database("comicrust_test"));
        assert!(safe_test_database("TestBD"));
        assert!(!safe_test_database("base_demo"), "jamais la base de démonstration");
        assert!(!safe_test_database("comicrack"), "vraie bibliothèque");
        assert!(!safe_test_database(""));
        assert!(!safe_test_database("Base_Demo"), "casse ignorée");
    }

    /// La garde : base sans « test » ou de démonstration refusée, variable absente refusée.
    #[test]
    fn test_mysql_url_refuses_unsafe_databases() {
        let url = |base: &str| Some(format!("Server=localhost;Database={base};Uid=u;"));
        assert_eq!(super::safe_test_url(url("base_demo"), "absent"), None);
        assert_eq!(super::safe_test_url(url("BASE_DEMO"), "absent"), None);
        assert_eq!(super::safe_test_url(url("comicrack"), "absent"), None);
        assert_eq!(super::safe_test_url(None, "absent"), None);
        assert_eq!(super::safe_test_url(url("comicrust_test"), "absent"), url("comicrust_test"));
    }

    /// Lignes synthétiques : fiches valides, XML cassé, donnée absente, `Id` vide, compteur nul.
    fn lignes_synthetiques(n: usize) -> Vec<RawRow> {
        (0..n)
            .map(|i| {
                let id = format!("{:08X}-0000-0000-0000-{:012}", i, i);
                let data = match i % 7 {
                    3 => Some("<pas du xml".to_string()),
                    5 => None,
                    4 => Some(
                        format!("<ComicBook Id=\"\"><Series>Sans id {i}</Series><Number>{i}</Number></ComicBook>")
                    ),
                    _ => Some(format!(
                        "<ComicBook Id=\"{id}\" File=\"Z:\\bd\\Série {i}.cbz\"><Series>Série é {}</Series><Number>{i}</Number><Volume>{}</Volume><Year>{}</Year><Writer>A, B</Writer></ComicBook>",
                        i % 500,
                        i % 5,
                        1950 + i % 70
                    )),
                };
                (id, if i % 11 == 0 { None } else { Some(i as i64) }, data)
            })
            .collect()
    }

    /// Analyse ligne à ligne d'origine (avant la version parallèle), pour comparaison.
    fn analyse_sequentielle(lot: Vec<RawRow>) -> ComicDatabase {
        let mut db = ComicDatabase::default();
        for (id, counter, data) in lot {
            db.rows.insert(id.to_ascii_lowercase(), counter.unwrap_or(0));
            match data.as_deref().map(LibraryBook::from_xml) {
                Some(Ok(mut book)) => {
                    if book.id.is_empty() {
                        book.id = id;
                    }
                    db.push(book);
                }
                _ => db.unreadable += 1,
            }
        }
        db
    }

    /// L'analyse parallèle par lots donne exactement la base de l'analyse séquentielle.
    #[test]
    fn analyse_parallele_identique_a_la_sequentielle() {
        let lot = lignes_synthetiques(3 * LOT_ANALYSE + 123);
        let attendu = analyse_sequentielle(lot.clone());
        let progress = LoadProgress::default();
        let mut db = ComicDatabase::default();
        for morceau in lot.chunks(LOT_ANALYSE) {
            db.absorb(morceau.to_vec(), Some(&progress));
        }
        assert_eq!(progress.get().0, lot.len());
        assert_eq!(format!("{:?}", db.books), format!("{:?}", attendu.books), "mêmes livres, même ordre");
        assert_eq!(db.rows, attendu.rows);
        assert_eq!(db.unreadable, attendu.unreadable);
        assert_eq!(db.by_id, attendu.by_id, "index identique");
        assert!(
            db.unreadable > 0 && db.books.iter().any(|b| b.series.as_deref().is_some_and(|s| s.starts_with("Sans id")))
        );
    }

    /// Mesure (à lancer à la main : `cargo test -p comicrust-core --release mesure_analyse -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn mesure_analyse_50000_livres() {
        let lot = lignes_synthetiques(50_000);
        // Meilleur de 5 passes (machine partagée), copie des lignes hors chronomètre.
        let (mut seq, mut par) = (Duration::MAX, Duration::MAX);
        for _ in 0..5 {
            let l = lot.clone();
            let t = Instant::now();
            let _ = analyse_sequentielle(l);
            seq = seq.min(t.elapsed());
            let morceaux: Vec<Vec<RawRow>> = lot.chunks(LOT_ANALYSE).map(<[RawRow]>::to_vec).collect();
            let t = Instant::now();
            let mut db = ComicDatabase::default();
            for m in morceaux {
                db.absorb(m, None);
            }
            par = par.min(t.elapsed());
        }
        println!("50 000 fiches : séquentiel {seq:?}, parallèle {par:?} ({} threads)", rayon::current_num_threads());
    }

    /// Fiche au format exact de ComicRack CE (`XmlUtility.ToString(ComicBook)`).
    pub const SAMPLE: &str = r#"<?xml version="1.0"?>
<ComicBook xmlns:xsd="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" Id="30815f16-abb9-4c38-8c24-ecae11e25b1b" File="Z:\Partie_04\COMET COLLECTION #224 2012_05 - Thalor Rising 1-5 (Jason Arrow)(2013).cbz">
  <Series>COMET COLLECTION</Series>
  <Number>224</Number>
  <Volume>3</Volume>
  <Year>2012</Year>
  <Writer>Jason Arrow</Writer>
  <StoryArc>Quatrième époque : 2011-2016</StoryArc>
  <PageCount>115</PageCount>
  <Added>2019-10-01T12:58:00.1234567+02:00</Added>
  <FileSize>48173972</FileSize>
  <CurrentPage>12</CurrentPage>
  <LastPageRead>12</LastPageRead>
  <Pages><Page Image="0" Type="FrontCover" ImageWidth="1600" ImageHeight="2449" /></Pages>
</ComicBook>"#;

    #[test]
    fn parse_mysql_row() {
        let b = LibraryBook::from_xml(SAMPLE).unwrap();
        assert_eq!(b.id, "30815f16-abb9-4c38-8c24-ecae11e25b1b");
        assert!(b.file.as_deref().unwrap().ends_with("(2013).cbz"));
        assert_eq!((b.volume, b.page_count, b.current_page), (Some(3), Some(115), Some(12)));
        assert_eq!(b.caption(), "COMET COLLECTION v3 #224");
        let db = ComicDatabase::from_books(vec![b]);
        let list = ReadingList::from_xml(include_str!("../../tests/fixtures/liste_lecture_test.cbl")).unwrap();
        let hits = db.resolve_ids(&list);
        assert!(hits[0].is_some(), "#224 retrouvé par son Id");
        assert!(hits[1..].iter().all(Option::is_none));
        assert!(db.get("30815F16-ABB9-4C38-8C24-ECAE11E25B1B").is_some(), "Id sans casse");
    }

    /// Test d'intégration contre un vrai serveur : `COMICRUST_TEST_MYSQL` =
    /// chaîne de connexion d'une base de test (créée et remplie par le test).
    #[test]
    fn mysql_server() {
        let Some(url) = crate::db::tests::test_mysql_url("COMICRUST_TEST_MYSQL absent : test MySQL ignoré") else {
            return;
        };
        let _lock = mysql_lock();
        let cfg = DbConfig::from_connection_string(&url).unwrap();
        let mut conn = connect(&cfg).unwrap();
        conn.query_drop("DROP TABLE IF EXISTS comics").unwrap();
        conn.query_drop("DROP TABLE IF EXISTS changes").unwrap();
        // Tables identiques à ComicStorageMySql.CreateTables.
        conn.query_drop("Create table changes (id varchar(40) not null primary key, update_counter bigint default 0, delete_counter bigint default 0)").unwrap();
        conn.query_drop("Create table comics (id varchar(40) not null primary key, update_counter bigint default 0, data mediumtext)").unwrap();
        conn.exec_drop("Insert into comics values (?, 1, ?)", ("30815f16-abb9-4c38-8c24-ecae11e25b1b", SAMPLE))
            .unwrap();
        conn.exec_drop("Insert into comics values (?, 2, ?)", ("aaaaaaaa-0000-0000-0000-000000000001", "<pas du xml"))
            .unwrap();
        for i in 0..250 {
            let id = format!("bbbbbbbb-0000-0000-0000-{i:012}");
            let xml = format!(
                r#"<ComicBook Id="{id}" File="/bd/serie {i:03}.cbz"><Series>Série é</Series><Number>{i}</Number></ComicBook>"#
            );
            conn.exec_drop("Insert into comics values (?, 3, ?)", (&id, &xml)).unwrap();
        }
        assert_eq!(test_connection(&cfg).unwrap(), 252);
        let progress = LoadProgress::default();
        let db = ComicDatabase::load(&cfg, Some(&progress)).unwrap();
        assert_eq!(progress.get(), (252, 252));
        assert_eq!((db.len(), db.unreadable), (251, 1));
        assert_eq!(db.get("bbbbbbbb-0000-0000-0000-000000000042").unwrap().series.as_deref(), Some("Série é"));
        assert_eq!(db.get("30815f16-abb9-4c38-8c24-ecae11e25b1b").unwrap().number.as_deref(), Some("224"));

        // ComicRack modifie un livre, en ajoute un et en supprime un (mêmes requêtes que
        // ComicStorageBaseSql.Write / Delete).
        conn.query_drop("Insert into changes values ('00000000-0000-0000-0000-000000000000', 3, 0)").unwrap();
        let mut db = ComicDatabase::load(&cfg, None).unwrap();
        assert_eq!(db.counters, Counters { update: 3, delete: 0 });
        let mut w = Watcher::new(cfg.clone(), &db);
        assert!(w.poll().unwrap().is_none(), "rien n'a changé");
        let id42 = "bbbbbbbb-0000-0000-0000-000000000042";
        let xml42 = format!(
            r#"<ComicBook Id="{id42}" File="/bd/x.cbz"><Series>Modifiée</Series><CurrentPage>7</CurrentPage></ComicBook>"#
        );
        conn.exec_drop("Update comics set data=?, update_counter=4 where id=?", (&xml42, id42)).unwrap();
        conn.exec_drop(
            "Insert into comics values ('cccccccc-0000-0000-0000-000000000001', 5, ?)",
            (r#"<ComicBook Id="cccccccc-0000-0000-0000-000000000001"><Series>Nouveau</Series></ComicBook>"#,),
        )
        .unwrap();
        conn.query_drop("Update changes set update_counter=5").unwrap();
        conn.query_drop("Delete from comics where id='bbbbbbbb-0000-0000-0000-000000000001'").unwrap();
        conn.query_drop("Update changes set delete_counter=1").unwrap();
        let ch = w.poll().unwrap().expect("modifications vues");
        assert_eq!(ch.updated.len(), 2);
        let applied = db.apply(ch);
        assert_eq!(applied, Applied { added: 1, modified: 1, removed: 1 });
        assert_eq!(db.len(), 251);
        assert_eq!(db.get(id42).unwrap().current_page, Some(7));
        assert!(db.get("bbbbbbbb-0000-0000-0000-000000000001").is_none());
        assert_eq!(db.get("cccccccc-0000-0000-0000-000000000001").unwrap().series.as_deref(), Some("Nouveau"));
        assert!(w.poll().unwrap().is_none());
        assert!(w.full_check().unwrap().is_none(), "vérification complète : rien de plus");

        // Écritures sans toucher aux compteurs de `changes` : seule la vérification
        // complète les voit.
        conn.exec_drop(
            "Update comics set data=?, update_counter=9 where id=?",
            (xml42.replace("Modifiée", "Discrète"), id42),
        )
        .unwrap();
        conn.query_drop("Delete from comics where id='bbbbbbbb-0000-0000-0000-000000000002'").unwrap();
        assert!(w.poll().unwrap().is_none(), "invisible pour le suivi par compteurs");
        let ch = w.full_check().unwrap().expect("rattrapé par la vérification complète");
        assert_eq!(db.apply(ch), Applied { added: 0, modified: 1, removed: 1 });
        assert_eq!(db.get(id42).unwrap().series.as_deref(), Some("Discrète"));
        assert!(w.full_check().unwrap().is_none());

        // Fiches relues pour l'écriture dans les fichiers.
        let recs = fetch_records(&cfg, &[id42.to_uppercase(), "inconnu".into()]).unwrap();
        assert_eq!(recs.len(), 1);
        let rec = &recs[id42];
        assert_eq!(rec.counter, 9);
        assert!(rec.data.contains("Discrète"));

        let mut bad = cfg.clone();
        bad.password = "mauvais".into();
        let err = test_connection(&bad).unwrap_err().to_string();
        assert!(!err.contains("mauvais"), "le mot de passe ne doit pas apparaître : {err}");
    }
}
