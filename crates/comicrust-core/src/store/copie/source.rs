//! Lecture de la source : session en lecture seule, une seule transaction cohérente, livre par livre.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use quick_xml::events::Event;
use quick_xml::Reader;
use rayon::prelude::*;
use rusqlite::OpenFlags;
use sha2::{Digest, Sha256};

use super::lignes::{colonnes, entier, Lecteur, Ligne, Table, LOT};
use super::{Chemins, ErreurCopie, Source};
use crate::chemins::{Conversion, Correspondances, EtatChemin};
use crate::comic_lists::local;
use crate::db::{Cadre, DbConfig};
use crate::library::LibraryBook;
use crate::lists_edit::ListRow;
use crate::store::conn::{mysql_err, sqlite_err, Conn, Val};
use crate::store::import::read_watch_folders;
use crate::store::schema::{self, BOOKS, FOLDERS, LISTS, META, SCHEMA_VERSION};
use crate::store::StoreConfig;
use crate::Error;

/// Taille maximale de `ComicDb.xml` (contrat, 11.2).
const XML_MAX: u64 = 512 * 1024 * 1024;

pub(super) fn hexa(octets: &[u8]) -> String {
    octets.iter().map(|o| format!("{o:02x}")).collect()
}

/// Ouvre un fichier SQLite sans pouvoir y écrire. Il doit exister.
pub(super) fn sqlite_lecture(chemin: &Path) -> Result<Conn, Error> {
    if !chemin.is_file() {
        return Err(Error::Database(format!("base ComicRust introuvable : {}", chemin.display())));
    }
    let ouvrir = |c: rusqlite::Result<rusqlite::Connection>| -> rusqlite::Result<rusqlite::Connection> {
        let c = c?;
        c.busy_timeout(Duration::from_secs(15))?;
        c.pragma_update(None, "query_only", true)?;
        c.query_row("SELECT COUNT(*) FROM sqlite_master", [], |_| Ok(()))?;
        Ok(c)
    };
    let drapeaux = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let essai = ouvrir(rusqlite::Connection::open_with_flags(chemin, drapeaux));
    let c = match essai {
        Ok(c) => c,
        // Mode WAL sur un support où rien ne peut être écrit : sans journal, le fichier seul est complet.
        Err(e) if !annexe(chemin, "-wal").exists() => {
            let uri = chemin.canonicalize().ok().and_then(|p| url::Url::from_file_path(p).ok());
            let Some(mut uri) = uri else { return Err(sqlite_err(e)) };
            uri.set_query(Some("immutable=1"));
            let drapeaux = drapeaux | OpenFlags::SQLITE_OPEN_URI;
            ouvrir(rusqlite::Connection::open_with_flags(uri.as_str(), drapeaux)).map_err(|_| sqlite_err(e))?
        }
        Err(e) => return Err(sqlite_err(e)),
    };
    Ok(Conn::Sqlite(c))
}

/// `<fichier><suffixe>` (`-wal`, `.migration`…).
pub(super) fn annexe(chemin: &Path, suffixe: &str) -> PathBuf {
    let mut nom = chemin.as_os_str().to_os_string();
    nom.push(suffixe);
    PathBuf::from(nom)
}

/// Connexion MySQL où le serveur refuse lui-même toute écriture, quel que soit le cadre de `cfg`.
pub(super) fn mysql_lecture(cfg: &DbConfig) -> Result<Conn, Error> {
    let cfg = cfg.clone().avec_cadre(Cadre { lecture_seule: true, ..Cadre::default() });
    let mut conn = Conn::open_mysql(&cfg)?;
    conn.batch("SET SESSION TRANSACTION ISOLATION LEVEL REPEATABLE READ")?;
    Ok(conn)
}

pub(super) fn lecture(cfg: &StoreConfig) -> Result<Conn, Error> {
    match cfg {
        StoreConfig::MySql(c) => mysql_lecture(c),
        _ => sqlite_lecture(&cfg.sqlite_path()?.unwrap_or_default()),
    }
}

/// Commence une lecture cohérente, gardée jusqu'à la fermeture de la connexion.
pub(super) fn figer(conn: &mut Conn) -> Result<(), Error> {
    conn.batch(match conn {
        Conn::Sqlite(_) => "BEGIN",
        Conn::MySql(_) => "START TRANSACTION WITH CONSISTENT SNAPSHOT",
    })
}

/// Ce que contient une base de ComicRust, sans rien y créer (tables absentes : vide).
#[derive(Debug, Clone, Default)]
pub(super) struct Contenu {
    /// `None` : aucune table `comicrust_*`.
    pub schema: Option<i64>,
    pub livres: usize,
    pub listes: usize,
    pub dossiers: Vec<String>,
    /// Change dès qu'une application modifie la base.
    pub etat: String,
}

impl Contenu {
    pub fn vide(&self) -> bool {
        self.livres == 0 && self.listes == 0 && self.dossiers.is_empty()
    }

    pub fn lire(conn: &mut Conn) -> Result<Self, Error> {
        let mut c = Contenu::default();
        let mut compteurs = [0; 3];
        let meta = !colonnes(conn, META)?.is_empty();
        if meta {
            c.schema = Some(schema::meta_int(conn, "schema_version")?);
            for (v, cle) in compteurs.iter_mut().zip(["update_counter", "delete_counter", "lists_counter"]) {
                *v = schema::meta_int(conn, cle)?;
            }
        }
        for (table, n) in [(BOOKS, &mut c.livres), (LISTS, &mut c.listes)] {
            if !colonnes(conn, table)?.is_empty() {
                *n = entier(conn, &format!("SELECT COUNT(*) FROM {table}"))? as usize;
                c.schema.get_or_insert(0);
            }
        }
        if !colonnes(conn, FOLDERS)?.is_empty() {
            let lignes = conn.query(&format!("SELECT `path` FROM {FOLDERS}"), &[])?;
            c.dossiers = lignes.into_iter().filter_map(|l| l.into_iter().next()?.into_text()).collect();
            c.dossiers.sort();
            c.schema.get_or_insert(0);
        }
        let [u, d, l] = compteurs;
        let dossiers = hexa(&Sha256::digest(c.dossiers.join("\0"))[..8]);
        c.etat = format!("{u}/{d}/{l}/{}/{}/{dossiers}", c.livres, c.listes);
        Ok(c)
    }
}

/// Conversion des chemins pendant la copie.
pub(super) enum Convertisseur {
    TelsQuels,
    VersConteneur(Box<Conversion>),
    VersBase(Correspondances),
    VersCommune { table: Correspondances, base: Box<Conversion>, source: Box<Conversion> },
}

impl Convertisseur {
    pub fn nouveau(c: &Chemins) -> Self {
        match c {
            Chemins::TelsQuels => Self::TelsQuels,
            Chemins::VersConteneur(t) => Self::VersConteneur(Box::new(t.conversion_fraiche())),
            Chemins::VersBase(t) => Self::VersBase(t.clone()),
            Chemins::VersCommune { base, source } => Self::VersCommune {
                table: base.clone(),
                base: Box::new(base.conversion_fraiche()),
                source: Box::new(source.conversion_fraiche()),
            },
        }
    }

    /// `None` : sans correspondance, le chemin d'origine est gardé.
    pub fn fichier(&mut self, chemin: &str) -> Option<String> {
        match self {
            Self::TelsQuels => Some(chemin.to_string()),
            Self::VersConteneur(c) => c.convertir(chemin).fichier,
            Self::VersBase(t) => t.vers_base(Path::new(chemin)).ok(),
            Self::VersCommune { table, base, source } => {
                if base.convertir(chemin).fichier.is_some() {
                    return Some(chemin.to_string());
                }
                let ici = source.convertir(chemin).fichier?;
                Some(table.vers_base(Path::new(&ici)).unwrap_or(ici))
            }
        }
    }

    /// Dossier surveillé. `None` : sans correspondance.
    pub fn dossier(&mut self, chemin: &str) -> Option<String> {
        if matches!(self, Self::TelsQuels) {
            return Some(chemin.to_string());
        }
        crate::store::cadre::dossier_par_sonde(chemin, |f| self.fichier(f))
    }

    /// Convertit la fiche en place. Faux : sans correspondance.
    pub fn ligne(&mut self, ligne: &mut Ligne, rang_fichier: usize) -> bool {
        let Val::Text(f) = &ligne[rang_fichier] else { return true };
        if f.trim().is_empty() {
            return true;
        }
        match self.fichier(f) {
            Some(n) => ligne[rang_fichier] = Val::Text(n),
            None => return false,
        }
        true
    }

    /// Comme [`ligne`](Self::ligne), pour une fiche de ComicRack : sa marque « manquant » est remplacée par
    /// l'état constaté sur le disque.
    pub fn livre(&mut self, livre: &mut LibraryBook) -> bool {
        match self {
            Self::VersConteneur(c) => c.convertir_livre(livre).is_none_or(|c| c.etat != EtatChemin::SansCorrespondance),
            Self::VersCommune { .. } => {
                // L'état du fichier est constaté à la lecture de la base, avec sa table.
                livre.missing = None;
                let Some(f) = livre.file.clone().filter(|f| !f.trim().is_empty()) else { return true };
                match self.fichier(&f) {
                    Some(n) => livre.file = Some(n),
                    None => return false,
                }
                true
            }
            _ => true,
        }
    }
}

/// Source ouverte et figée.
pub(super) struct Lecture {
    pub conn: Option<Conn>,
    xml: Option<String>,
    comicrack: bool,
    pub livres: usize,
    pub listes: usize,
    pub dossiers: Vec<String>,
    pub etat: String,
}

fn lire_xml(chemin: &Path) -> Result<String, ErreurCopie> {
    let refus = |e: String| ErreurCopie::Invalide(format!("{} : {e}", chemin.display()));
    let taille = std::fs::metadata(chemin).map_err(|e| refus(e.to_string()))?.len();
    if taille > XML_MAX {
        return Err(refus("fichier de plus de 512 Mio".into()));
    }
    let texte = std::fs::read_to_string(chemin).map_err(|e| refus(e.to_string()))?;
    Ok(texte.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(texte))
}

/// Appelle `f` avec le texte de chaque `<Book>` de `<ComicDatabase><Books>`.
fn fiches_xml(xml: &str, mut f: impl FnMut(&str) -> Result<(), ErreurCopie>) -> Result<(), ErreurCopie> {
    let refus = |e: &dyn std::fmt::Display| ErreurCopie::Invalide(format!("ComicDb.xml illisible : {e}"));
    let mut r = Reader::from_str(xml);
    let (mut profondeur, mut dedans, mut racine) = (0, false, false);
    loop {
        let debut = r.buffer_position() as usize;
        match r.read_event().map_err(|e| refus(&e))? {
            Event::Start(e) => {
                let nom = local(e.name().as_ref()).to_vec();
                profondeur += 1;
                if profondeur == 1 {
                    racine = nom == b"ComicDatabase";
                } else if profondeur == 2 && nom == b"Books" {
                    dedans = true;
                } else {
                    let e = e.into_owned();
                    r.read_to_end(e.name()).map_err(|e| refus(&e))?;
                    profondeur -= 1;
                    if dedans && nom == b"Book" {
                        f(&xml[debut..r.buffer_position() as usize])?;
                    }
                }
            }
            Event::Empty(e) if dedans && local(e.name().as_ref()) == b"Book" => {
                f(&xml[debut..r.buffer_position() as usize])?;
            }
            Event::End(_) => {
                dedans &= profondeur != 2;
                profondeur -= 1;
            }
            Event::Eof if racine && profondeur == 0 => return Ok(()),
            Event::Eof => return Err(refus(&"fichier incomplet, ou autre chose qu'une bibliothèque ComicRack")),
            _ => {}
        }
    }
}

/// Lecteur de la table `comics` de ComicRack : lignes `[id, data]`.
fn comics() -> Lecteur {
    Lecteur { table: "comics".into(), choix: "`id`, `data`".into(), poids: "COALESCE(LENGTH(`data`), 0)".into() }
}

impl Lecture {
    pub fn ouvrir(source: &Source) -> Result<Self, ErreurCopie> {
        let vide = |conn, xml, comicrack| Lecture {
            conn,
            xml,
            comicrack,
            livres: 0,
            listes: 0,
            dossiers: Vec::new(),
            etat: String::new(),
        };
        match source {
            Source::Comicrust(cfg) => {
                let mut conn = lecture(cfg)?;
                figer(&mut conn)?;
                super::cible::refuser_incomplete(&mut conn)?;
                let c = Contenu::lire(&mut conn)?;
                match c.schema {
                    None => return Err(ErreurCopie::Invalide("la source n'est pas une base de ComicRust".into())),
                    Some(v) if v > SCHEMA_VERSION => {
                        return Err(ErreurCopie::Invalide(format!(
                            "source créée par une version plus récente de ComicRust (schéma {v}, celle-ci gère le \
                             {SCHEMA_VERSION})"
                        )))
                    }
                    _ => {}
                }
                let l = vide(Some(conn), None, false);
                Ok(Lecture { livres: c.livres, listes: c.listes, dossiers: c.dossiers, etat: c.etat, ..l })
            }
            Source::ComicrackMysql { connexion, comicdb } => {
                let xml = comicdb.as_deref().map(lire_xml).transpose()?;
                let mut conn = mysql_lecture(connexion)?;
                if colonnes(&mut conn, "comics")?.is_empty() {
                    return Err(ErreurCopie::Invalide(
                        "la base ne contient pas la table « comics » de ComicRack".into(),
                    ));
                }
                figer(&mut conn)?;
                let compteurs =
                    conn.query("SELECT update_counter, delete_counter FROM changes", &[]).unwrap_or_default();
                let n = entier(&mut conn, "SELECT COUNT(*) FROM comics")? as usize;
                let mut l = vide(Some(conn), xml, true);
                l.livres = n;
                l.decrire_xml()?;
                let c = |i: usize| compteurs.first().and_then(|l| l[i].as_i64()).unwrap_or(0);
                l.etat = format!("{}/{}/{n}/{}", c(0), c(1), l.etat);
                Ok(l)
            }
            Source::Comicdb(chemin) => {
                let xml = lire_xml(chemin)?;
                let mut n = 0;
                fiches_xml(&xml, |_| {
                    n += 1;
                    Ok(())
                })?;
                let mut l = vide(None, Some(xml), true);
                l.livres = n;
                l.decrire_xml()?;
                Ok(l)
            }
        }
    }

    fn decrire_xml(&mut self) -> Result<(), ErreurCopie> {
        let Some(xml) = &self.xml else { return Ok(()) };
        self.etat = hexa(&Sha256::digest(xml));
        self.listes = self.listes_comicrack(&mut Vec::new())?.len();
        self.dossiers =
            read_watch_folders(xml).into_iter().map(|d| d.to_string_lossy().into_owned()).collect::<Vec<_>>();
        Ok(())
    }

    /// Source ComicRack dont les listes et dossiers ne sont pas fournis.
    pub fn sans_xml(&self) -> bool {
        self.comicrack && self.xml.is_none()
    }

    pub fn listes_comicrack(&self, avertissements: &mut Vec<String>) -> Result<Vec<ListRow>, ErreurCopie> {
        let Some(xml) = &self.xml else { return Ok(Vec::new()) };
        crate::lists_edit::split_lists(xml, avertissements)
            .map_err(|e| ErreurCopie::Invalide(format!("listes de ComicDb.xml illisibles : {e}")))
    }

    /// Fiches de ComicRack, par lots, sans identifiant vide ni en double (la première est gardée).
    /// `ecartee` reçoit le motif de chaque fiche laissée de côté.
    pub fn livres_comicrack(
        &mut self,
        mut ecartee: impl FnMut(String),
        mut f: impl FnMut(Vec<LibraryBook>) -> Result<(), ErreurCopie>,
    ) -> Result<(), ErreurCopie> {
        let mut vus: HashSet<String> = HashSet::new();
        let mut trier = |lot: Vec<Result<LibraryBook, String>>| {
            let mut bons = Vec::with_capacity(lot.len());
            for b in lot {
                match b {
                    Err(m) => ecartee(m),
                    Ok(b) if b.id.trim().is_empty() => ecartee(format!("fiche sans identifiant : {}", b.caption())),
                    Ok(b) if !vus.insert(b.id.to_ascii_lowercase()) => {
                        ecartee(format!("identifiant {} en double : {}", b.id, b.caption()))
                    }
                    Ok(b) => bons.push(b),
                }
            }
            bons
        };
        if let Some(conn) = &mut self.conn {
            return comics().pages(conn, |lignes| {
                let lot = lignes
                    .into_par_iter()
                    .map(|mut l| {
                        let data = l.pop().and_then(Val::into_text).unwrap_or_default();
                        let id = l.pop().and_then(Val::into_text).unwrap_or_default();
                        let mut b = LibraryBook::from_xml(&data).map_err(|_| format!("fiche illisible : {id}"))?;
                        if b.id.is_empty() {
                            b.id = id;
                        }
                        Ok(b)
                    })
                    .collect();
                f(trier(lot))
            });
        }
        let mut lot = Vec::with_capacity(LOT);
        fiches_xml(self.xml.as_deref().unwrap_or_default(), |texte| {
            lot.push(LibraryBook::from_xml(texte).map_err(|_| {
                let debut: String = texte.chars().take(80).collect();
                format!("fiche illisible : {debut}")
            }));
            if lot.len() == LOT {
                f(trier(std::mem::take(&mut lot)))?;
            }
            Ok(())
        })?;
        if lot.is_empty() {
            return Ok(());
        }
        f(trier(lot))
    }

    /// Livres de la source, une ligne de `comicrust_books` chacun, avec leurs chemins d'origine.
    pub fn lignes(
        &mut self,
        table: &Table,
        conv: &mut Convertisseur,
        suivi: &mut Remarques,
        mut f: impl FnMut(Vec<Ligne>, &mut Remarques) -> Result<(), ErreurCopie>,
    ) -> Result<(), ErreurCopie> {
        let rang = table.rang("file");
        if self.comicrack {
            let mut ecartees = Vec::new();
            // Deux emprunts distincts : les fiches écartées sont reportées à la fin.
            self.livres_comicrack(
                |m| ecartees.push(m),
                |livres| {
                    let mut lot = Vec::with_capacity(livres.len());
                    for mut b in livres {
                        if !conv.livre(&mut b) {
                            suivi.sans_correspondance += 1;
                        }
                        let mut l = Vec::new();
                        schema::book_to_row(&b, 0, &mut l);
                        suivi.illisibles += table.canoniser(&mut l);
                        lot.push(l);
                    }
                    f(lot, suivi)
                },
            )?;
            suivi.ecarter(ecartees);
            return Ok(());
        }
        let Some(conn) = &mut self.conn else { return Ok(()) };
        let Some((lecteur, inconnues)) = table.lecteur(conn)? else { return Ok(()) };
        if !inconnues.is_empty() {
            suivi
                .avertissements
                .push(format!("colonnes inconnues de cette version, non copiées : {}", inconnues.join(", ")));
        }
        lecteur.pages(conn, |mut lignes| {
            for l in &mut lignes {
                suivi.illisibles += table.canoniser(l);
                if !conv.ligne(l, rang) {
                    suivi.sans_correspondance += 1;
                }
            }
            f(lignes, suivi)
        })
    }

    /// Listes de la source, lignes de `comicrust_lists`.
    pub fn lignes_listes(
        &mut self,
        table: &Table,
        suivi: &mut Remarques,
        mut f: impl FnMut(Vec<Ligne>) -> Result<(), ErreurCopie>,
    ) -> Result<(), ErreurCopie> {
        if self.comicrack {
            let mut lignes: Vec<Ligne> =
                self.listes_comicrack(&mut suivi.avertissements)?.into_iter().map(ligne_liste).collect();
            for l in &mut lignes {
                table.canoniser(l);
            }
            while !lignes.is_empty() {
                let reste = lignes.split_off(lignes.len().min(LOT));
                f(std::mem::replace(&mut lignes, reste))?;
            }
            return Ok(());
        }
        let Some(conn) = &mut self.conn else { return Ok(()) };
        let Some((lecteur, _)) = table.lecteur(conn)? else { return Ok(()) };
        lecteur.pages(conn, |mut lignes| {
            for l in &mut lignes {
                suivi.illisibles += table.canoniser(l);
            }
            f(lignes)
        })
    }
}

pub(super) fn ligne_liste(r: ListRow) -> Ligne {
    vec![
        Val::Text(r.id),
        r.parent.map_or(Val::Null, Val::Text),
        Val::Int(r.position),
        Val::Text(r.name),
        Val::Text(r.kind),
        Val::Text(r.xml),
    ]
}

/// Ce qui est relevé pendant la lecture.
#[derive(Debug, Default)]
pub(super) struct Remarques {
    pub ecartes: usize,
    pub sans_correspondance: usize,
    pub illisibles: usize,
    pub avertissements: Vec<String>,
}

/// Exemples cités au plus pour un même problème.
pub(super) const EXEMPLES: usize = 20;

impl Remarques {
    pub fn ecarter(&mut self, motifs: Vec<String>) {
        self.ecartes += motifs.len();
        self.citer("fiches écartées", motifs);
    }

    /// Avertissement qui cite les premiers cas.
    pub fn citer(&mut self, quoi: &str, cas: Vec<String>) {
        if cas.is_empty() {
            return;
        }
        let suite = if cas.len() > EXEMPLES { " ; …" } else { "" };
        let debut = cas.iter().take(EXEMPLES).cloned().collect::<Vec<_>>().join(" ; ");
        self.avertissements.push(format!("{} {quoi} : {debut}{suite}", cas.len()));
    }
}

/// Connexion MySQL de session, pour les vérifications d'identité.
pub(super) fn requete_texte(conn: &mut Conn, sql: &str, p: &[Val]) -> Result<Option<String>, Error> {
    Ok(conn.query(sql, p)?.into_iter().next().and_then(|l| l.into_iter().next()).and_then(Val::into_text))
}

/// Mode strict : MySQL refuse une valeur trop longue au lieu de la couper.
pub(super) fn mysql_ecriture(cfg: &DbConfig) -> Result<(Conn, usize), Error> {
    use mysql::prelude::Queryable;
    let mut c = crate::db::connect(cfg)?;
    c.query_drop("SET NAMES utf8mb4").map_err(mysql_err)?;
    c.query_drop("SET SESSION sql_mode = 'STRICT_ALL_TABLES,NO_ENGINE_SUBSTITUTION'").map_err(mysql_err)?;
    let paquet: Option<usize> = c.query_first("SELECT @@max_allowed_packet").map_err(mysql_err)?;
    Ok((Conn::MySql(c), paquet.unwrap_or(4 * 1024 * 1024)))
}
