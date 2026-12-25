//! Base commune du serveur : une base MySQL réglée par un administrateur et partagée par plusieurs comptes,
//! celle de ComicRack ou celle de ComicRust ([`CibleBase`]). Contrat : `docs/docker/API.md`, section 11. L'application Windows n'utilise pas ce module.
//!
//! - [`SourceCommune`] : une par réglage, partagée par tous les comptes (table de correspondance et dossiers
//!   déjà lus, listes de la copie de `ComicDb.xml`, état de la connexion) ;
//! - [`CompteCommun`] : ce qu'un compte en fait (droits, avancement, veille), donné à sa bibliothèque
//!   ([`Biblio::avec_commune`](crate::biblio::Biblio::avec_commune)).
//!
//! **Lecture seule par construction.** [`SourceCommune::config`] est le seul endroit qui donne une connexion
//! à la base commune, et elle porte toujours un cadre avec la table de correspondance. Ce cadre est en
//! lecture seule, sauf pour un administrateur sur une base de ComicRust. MySQL refuse alors lui-même toute
//! écriture. Sur une base de ComicRack, un administrateur peut choisir d'écrire les fiches, et rien d'autre
//! ([`SourceCommune::config_fiches`]) : la session reste en lecture seule. En plus, le serveur appelle
//! [`exiger_cadre`](comicrust_core::db::exiger_cadre) : une connexion sans cadre ne s'ouvre pas.

pub use crate::biblio::copier_avancement;
use crate::lecture_compte::LectureCompte;
use comicrust_core::chemins::Correspondances;
use comicrust_core::comic_lists::{parse_comic_lists, ComicList, ListKind};
use comicrust_core::confinement;
use comicrust_core::db::{avec_delai, Cadre, ComicDatabase, DbConfig, EcritureFiches};
use comicrust_core::library::{LibraryBook, PageInfo};
use comicrust_core::store::{Store, StoreConfig};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant, SystemTime};

/// Seul détail donné à un compte non administrateur quand la base ne répond pas.
pub const INJOIGNABLE: &str = "Bibliothèque commune injoignable.";
/// Copie de `ComicDb.xml` illisible, pour un compte non administrateur.
const LISTES_ILLISIBLES: &str = "Listes momentanément illisibles : la dernière version lue reste affichée.";
/// Pourquoi les listes ne se modifient pas.
pub const LISTES_LECTURE_SEULE: &str =
    "Les listes viennent d'une copie de la bibliothèque ComicRack : elles se modifient dans ComicRack.";
/// Base de ComicRack en écriture : pourquoi le reste ne se modifie pas.
pub const FICHES_SEULEMENT: &str =
    "La base de ComicRack ne reçoit que des modifications de fiches : dossiers, analyse, \
                                    listes, retrait et changement de fichier se font dans ComicRack.";
/// Aucune copie de `ComicDb.xml` n'est réglée.
pub const SANS_LISTES: &str = "Aucune liste : la copie de ComicDb.xml n'est pas réglée.";

/// Taille maximale de la copie de `ComicDb.xml`.
pub const COMICDB_MAX: u64 = 512 * 1024 * 1024;
/// Attente d'une réponse de MySQL pour compter, tester ou sonder. Un serveur peut accepter la connexion et se taire.
pub const DELAI_COURT: Duration = Duration::from_secs(10);
/// Idem, pour lire toute la base.
const DELAI_CHARGEMENT: Duration = Duration::from_secs(30);
/// Attente du chargement d'autres comptes avant de renoncer. Un serveur muet la libère bien plus tôt.
pub(crate) const ATTENTE_TOUR: Duration = Duration::from_secs(60);
/// Trop de comptes chargent la base en même temps.
pub const CHARGEMENTS_EN_COURS: &str =
    "La bibliothèque commune s'ouvre pour d'autres comptes : réessayer dans un instant.";
/// Délai entre deux essais d'une base jamais chargée ; d'ici là, le refus est immédiat.
pub const DELAI_ESSAI: Duration = Duration::from_secs(30);
/// Sans commande ni flux d'événements, un profil ferme sa connexion.
pub const DELAI_VEILLE: Duration = Duration::from_secs(600);
/// Intervalle entre deux contrôles des dossiers de la table (disque monté ou démonté).
const INTERVALLE_DOSSIERS: Duration = Duration::from_secs(30);
/// Intervalle entre deux contrôles de la date de `ComicDb.xml`, tous comptes confondus.
const INTERVALLE_LISTES: Duration = Duration::from_secs(1);
/// Copie illisible mais inchangée : nouvel essai de lecture (erreur passagère du partage).
const INTERVALLE_RELECTURE: Duration = Duration::from_secs(30);

fn verrou<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Nature de la base commune.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CibleBase {
    /// Base de ComicRack : jamais écrite, sauf les fiches sur choix d'un administrateur ; listes lues dans une copie de `ComicDb.xml`.
    Comicrack,
    /// Base de ComicRust : écrite par les administrateurs.
    Autonome,
}

// ───────────────────────────── Listes ─────────────────────────────

type Empreinte = (Option<SystemTime>, u64);

/// Dernière version valable de la copie de `ComicDb.xml`.
#[derive(Clone, Default)]
pub struct EtatComicDb {
    pub items: Arc<Vec<ComicList>>,
    /// Augmente à chaque nouvelle version lue.
    pub numero: u64,
    /// Date du fichier de cette version (`None` : rien de lu).
    pub modifie: Option<SystemTime>,
    /// Pourquoi le fichier présent n'est pas lisible (administrateur seulement).
    pub erreur: Option<String>,
    /// Des critères portent sur le chemin des livres : à calculer avec les chemins de la base.
    pub sur_chemins: bool,
}

#[derive(Default)]
struct LectureListes {
    etat: EtatComicDb,
    /// Fichier du dernier essai de lecture, réussi ou non.
    essaye: Option<(Empreinte, Instant)>,
    controle: Option<Instant>,
}

/// Copie de `ComicDb.xml` déposée sur le serveur. ComicRack n'est jamais lu directement : la copie peut être
/// remplacée à tout moment, être incomplète ou manquer un instant.
pub struct ListesCommunes {
    chemin: PathBuf,
    lecture: Mutex<LectureListes>,
}

fn empreinte(m: &std::fs::Metadata) -> Empreinte {
    (m.modified().ok(), m.len())
}

/// Lit une copie **complète** : la balise racine est fermée, et le fichier n'a pas changé pendant la lecture.
fn lire_comicdb(chemin: &Path) -> Result<(Vec<ComicList>, bool, Empreinte), String> {
    // Un lien vers l'extérieur du serveur n'est pas suivi, un tube ou un périphérique n'est pas ouvert.
    if !confinement::permis(chemin) {
        return Err("fichier absent ou hors des dossiers du serveur".into());
    }
    let etat = || std::fs::metadata(chemin).map_err(|e| e.to_string());
    let avant = etat()?;
    if !avant.is_file() {
        return Err("ce n'est pas un fichier".into());
    }
    if avant.len() > COMICDB_MAX {
        return Err(format!("fichier de plus de {} Mio", COMICDB_MAX / 1024 / 1024));
    }
    let octets = std::fs::read(chemin).map_err(|e| e.to_string())?;
    if empreinte(&etat()?) != empreinte(&avant) || octets.len() as u64 != avant.len() {
        return Err("fichier en cours de copie".into());
    }
    let texte = String::from_utf8_lossy(&octets);
    if !est_complet(&texte) {
        return Err("copie incomplète, ou fichier qui n'est pas un ComicDb.xml".into());
    }
    let listes = parse_comic_lists(&texte).map_err(|e| e.to_string())?;
    let sur_chemins = ["ComicBookDirectoryMatcher", "ComicBookFullPathMatcher", "ComicBookAllPropertiesMatcher"]
        .iter()
        .any(|m| texte.contains(m));
    Ok((listes, sur_chemins, empreinte(&avant)))
}

/// `<ComicDatabase …>` … `</ComicDatabase>` : une copie coupée n'a pas la fin.
fn est_complet(xml: &str) -> bool {
    const RACINE: &str = "ComicDatabase";
    // La déclaration et d'éventuels commentaires tiennent dans le premier kilo-octet.
    let debut: String = xml.chars().take(1024).collect();
    let fin = xml.trim_end().strip_suffix('>').map(str::trim_end);
    debut.contains(&format!("<{RACINE}")) && fin.is_some_and(|f| f.ends_with(&format!("</{RACINE}")))
}

/// Contrôle d'une copie de `ComicDb.xml` avant de la régler : nombre de listes (dossiers compris) et date.
pub fn controler_comicdb(chemin: &Path) -> Result<(usize, Option<SystemTime>), String> {
    fn compter(l: &[ComicList]) -> usize {
        l.iter()
            .map(|x| match &x.kind {
                ListKind::Folder { children, .. } => 1 + compter(children),
                _ => 1,
            })
            .sum()
    }
    lire_comicdb(chemin).map(|(listes, _, lue)| (compter(&listes), lue.0))
}

impl ListesCommunes {
    pub fn nouvelles(chemin: PathBuf) -> Self {
        ListesCommunes { chemin, lecture: Mutex::default() }
    }

    pub fn chemin(&self) -> &Path {
        &self.chemin
    }

    /// Dernière version valable, relue d'abord si le fichier a été remplacé.
    pub fn lire(&self) -> EtatComicDb {
        let mut g = verrou(&self.lecture);
        if g.controle.is_some_and(|t| t.elapsed() < INTERVALLE_LISTES) {
            return g.etat.clone();
        }
        let fichier = std::fs::metadata(&self.chemin).ok().map(|m| empreinte(&m));
        let deja = match (&fichier, &g.essaye) {
            (Some(f), Some((e, quand))) => {
                f == e && (g.etat.erreur.is_none() || quand.elapsed() < INTERVALLE_RELECTURE)
            }
            _ => false,
        };
        if !deja {
            match lire_comicdb(&self.chemin) {
                Ok((items, sur_chemins, lue)) => {
                    if g.etat.modifie.is_none() || *g.etat.items != items {
                        g.etat.items = Arc::new(items);
                    }
                    g.etat.numero += 1;
                    g.etat.sur_chemins = sur_chemins;
                    g.etat.modifie = lue.0;
                    g.etat.erreur = None;
                    g.essaye = Some((lue, Instant::now()));
                }
                Err(e) => {
                    g.etat.erreur = Some(e);
                    g.essaye = fichier.map(|f| (f, Instant::now()));
                }
            }
        }
        g.controle = Some(Instant::now());
        g.etat.clone()
    }
}

// ───────────────────────────── Source ─────────────────────────────

/// Donne la connexion au moment de l'ouvrir : le mot de passe d'un fichier secret peut avoir changé.
pub type Connexion = Box<dyn Fn() -> Result<DbConfig, String> + Send + Sync>;

/// État de la connexion, tous comptes confondus.
#[derive(Debug, Clone, Default)]
pub struct EtatSource {
    /// Dernier échec : quand, et pourquoi (administrateur seulement).
    pub echec: Option<(Instant, String)>,
    pub nb_livres: Option<usize>,
    pub illisibles: usize,
}

/// Dossiers de la table : a-t-elle quelque chose à y lire ?
#[derive(Default)]
struct SuiviDossiers {
    controle: Option<Instant>,
    vus: Vec<bool>,
}

/// Tour de lecture de la base commune, rendu quand il est libéré.
pub struct Tour<'a>(&'a SourceCommune);

impl Drop for Tour<'_> {
    fn drop(&mut self) {
        *verrou(&self.0.occupee) = false;
        self.0.liberee.notify_one();
    }
}

/// Base commune, partagée par les comptes.
pub struct SourceCommune {
    cible: CibleBase,
    connexion: Connexion,
    table: Correspondances,
    /// Fiches de ComicRack modifiables par les administrateurs.
    fiches: bool,
    listes: Option<ListesCommunes>,
    etat: Mutex<EtatSource>,
    dossiers: Mutex<SuiviDossiers>,
    /// Augmente quand des dossiers ont été relus (vérification des fichiers, disque revenu).
    relectures: AtomicU64,
    /// Idem, mais les contenus gardés sont périmés : chaque compte doit relire.
    montages: AtomicU64,
    /// Pages de chaque livre, tenues une seule fois en mémoire pour tous les comptes. Seulement un repère : un livre
    /// que plus personne n'a chargé n'est pas gardé.
    pages: Mutex<HashMap<String, Weak<Vec<PageInfo>>>>,
    /// Un compte lit beaucoup de fiches : voir [`SourceCommune::tour`].
    occupee: Mutex<bool>,
    liberee: Condvar,
    /// Augmente quand un administrateur a écrit : les autres comptes interrogent la base sans attendre.
    ecritures: AtomicU64,
}

impl SourceCommune {
    /// `comicdb` : sans effet pour une base de ComicRust, qui a ses propres listes.
    pub fn nouvelle(
        cible: CibleBase,
        connexion: Connexion,
        table: Correspondances,
        comicdb: Option<PathBuf>,
    ) -> Arc<Self> {
        Self::avec_fiches(cible, connexion, table, comicdb, false)
    }

    /// Comme [`SourceCommune::nouvelle`]. `fiches` : les administrateurs modifient les fiches de ComicRack, choix
    /// explicite et confirmé ; sans effet pour une base de ComicRust.
    pub fn avec_fiches(
        cible: CibleBase,
        connexion: Connexion,
        table: Correspondances,
        comicdb: Option<PathBuf>,
        fiches: bool,
    ) -> Arc<Self> {
        let comicdb = comicdb.filter(|_| cible == CibleBase::Comicrack);
        let source = SourceCommune {
            cible,
            connexion,
            table,
            fiches: fiches && cible == CibleBase::Comicrack,
            listes: comicdb.map(ListesCommunes::nouvelles),
            etat: Mutex::default(),
            dossiers: Mutex::default(),
            relectures: AtomicU64::new(0),
            montages: AtomicU64::new(0),
            ecritures: AtomicU64::new(0),
            pages: Mutex::default(),
            occupee: Mutex::new(false),
            liberee: Condvar::new(),
        };
        source.suivre_dossiers();
        Arc::new(source)
    }

    pub fn cible(&self) -> CibleBase {
        self.cible
    }

    /// Ce compte peut-il tout écrire dans la base (livres, listes, dossiers) ?
    pub fn modifiable(&self, admin: bool) -> bool {
        admin && self.cible == CibleBase::Autonome
    }

    /// Ce compte peut-il modifier les fiches ? Dans une base de ComicRack, ce n'est jamais que cela.
    pub fn fiches_modifiables(&self, admin: bool) -> bool {
        self.modifiable(admin) || (admin && self.fiches)
    }

    /// Connexion pour modifier les fiches de ComicRack : celle de [`SourceCommune::config`], en lecture seule, avec le
    /// droit d'écrire une fiche que le compte voit à jour. `version` : compteur de la fiche telle qu'il la voit.
    pub(crate) fn config_fiches(
        &self,
        admin: bool,
        version: impl Fn(&str) -> Option<i64> + Send + Sync + 'static,
    ) -> Option<DbConfig> {
        if self.cible != CibleBase::Comicrack || !self.fiches_modifiables(admin) {
            return None;
        }
        let mut cfg = self.config(admin).ok()?;
        cfg.cadre.fiches = Some(EcritureFiches::nouvelle(version));
        Some(cfg)
    }

    /// Connexion à la base commune, toujours avec la table. En lecture seule, sauf pour un administrateur sur
    /// une base de ComicRust. Seul accès.
    pub fn config(&self, admin: bool) -> Result<DbConfig, String> {
        let cadre = Cadre {
            lecture_seule: !self.modifiable(admin),
            correspondances: Some(self.table.clone()),
            ..Cadre::default()
        };
        (self.connexion)().map(|c| c.avec_cadre(cadre))
    }

    /// Un compte à la fois lit la base : chacun en tient un instant une copie entière, avant de n'en garder que sa
    /// part. `None` : la place n'est pas libre au bout de `attente`. N'appeler sous aucun verrou de compte.
    pub fn tour(&self, attente: Duration) -> Option<Tour<'_>> {
        let g = verrou(&self.occupee);
        let (mut g, _) = self.liberee.wait_timeout_while(g, attente, |o| *o).unwrap_or_else(PoisonError::into_inner);
        if *g {
            return None;
        }
        *g = true;
        Some(Tour(self))
    }

    /// La base répond-elle ? Nombre de livres.
    pub fn compter(&self) -> Result<usize, String> {
        let cfg = self.config(false)?;
        avec_delai(DELAI_COURT, || match self.cible {
            CibleBase::Comicrack => comicrust_core::db::test_connection(&cfg),
            CibleBase::Autonome => Store::open_existing(&StoreConfig::MySql(cfg.clone())).and_then(|mut s| s.count()),
        })
        .map_err(|e| crate::connexion::masquer(&e.to_string(), &cfg))
    }

    /// Remplace les pages de ces fiches, lues par un compte, par celles **identiques** qu'un autre a déjà en mémoire.
    /// Le contenu ne change pas, et une fiche modifiée ensuite reçoit sa propre copie : rien ne passe d'un compte à
    /// l'autre.
    pub(crate) fn partager_pages(&self, fiches: &mut [LibraryBook]) {
        let mut g = verrou(&self.pages);
        for b in fiches.iter_mut().filter(|b| !b.pages.page.is_empty()) {
            let connues = g.entry(b.id.to_ascii_lowercase()).or_default();
            match connues.upgrade().filter(|p| **p == *b.pages.page) {
                Some(p) => b.pages.page = p,
                None => *connues = Arc::downgrade(&b.pages.page),
            }
        }
        if g.len() > 2 * fiches.len() + 1000 {
            g.retain(|_, p| p.strong_count() > 0);
        }
    }

    pub fn noter_ecriture(&self) {
        self.ecritures.fetch_add(1, Ordering::SeqCst);
    }

    pub(crate) fn ecritures(&self) -> u64 {
        self.ecritures.load(Ordering::SeqCst)
    }

    pub fn table(&self) -> &Correspondances {
        &self.table
    }

    pub fn listes(&self) -> Option<&ListesCommunes> {
        self.listes.as_ref()
    }

    pub fn etat(&self) -> EtatSource {
        verrou(&self.etat).clone()
    }

    pub fn noter_echec(&self, message: &str) {
        verrou(&self.etat).echec = Some((Instant::now(), message.to_string()));
    }

    pub fn noter_succes(&self) {
        verrou(&self.etat).echec = None;
    }

    /// Dernier échec trop récent pour essayer de nouveau.
    fn echec_recent(&self) -> Option<String> {
        verrou(&self.etat).echec.as_ref().filter(|(t, _)| t.elapsed() < DELAI_ESSAI).map(|(_, m)| m.clone())
    }

    /// Un échec date-t-il d'assez longtemps pour réessayer ?
    pub(crate) fn a_reessayer(&self) -> bool {
        self.echec_recent().is_none()
    }

    /// Charge toute la base. `Err` : message détaillé, pour un administrateur. Après un échec récent,
    /// refus immédiat sauf si `forcer`.
    pub fn charger(&self, admin: bool, forcer: bool) -> Result<(DbConfig, ComicDatabase), String> {
        if let Some(m) = self.echec_recent().filter(|_| !forcer) {
            return Err(m);
        }
        // Base pas encore jointe : un serveur muet est reconnu en quelques secondes.
        let connue = verrou(&self.etat).clone();
        let jointe = connue.echec.is_none() && connue.nb_livres.is_some();
        let essai = if jointe { Ok(0) } else { self.compter() };
        let lue = essai.and_then(|_| self.config(admin)).and_then(|cfg| {
            let base = avec_delai(DELAI_CHARGEMENT, || match self.cible {
                CibleBase::Comicrack => ComicDatabase::load(&cfg, None),
                CibleBase::Autonome => {
                    Store::open_existing(&StoreConfig::MySql(cfg.clone())).and_then(|mut s| s.load(None))
                }
            });
            match base {
                Ok(base) => Ok((cfg, base)),
                Err(e) => Err(crate::connexion::masquer(&e.to_string(), &cfg)),
            }
        });
        match &lue {
            Ok((_, base)) => {
                *verrou(&self.etat) =
                    EtatSource { echec: None, nb_livres: Some(base.len()), illisibles: base.unreadable }
            }
            Err(m) => self.noter_echec(m),
        }
        lue
    }

    /// Les dossiers ont été relus : les autres comptes reprennent ce qui a été lu.
    pub(crate) fn dossiers_relus(&self) {
        self.relectures.fetch_add(1, Ordering::SeqCst);
    }

    /// `(relectures, montages)`, après un contrôle des dossiers de la table s'il date.
    pub(crate) fn suivre_dossiers(&self) -> (u64, u64) {
        let mut g = verrou(&self.dossiers);
        if g.controle.is_none_or(|t| t.elapsed() >= INTERVALLE_DOSSIERS) {
            // Un disque non monté laisse en général un dossier vide.
            let vus: Vec<bool> = self
                .table
                .lignes()
                .iter()
                .zip(self.table.presentes())
                .map(|(l, la)| la && std::fs::read_dir(&l.dossier).is_ok_and(|mut d| d.next().is_some()))
                .collect();
            if g.controle.is_some() && vus != g.vus {
                self.montages.fetch_add(1, Ordering::SeqCst);
            }
            g.vus = vus;
            g.controle = Some(Instant::now());
        }
        (self.relectures.load(Ordering::SeqCst), self.montages.load(Ordering::SeqCst))
    }

    /// Tests : le prochain contrôle a lieu tout de suite.
    #[cfg(test)]
    pub(crate) fn oublier_controles(&self) {
        verrou(&self.dossiers).controle = Some(Instant::now() - INTERVALLE_DOSSIERS);
    }
}

// ───────────────────────────── Compte ─────────────────────────────

/// Le compte a-t-il une page ouverte (flux d'événements) ?
pub type Presence = Box<dyn Fn() -> bool + Send + Sync>;

/// Usage de la base commune par un compte.
pub struct CompteCommun {
    source: Arc<SourceCommune>,
    lectures: Result<LectureCompte, String>,
    admin: bool,
    presence: Presence,
    activite: Mutex<Instant>,
    veille: Duration,
}

impl CompteCommun {
    /// `profil` : dossier du compte. `suit_comicrack` : l'administrateur qui a déclaré sien l'avancement de
    /// ComicRack.
    pub fn nouveau(
        source: Arc<SourceCommune>,
        profil: &Path,
        admin: bool,
        suit_comicrack: bool,
        presence: Presence,
    ) -> Self {
        let source_comicrack = source.cible == CibleBase::Comicrack;
        CompteCommun {
            source,
            lectures: LectureCompte::ouvrir(profil, admin && suit_comicrack && source_comicrack),
            admin,
            presence,
            activite: Mutex::new(Instant::now()),
            veille: DELAI_VEILLE,
        }
    }

    /// Délai de veille choisi (tests).
    pub fn avec_veille(self, veille: Duration) -> Self {
        CompteCommun { veille, ..self }
    }

    pub fn source(&self) -> &Arc<SourceCommune> {
        &self.source
    }

    pub fn est_admin(&self) -> bool {
        self.admin
    }

    /// Ce compte peut-il écrire dans la base commune ?
    pub fn modifiable(&self) -> bool {
        self.source.modifiable(self.admin)
    }

    /// Ce compte peut-il modifier les fiches ? Voir [`SourceCommune::fiches_modifiables`].
    pub fn fiches_modifiables(&self) -> bool {
        self.source.fiches_modifiables(self.admin)
    }

    pub fn est_comicrack(&self) -> bool {
        self.source.cible == CibleBase::Comicrack
    }

    /// Avancement du compte ; `Err` : fichier illisible (il n'est ni remplacé ni effacé).
    pub fn lectures(&self) -> Result<&LectureCompte, String> {
        self.lectures.as_ref().map_err(Clone::clone)
    }

    pub fn suit_comicrack(&self) -> bool {
        self.lectures.as_ref().is_ok_and(LectureCompte::suit_comicrack)
    }

    /// Message à montrer pour un échec de connexion : le détail nomme le serveur et l'utilisateur MySQL.
    pub fn message(&self, detail: &str) -> String {
        if self.admin { detail } else { INJOIGNABLE }.to_string()
    }

    /// Message pour des listes illisibles : le détail nomme le fichier.
    pub(crate) fn message_listes(&self, detail: &str) -> String {
        match self.source.listes().filter(|_| self.admin) {
            Some(l) => format!("{} : {detail}. La dernière version lue reste affichée.", l.chemin().display()),
            None => LISTES_ILLISIBLES.to_string(),
        }
    }

    /// Le compte se sert de l'application. Vrai s'il était en veille.
    pub(crate) fn noter_activite(&self) -> bool {
        let dormait = self.en_veille();
        *verrou(&self.activite) = Instant::now();
        dormait
    }

    pub(crate) fn en_veille(&self) -> bool {
        if (self.presence)() {
            *verrou(&self.activite) = Instant::now();
            return false;
        }
        verrou(&self.activite).elapsed() >= self.veille
    }
}

#[cfg(test)]
#[path = "tests_commune.rs"]
mod tests;
