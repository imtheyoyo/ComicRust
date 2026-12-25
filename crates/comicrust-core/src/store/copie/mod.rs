//! Copie d'une bibliothèque entière entre deux bases (version Docker, `docs/docker/API.md`, 11.7) :
//! base de ComicRust vers SQLite ou MySQL, ou import d'une bibliothèque ComicRack.
//!
//! ```text
//! examiner_source, examiner_cible   ce qui serait fait, rien n'est écrit
//! copier                            lecture, copie par lots, vérification ; relancé avec le même id : reprise
//! ecrire_avancement (facultatif)    avancement du compte, dans une base personnelle
//! basculer                          la cible devient utilisable ; avant, elle est refusée partout
//! effacer                           retire ce qui a été copié
//! ```
//!
//! Garanties :
//! - **la source n'est jamais modifiée** : fichier SQLite ouvert en lecture seule, session MySQL où le serveur
//!   refuse toute écriture ; tout est lu dans une seule transaction ;
//! - **une copie inachevée n'est jamais prise pour une base** : elle porte un repère (voir [`cible`]) retiré
//!   seulement par [`basculer`], qui exige une vérification réussie ;
//! - la vérification relit toute la cible sur une nouvelle connexion et compare l'empreinte SHA-256 de chaque
//!   livre, liste et dossier à celle calculée pendant la lecture de la source ;
//! - aucun mot de passe dans une erreur, un rapport ou le repère.
//!
//! Mémoire : un lot de 200 livres (8 Mio de texte au plus, hors fiche plus grosse) et une centaine d'octets
//! par livre pour les empreintes. Une **fusion** garde en plus toutes les fiches de ComicRack, et un
//! `ComicDb.xml` est lu en entier (512 Mio au plus).

mod cible;
mod fusion;
mod lignes;
mod source;
#[cfg(test)]
pub(super) mod tests;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use serde::Serialize;
use sha2::{Digest, Sha256};

use super::conn::{Conn, Engine, Val};
use super::retraits::{self, Retrait, RETRAITS};
use super::schema::{self, BOOKS, FOLDERS, LISTS, META, SCHEMA_VERSION};
use super::StoreConfig;
use crate::chemins::Correspondances;
use crate::db::{DbConfig, LoadProgress};
use crate::scanner::path_key;
use crate::Error;
use cible::{provisoire, Repere};
use lignes::{identifiant, Empreinte, Ligne, Table, LOT};
use source::{annexe, hexa, mysql_ecriture, mysql_lecture, sqlite_lecture, Contenu, Convertisseur, Lecture, Remarques};

pub(crate) use cible::refuser_incomplete;
pub use cible::VerrouLong;

// ---------------------------------------------------------------------------------------
// Types publics
// ---------------------------------------------------------------------------------------

/// Bibliothèque à copier. Le cadre d'une connexion est ignoré : la lecture seule est toujours imposée.
#[derive(Debug, Clone)]
pub enum Source {
    /// Base de ComicRust : copie exacte, schéma plus ancien accepté.
    Comicrust(StoreConfig),
    /// Base MySQL de ComicRack ; ses listes et dossiers sont dans `ComicDb.xml`.
    ComicrackMysql { connexion: DbConfig, comicdb: Option<PathBuf> },
    /// `ComicDb.xml` qui contient aussi les livres.
    Comicdb(PathBuf),
}

/// Base qui reçoit la copie.
#[derive(Debug, Clone)]
pub enum Cible {
    /// Chemin **définitif** de la base SQLite. La copie se fait dans `<chemin>.migration`.
    Fichier(PathBuf),
    /// Base MySQL existante ; les tables `comicrust_*` y sont créées. Dans le serveur, donner un cadre
    /// explicite en écriture ([`crate::db::exiger_cadre`]) : `Cadre { lecture_seule: false, correspondances:
    /// Some(..) }`. Sa table est ignorée ici, seul [`Demande::chemins`] compte.
    MySql(DbConfig),
}

/// Que faire d'une cible qui contient déjà des livres, des listes ou des dossiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SiNonVide {
    #[default]
    Refuser,
    /// Fichier seulement : l'ancienne base est gardée sous `comicrust.avant-<date>.db`.
    Remplacer,
    /// Import seulement : dans une copie du fichier, ou **sur place** dans MySQL (alors sans bascule). Les livres
    /// et les listes déjà là ne changent pas.
    Fusionner,
}

/// Page courante, dernière page lue, date et nombre d'ouvertures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Avancement {
    /// Copié avec les livres.
    Avec,
    /// Laissé vide dans la cible (base commune) : voir [`lire_avancement`].
    Sans,
}

/// Forme des chemins écrits dans la cible. Un chemin sans correspondance est gardé tel quel, et compté.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chemins {
    TelsQuels,
    /// `\\SERVEUR\partage\...` devient `/bd/...`, aux noms réels du disque.
    VersConteneur(Correspondances),
    /// `/bd/...` devient `\\SERVEUR\partage\...` (base partagée avec l'application Windows).
    VersBase(Correspondances),
    /// Ajout à une base qui a sa propre table `base` : un chemin qu'elle couvre reste tel quel. Un autre est
    /// converti par `source`, puis mis en forme de la base si une ligne de `base` le permet ; sinon il garde la
    /// forme du conteneur, lisible elle aussi.
    VersCommune {
        base: Correspondances,
        source: Correspondances,
    },
}

/// Copie demandée. Une reprise donne la même demande, `id` compris.
#[derive(Debug, Clone)]
pub struct Demande {
    pub id: String,
    pub source: Source,
    pub cible: Cible,
    pub si_non_vide: SiNonVide,
    pub avancement: Avancement,
    pub chemins: Chemins,
    pub listes: bool,
    pub dossiers: bool,
}

/// Échec. Le message, en français et sans mot de passe, est destiné à l'administrateur.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErreurCopie {
    /// Demande ou fichier incorrect (`400`).
    #[error("{0}")]
    Invalide(String),
    /// Cible non vide, autre migration, source modifiée, base ouverte (`409`).
    #[error("{0}")]
    Conflit(String),
    /// Base ou disque en défaut (`503`) : la copie pourra être reprise.
    #[error("{0}")]
    Base(String),
    /// Arrêt demandé : la copie peut être reprise ou effacée.
    #[error("Migration annulée.")]
    Annulee,
}

impl From<Error> for ErreurCopie {
    fn from(e: Error) -> Self {
        match e {
            Error::Conflict(m) => Self::Conflit(m),
            e => Self::Base(e.to_string()),
        }
    }
}

/// Étape en cours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Etape {
    Lecture,
    Copie,
    Verification,
}

/// Suivi d'une copie, lu depuis un autre fil. En créer un neuf pour chaque appel de [`copier`].
#[derive(Debug, Default)]
pub struct Suivi {
    etape: AtomicU8,
    avance: LoadProgress,
    annule: AtomicBool,
}

impl Suivi {
    pub fn etape(&self) -> Etape {
        match self.etape.load(Ordering::Relaxed) {
            0 => Etape::Lecture,
            1 => Etape::Copie,
            _ => Etape::Verification,
        }
    }

    /// Éléments (livres, listes, dossiers) traités et total de l'étape.
    pub fn avancee(&self) -> (usize, usize) {
        self.avance.get()
    }

    /// Demande l'arrêt, effectif entre deux lots.
    pub fn annuler(&self) {
        self.annule.store(true, Ordering::Relaxed);
    }

    fn passer(&self, etape: Etape, total: usize) {
        self.avance.done.store(0, Ordering::Relaxed);
        self.avance.total.store(total, Ordering::Relaxed);
        self.etape.store(etape as u8, Ordering::Relaxed);
    }

    fn avancer(&self, n: usize) -> Result<(), ErreurCopie> {
        self.avance.done.fetch_add(n, Ordering::Relaxed);
        if self.annule.load(Ordering::Relaxed) {
            return Err(ErreurCopie::Annulee);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Nature {
    Copie,
    Import,
    Fusion,
}

/// `differents` : absents de la cible, modifiés, ou en trop.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Compte {
    pub source: usize,
    pub cible: usize,
    pub differents: usize,
}

/// Bilan d'une copie menée à son terme.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rapport {
    pub nature: Nature,
    /// Vérification sans aucun écart. Faux : la bascule est refusée.
    pub reussie: bool,
    /// Faux pour une fusion sur place dans MySQL, déjà terminée.
    pub a_basculer: bool,
    pub source: String,
    pub cible: String,
    pub livres: Compte,
    pub listes: Compte,
    pub dossiers: Compte,
    pub ajoutes: usize,
    /// Fusion : livres de ComicRack déjà dans la base (même identifiant ou même fichier), laissés tels quels.
    pub conserves: usize,
    pub mis_a_jour: usize,
    /// Fiches de ComicRack illisibles, sans identifiant ou en double.
    pub ecartes: usize,
    pub sans_correspondance: usize,
    /// Livres de la source qui ont un avancement ; dans une fusion, ceux dont il est repris.
    pub lectures: usize,
    /// Livres dont le fichier est aussi celui d'un autre livre.
    pub doublons: usize,
    pub avertissements: Vec<String>,
}

/// Livres de ComicRack déjà présents dans la base où ils doivent s'ajouter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rapprochement {
    pub ajoutes: usize,
    pub conserves: usize,
    /// Identifiant de ComicRack (minuscules) vers celui du livre gardé, le même ou un autre.
    pub ids: HashMap<String, String>,
}

/// Source, sans rien écrire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExamenSource {
    pub description: String,
    pub livres: usize,
    pub listes: usize,
    pub dossiers: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EtatSchema {
    Absent,
    Ancien,
    Present,
    /// Version ultérieure de ComicRust : base refusée.
    Recent,
}

/// Cible, sans rien créer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExamenCible {
    pub description: String,
    pub livres: usize,
    pub listes: usize,
    pub dossiers: usize,
    pub vide: bool,
    pub schema: EtatSchema,
    /// Identifiant de la migration inachevée qui occupe la cible.
    pub migration: Option<String>,
    /// Cette migration est vérifiée : il reste à basculer.
    pub verifiee: bool,
}

/// Avancement d'un livre.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LectureLivre {
    pub id: String,
    pub page_courante: Option<u32>,
    pub derniere_page: Option<u32>,
    /// Date ISO 8601, telle qu'enregistrée.
    pub ouvert: Option<String>,
    pub ouvertures: Option<u32>,
}

// ---------------------------------------------------------------------------------------
// Fonctions publiques
// ---------------------------------------------------------------------------------------

/// Compte ce que contient la source.
pub fn examiner_source(source: &Source) -> Result<ExamenSource, ErreurCopie> {
    proteger(&[source.connexion()], || {
        let l = Lecture::ouvrir(source)?;
        Ok(ExamenSource {
            description: source.describe(),
            livres: l.livres,
            listes: l.listes,
            dossiers: l.dossiers.len(),
        })
    })
}

/// Fichier de chaque livre de la source, pour [`chemins::apercu`](crate::chemins::apercu).
pub fn chemins_source(source: &Source) -> Result<Vec<Option<String>>, ErreurCopie> {
    proteger(&[source.connexion()], || {
        let table = Table::livres();
        let rang = table.rang("file");
        let mut chemins = Vec::new();
        Lecture::ouvrir(source)?.lignes(
            &table,
            &mut Convertisseur::TelsQuels,
            &mut Remarques::default(),
            |lignes, _| {
                chemins.extend(lignes.into_iter().map(|mut l| l.swap_remove(rang).into_text()));
                Ok(())
            },
        )?;
        Ok(chemins)
    })
}

/// Examine la base cible sans rien y créer. Un fichier absent est vide.
pub fn examiner_cible(cible: &Cible) -> Result<ExamenCible, ErreurCopie> {
    proteger(&[cible.connexion()], || {
        let (contenu, repere) = match cible {
            Cible::MySql(cfg) => {
                let mut conn = mysql_lecture(cfg)?;
                (Contenu::lire(&mut conn)?, Repere::lire(&mut conn)?)
            }
            Cible::Fichier(p) => {
                let prov = provisoire(p);
                let repere = if prov.exists() { Repere::lire(&mut sqlite_lecture(&prov)?)? } else { None };
                (contenu_fichier(p)?, repere)
            }
        };
        Ok(ExamenCible {
            description: cible.describe(),
            livres: contenu.livres,
            listes: contenu.listes,
            dossiers: contenu.dossiers.len(),
            vide: contenu.vide(),
            schema: match contenu.schema {
                None => EtatSchema::Absent,
                Some(v) if v < SCHEMA_VERSION => EtatSchema::Ancien,
                Some(SCHEMA_VERSION) => EtatSchema::Present,
                Some(_) => EtatSchema::Recent,
            },
            verifiee: repere.as_ref().is_some_and(|r| r.verifiee),
            migration: repere.map(|r| r.id),
        })
    })
}

/// Compare la source ComicRack et la base cible d'une fusion, sans rien écrire. `copie` : dans la copie en attente
/// de bascule, où tous les livres de la source se retrouvent.
pub fn rapprocher(demande: &Demande, copie: bool) -> Result<Rapprochement, ErreurCopie> {
    proteger(&[demande.source.connexion(), demande.cible.connexion()], || fusion::rapprocher(demande, copie))
}

/// Copie puis vérifie. Bloque jusqu'à la fin. Relancée avec la même demande après une annulation, une erreur
/// ou une panne, elle reprend : la source est relue, seules les lignes différentes sont réécrites.
///
/// Le verrou [`VerrouLong`] de la cible MySQL est pris ici : l'appelant ne doit pas le tenir.
pub fn copier(demande: &Demande, suivi: &Suivi) -> Result<Rapport, ErreurCopie> {
    let connexions = [demande.source.connexion(), demande.cible.connexion()];
    let mut rapport = proteger(&connexions, || copier_brut(demande, suivi))?;
    for a in &mut rapport.avertissements {
        *a = masquer(&connexions, std::mem::take(a));
    }
    Ok(rapport)
}

/// Rend la cible utilisable. Exige une copie vérifiée, et que ni la source ni la cible n'aient changé depuis.
/// Rend l'emplacement de l'ancienne base (fichier). Peut être relancée après une coupure.
///
/// Fichier : la base remplacée doit être fermée dans tout le programme.
pub fn basculer(demande: &Demande) -> Result<Option<PathBuf>, ErreurCopie> {
    proteger(&[demande.source.connexion(), demande.cible.connexion()], || basculer_brut(demande))
}

/// Retire ce que la migration `id` a écrit. Sans effet si c'est déjà fait. Une cible qui porte le repère d'une
/// autre migration, ou aucun repère, n'est pas touchée (`Conflit`).
pub fn effacer(cible: &Cible, id: &str) -> Result<(), ErreurCopie> {
    proteger(&[cible.connexion()], || effacer_brut(cible, id))
}

/// Avancement enregistré dans la source, par lots. Livres jamais ouverts omis.
pub fn lire_avancement(
    source: &Source,
    mut recevoir: impl FnMut(&[LectureLivre]) -> Result<(), String>,
) -> Result<(), ErreurCopie> {
    proteger(&[source.connexion()], || {
        let table = Table::livres();
        let rangs = rangs_lecture(&table);
        Lecture::ouvrir(source)?.lignes(
            &table,
            &mut Convertisseur::TelsQuels,
            &mut Remarques::default(),
            |lignes, _| {
                let lot: Vec<LectureLivre> =
                    lignes.iter().filter(|l| a_ete_lu(l, &rangs)).map(|l| lecture_de(l, &rangs)).collect();
                if lot.is_empty() {
                    return Ok(());
                }
                recevoir(&lot).map_err(ErreurCopie::Base)
            },
        )
    })
}

/// Écrit l'avancement d'un compte dans la copie vérifiée de sa base personnelle, avant la bascule. `fichier` :
/// chemin définitif de la base. Rend le nombre de livres trouvés. Une reprise de la copie l'efface.
pub fn ecrire_avancement(fichier: &std::path::Path, id: &str, lectures: &[LectureLivre]) -> Result<usize, ErreurCopie> {
    let prov = provisoire(fichier);
    if !prov.is_file() {
        return Err(aucune(id));
    }
    let mut conn = Conn::open_sqlite(&prov)?;
    let repere = Repere::lire(&mut conn)?.filter(|r| r.id == id && r.verifiee).ok_or_else(|| aucune(id))?;
    let nombre = |v: Option<u32>| v.map_or(Val::Null, |v| Val::Int(v.into()));
    Ok(repere.ecriture(&mut conn, |conn| {
        let mut n = 0;
        for l in lectures {
            n += conn.exec(
                &format!(
                    "UPDATE {BOOKS} SET `current_page` = ?, `last_page_read` = ?, `opened` = ?, `open_count` = ? \
                     WHERE `id` = ?"
                ),
                &[
                    nombre(l.page_courante),
                    nombre(l.derniere_page),
                    l.ouvert.clone().map_or(Val::Null, Val::Text),
                    nombre(l.ouvertures),
                    Val::Text(l.id.clone()),
                ],
            )? as usize;
        }
        Ok(n)
    })?)
}

// ---------------------------------------------------------------------------------------
// Mot de passe
// ---------------------------------------------------------------------------------------

fn masquer(connexions: &[Option<&DbConfig>], texte: String) -> String {
    connexions.iter().flatten().fold(texte, |t, c| c.sans_mot_de_passe(t))
}

fn proteger<T>(connexions: &[Option<&DbConfig>], f: impl FnOnce() -> Result<T, ErreurCopie>) -> Result<T, ErreurCopie> {
    f().map_err(|e| match e {
        ErreurCopie::Invalide(m) => ErreurCopie::Invalide(masquer(connexions, m)),
        ErreurCopie::Conflit(m) => ErreurCopie::Conflit(masquer(connexions, m)),
        ErreurCopie::Base(m) => ErreurCopie::Base(masquer(connexions, m)),
        ErreurCopie::Annulee => ErreurCopie::Annulee,
    })
}

impl Source {
    fn connexion(&self) -> Option<&DbConfig> {
        match self {
            Source::Comicrust(StoreConfig::MySql(c)) | Source::ComicrackMysql { connexion: c, .. } => Some(c),
            _ => None,
        }
    }

    /// Description sans mot de passe.
    pub fn describe(&self) -> String {
        match self {
            Source::Comicrust(c) => c.describe(),
            Source::ComicrackMysql { connexion, .. } => format!("ComicRack, MySQL {}", connexion.describe()),
            Source::Comicdb(p) => format!("ComicRack, {}", p.display()),
        }
    }

    fn comicrack(&self) -> bool {
        !matches!(self, Source::Comicrust(_))
    }
}

impl Cible {
    fn connexion(&self) -> Option<&DbConfig> {
        match self {
            Cible::MySql(c) => Some(c),
            Cible::Fichier(_) => None,
        }
    }
}

// ---------------------------------------------------------------------------------------
// Copie
// ---------------------------------------------------------------------------------------

/// Coupure simulée : chaque point de passage peut être, dans les tests, l'endroit où le programme s'arrête.
#[cfg(not(test))]
fn point() -> Result<(), Error> {
    Ok(())
}
#[cfg(test)]
use tests::point;

fn aucune(id: &str) -> ErreurCopie {
    ErreurCopie::Conflit(format!("Aucune copie vérifiée de la migration {id} dans cette base."))
}

/// Contenu d'un fichier de base, vide s'il n'existe pas.
fn contenu_fichier(p: &std::path::Path) -> Result<Contenu, ErreurCopie> {
    if !p.exists() {
        return Ok(Contenu::default());
    }
    let mut conn = sqlite_lecture(p)?;
    let c = Contenu::lire(&mut conn)?;
    if c.schema.is_none() && lignes::entier(&mut conn, "SELECT COUNT(*) FROM sqlite_master")? > 0 {
        return Err(ErreurCopie::Invalide(format!("{} n'est pas une base de ComicRust.", p.display())));
    }
    Ok(c)
}

fn trop_recente(c: &Contenu) -> Result<(), ErreurCopie> {
    match c.schema {
        Some(v) if v > SCHEMA_VERSION => Err(ErreurCopie::Invalide(format!(
            "base cible créée par une version plus récente de ComicRust (schéma {v}, celle-ci gère le {SCHEMA_VERSION})"
        ))),
        _ => Ok(()),
    }
}

impl Demande {
    fn valider(&self) -> Result<(), ErreurCopie> {
        let refus = |m: &str| Err(ErreurCopie::Invalide(m.into()));
        if self.id.trim().is_empty() {
            return refus("migration sans identifiant");
        }
        if self.si_non_vide == SiNonVide::Fusionner && !self.source.comicrack() {
            return refus("seule une bibliothèque ComicRack peut être fusionnée");
        }
        if self.source.comicrack() && matches!(self.chemins, Chemins::VersBase(_)) {
            return refus("les chemins de ComicRack sont déjà en forme de la base");
        }
        if let Cible::MySql(c) = &self.cible {
            if self.si_non_vide == SiNonVide::Remplacer {
                return refus("une base MySQL n'est jamais remplacée : elle doit être vide");
            }
            if c.cadre.lecture_seule {
                return refus(crate::db::LECTURE_SEULE);
            }
        }
        if let (Source::Comicrust(s), Cible::Fichier(c)) = (&self.source, &self.cible) {
            if let Some(s) = s.sqlite_path()? {
                let memes = |c: &std::path::Path| s == c || same_file::is_same_file(&s, c).unwrap_or(false);
                if memes(c) || memes(&provisoire(c)) {
                    return refus("la source et la cible sont la même base");
                }
            }
        }
        Ok(())
    }

    /// Ce qui doit rester identique d'une reprise à l'autre (l'utilisateur MySQL peut changer).
    fn empreinte(&self) -> String {
        let serveur = |c: &DbConfig| format!("{}:{}/{}", c.host, c.port, c.database);
        let source = match &self.source {
            Source::Comicrust(StoreConfig::MySql(c)) => format!("autonome {}", serveur(c)),
            Source::Comicrust(c) => c.describe(),
            Source::ComicrackMysql { connexion, comicdb } => format!("comicrack {} {comicdb:?}", serveur(connexion)),
            Source::Comicdb(p) => format!("comicdb {p:?}"),
        };
        let chemins = match &self.chemins {
            Chemins::TelsQuels => String::new(),
            Chemins::VersConteneur(t) => format!("conteneur {:?}", t.lignes()),
            Chemins::VersBase(t) => format!("base {:?}", t.lignes()),
            Chemins::VersCommune { base, source } => format!("commune {:?} {:?}", base.lignes(), source.lignes()),
        };
        let options = (self.si_non_vide, self.avancement, self.listes, self.dossiers);
        hexa(&Sha256::digest(format!("{source}\0{chemins}\0{options:?}")))
    }

    fn repere(&self, source: &Lecture, origine: Option<String>) -> Repere {
        Repere {
            id: self.id.clone(),
            jeton: uuid::Uuid::new_v4().to_string(),
            demande: self.empreinte(),
            verifiee: false,
            debut: chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
            source: source.etat.clone(),
            cible: String::new(),
            origine,
        }
    }

    /// Le repère trouvé dans la cible est-il celui de cette demande ?
    fn reconnaitre(&self, r: &Repere) -> Result<(), ErreurCopie> {
        if r.id != self.id {
            return Err(ErreurCopie::Conflit(format!(
                "Cette base est occupée par une autre migration, commencée le {} : reprends-la ou efface-la.",
                r.debut
            )));
        }
        if r.demande != self.empreinte() {
            return Err(ErreurCopie::Conflit(
                "La migration a été commencée avec une autre source ou d'autres options : efface-la d'abord.".into(),
            ));
        }
        Ok(())
    }

    fn non_vide(&self, c: &Contenu) -> ErreurCopie {
        ErreurCopie::Conflit(format!(
            "La base cible n'est pas vide ({} livres, {} listes, {} dossiers) : {}",
            c.livres,
            c.listes,
            c.dossiers.len(),
            self.cible.describe()
        ))
    }
}

/// Cible prête à recevoir la copie.
struct Chantier {
    conn: Conn,
    repere: Repere,
    /// Une copie précédente a déjà écrit : comparer avant d'écrire.
    reprise: bool,
    paquet: usize,
    verrou: Option<VerrouLong>,
}

fn copier_brut(d: &Demande, suivi: &Suivi) -> Result<Rapport, ErreurCopie> {
    d.valider()?;
    suivi.passer(Etape::Lecture, 0);
    suivi.avancer(0)?;
    let mut source = Lecture::ouvrir(&d.source)?;
    if d.source.comicrack() && source.livres == 0 {
        return Err(ErreurCopie::Invalide(match d.source {
            Source::Comicdb(_) => {
                "Ce ComicDb.xml ne contient aucun livre : ComicRack les range sans doute dans MySQL.".into()
            }
            _ => "La base MySQL de ComicRack ne contient aucun livre.".into(),
        }));
    }
    point()?;
    let chantier = match &d.cible {
        Cible::Fichier(p) => ouvrir_fichier(d, p, &source)?,
        Cible::MySql(cfg) => match ouvrir_mysql(d, cfg, &mut source)? {
            Ok(c) => c,
            Err((conn, paquet, _verrou)) => return fusion::sur_place(d, conn, paquet, &mut source, suivi),
        },
    };
    point()?;
    if chantier.repere.origine.is_some() {
        return fusion::dans_une_copie(d, chantier, &mut source, suivi);
    }
    copier_lignes(d, chantier, &mut source, suivi)
}

fn preparer_schema(conn: &mut Conn) -> Result<(), Error> {
    if !schema::up_to_date(conn) {
        conn.write_tx(schema::ensure)?;
    }
    Ok(())
}

/// Pose le repère si la base est toujours libre.
fn poser(conn: &mut Conn, repere: &Repere) -> Result<(), ErreurCopie> {
    let libre = conn.write_tx(|conn| {
        // Prend d'abord le verrou d'une ligne commune : deux migrations passent l'une après l'autre.
        conn.exec(&format!("UPDATE {META} SET `value` = `value` WHERE `key` = 'update_counter'"), &[])?;
        let libre = Repere::lire(conn)?.is_none() && (repere.origine.is_some() || Contenu::lire(conn)?.vide());
        if libre {
            repere.ecrire(conn)?;
        }
        Ok(libre)
    })?;
    if !libre {
        return Err(ErreurCopie::Conflit("La base cible vient d'être occupée par une autre opération.".into()));
    }
    Ok(())
}

/// Reprend un repère existant sous un nouveau jeton.
fn reprendre(conn: &mut Conn, ancien: &Repere, nouveau: &Repere) -> Result<(), ErreurCopie> {
    Ok(ancien.ecriture(conn, |conn| nouveau.ecrire(conn))?)
}

fn ouvrir_fichier(d: &Demande, p: &std::path::Path, source: &Lecture) -> Result<Chantier, ErreurCopie> {
    let actuelle = contenu_fichier(p)?;
    trop_recente(&actuelle)?;
    if !actuelle.vide() && d.si_non_vide == SiNonVide::Refuser {
        return Err(d.non_vide(&actuelle));
    }
    // Fusion : les livres de ComicRack s'ajoutent à une copie de la base.
    let origine = (!actuelle.vide() && d.si_non_vide == SiNonVide::Fusionner).then(|| actuelle.etat.clone());
    let prov = provisoire(p);
    let repere = d.repere(source, origine);
    let chantier = |conn, reprise| Chantier { conn, repere: repere.clone(), reprise, paquet: usize::MAX, verrou: None };
    if prov.exists() {
        let mut conn = sqlite_lecture(&prov)?;
        match Repere::lire(&mut conn)? {
            Some(r) => {
                d.reconnaitre(&r)?;
                drop(conn);
                // Fusion : une copie commencée ne distingue plus ce qui était déjà là, on repart de la base.
                if r.origine.is_none() && repere.origine.is_none() {
                    let mut conn = Conn::open_sqlite(&prov)?;
                    reprendre(&mut conn, &r, &repere)?;
                    preparer_schema(&mut conn)?;
                    return Ok(chantier(conn, true));
                }
            }
            None if cible::terminee(&mut conn, &d.id)? => {
                return Err(ErreurCopie::Conflit("Cette migration est prête : termine la bascule.".into()));
            }
            // Arrêt avant la pose du repère. Fichier refermé : Windows n'efface pas un fichier ouvert.
            None if Contenu::lire(&mut conn)?.vide() => drop(conn),
            None => {
                return Err(ErreurCopie::Conflit(format!(
                    "Le fichier {} contient des livres et n'appartient à aucune migration : déplace-le.",
                    prov.display()
                )))
            }
        }
        cible::effacer_fichiers(&prov)?;
    }
    if let Some(dossier) = prov.parent() {
        std::fs::create_dir_all(dossier).map_err(Error::from)?;
    }
    if repere.origine.is_some() {
        // Copie complète, puis repère, puis nom définitif : une copie coupée n'est jamais reprise.
        let partiel = annexe(&prov, ".partiel");
        cible::effacer_fichiers(&partiel)?;
        let Conn::Sqlite(c) = sqlite_lecture(p)? else { unreachable!("fichier SQLite") };
        c.pragma_update(None, "query_only", false).map_err(super::conn::sqlite_err)?;
        c.execute("VACUUM INTO ?", [partiel.to_string_lossy()]).map_err(super::conn::sqlite_err)?;
        drop(c);
        point()?;
        let mut conn = Conn::open_sqlite(&partiel)?;
        preparer_schema(&mut conn)?;
        poser(&mut conn, &repere)?;
        cible::refermer(conn, &partiel)?;
        point()?;
        std::fs::rename(&partiel, &prov).map_err(Error::from)?;
        return Ok(chantier(Conn::open_sqlite(&prov)?, false));
    }
    let mut conn = Conn::open_sqlite(&prov)?;
    point()?;
    preparer_schema(&mut conn)?;
    point()?;
    poser(&mut conn, &repere)?;
    Ok(chantier(conn, false))
}

/// `Ok(Err(..))` : fusion sur place, sans repère.
#[allow(clippy::type_complexity)]
fn ouvrir_mysql(
    d: &Demande,
    cfg: &DbConfig,
    source: &mut Lecture,
) -> Result<Result<Chantier, (Conn, usize, VerrouLong)>, ErreurCopie> {
    let mut verrou = VerrouLong::prendre(cfg)?
        .ok_or_else(|| ErreurCopie::Conflit("Une analyse ou une migration est déjà en cours sur cette base.".into()))?;
    if let (Source::Comicrust(StoreConfig::MySql(_)), Some(conn)) = (&d.source, &mut source.conn) {
        if verrou.meme_base(conn)? {
            return Err(ErreurCopie::Invalide("la source et la cible sont la même base".into()));
        }
    }
    let (mut conn, paquet) = mysql_ecriture(cfg)?;
    let contenu = Contenu::lire(&mut conn)?;
    trop_recente(&contenu)?;
    let ancien = Repere::lire(&mut conn)?;
    if let Some(r) = &ancien {
        d.reconnaitre(r)?;
    } else if !contenu.vide() || d.si_non_vide == SiNonVide::Fusionner {
        // Même vide : une base commune en service reste ouverte et garde son réglage, sans bascule.
        if d.si_non_vide != SiNonVide::Fusionner {
            return Err(d.non_vide(&contenu));
        }
        preparer_schema(&mut conn)?;
        return Ok(Err((conn, paquet, verrou)));
    }
    point()?;
    preparer_schema(&mut conn)?;
    point()?;
    let repere = d.repere(source, None);
    match &ancien {
        Some(r) => reprendre(&mut conn, r, &repere)?,
        None => poser(&mut conn, &repere)?,
    }
    Ok(Ok(Chantier { conn, repere, reprise: ancien.is_some(), paquet, verrou: Some(verrou) }))
}

/// Ce que la cible doit contenir.
#[derive(Default)]
struct Attendu {
    livres: HashMap<String, Empreinte>,
    listes: HashMap<String, Empreinte>,
    dossiers: Vec<String>,
}

/// Lignes écrites pendant la copie.
#[derive(Default)]
struct Ecrits {
    ajoutes: usize,
    mis_a_jour: usize,
    refus: Vec<String>,
}

impl Chantier {
    /// Écrit un lot dans une transaction ; en reprise, seulement les lignes différentes.
    fn ecrire(
        &mut self,
        table: &Table,
        lignes: Vec<Ligne>,
        attendu: &mut HashMap<String, Empreinte>,
        ecrits: &mut Ecrits,
    ) -> Result<(), ErreurCopie> {
        let mut empreintes: HashMap<String, Empreinte> =
            lignes.iter().map(|l| (identifiant(l), table.empreinte(l))).collect();
        let Chantier { conn, repere, reprise, paquet, .. } = self;
        let (nouveaux, changes, refus) = repere.ecriture(conn, |conn| {
            let mut perimes = Vec::new();
            let mut pareils: HashSet<String> = HashSet::new();
            if *reprise {
                let ids: Vec<String> = lignes.iter().map(identifiant).collect();
                for mut l in table.par_identifiants(conn, &ids)? {
                    table.canoniser(&mut l);
                    let id = identifiant(&l);
                    if empreintes.get(&id) == Some(&table.empreinte(&l)) {
                        pareils.insert(id);
                    } else {
                        perimes.push(id);
                    }
                }
                table.supprimer(conn, &perimes)?;
            }
            let a_ecrire: Vec<Ligne> =
                lignes.into_iter().filter(|l| pareils.is_empty() || !pareils.contains(&identifiant(l))).collect();
            let refus = table.inserer(conn, &a_ecrire, *paquet)?;
            point()?;
            Ok(((a_ecrire.len() - refus.len()).saturating_sub(perimes.len()), perimes.len(), refus))
        })?;
        point()?;
        if table.nom == BOOKS {
            ecrits.ajoutes += nouveaux;
            ecrits.mis_a_jour += changes;
        }
        ecrits.refus.extend(refus.into_iter().map(|(id, motif)| format!("{id} : {motif}")));
        attendu.extend(empreintes.drain());
        Ok(())
    }

    /// En reprise : retire les lignes disparues de la source.
    fn retirer_disparues(&mut self, table: &Table, attendu: &HashMap<String, Empreinte>) -> Result<(), ErreurCopie> {
        if !self.reprise {
            return Ok(());
        }
        let ids = self.conn.query(&format!("SELECT `id` FROM {}", table.nom), &[])?;
        let disparues: Vec<String> = ids.iter().map(identifiant).filter(|id| !attendu.contains_key(id)).collect();
        for lot in disparues.chunks(LOT) {
            self.repere.ecriture(&mut self.conn, |conn| table.supprimer(conn, lot))?;
        }
        Ok(())
    }

    fn ecrire_dossiers(&mut self, dossiers: &[String]) -> Result<(), ErreurCopie> {
        self.repere.ecriture(&mut self.conn, |conn| {
            conn.exec(&format!("DELETE FROM {FOLDERS}"), &[])?;
            for d in dossiers {
                let v = Val::Text(d.clone());
                match conn.engine() {
                    Engine::Sqlite => conn.exec(&format!("INSERT INTO {FOLDERS} (`path`) VALUES (?)"), &[v])?,
                    Engine::MySql => conn.exec(
                        &format!("INSERT INTO {FOLDERS} (`path_hash`, `path`) VALUES (SHA2(?, 256), ?)"),
                        &[v.clone(), v],
                    )?,
                };
            }
            point()
        })?;
        Ok(point()?)
    }

    /// Fichiers retirés volontairement : ils suivent la bibliothèque.
    fn ecrire_retraits(&mut self, retires: &[Retrait]) -> Result<(), ErreurCopie> {
        if retires.is_empty() && !retraits::existe(&mut self.conn)? {
            return Ok(());
        }
        retraits::creer(&mut self.conn)?;
        self.repere.ecriture(&mut self.conn, |conn| {
            conn.exec(&format!("DELETE FROM {RETRAITS}"), &[])?;
            retires.iter().try_for_each(|r| retraits::poser(conn, r))
        })?;
        Ok(point()?)
    }

    fn fixer_compteurs(&mut self, valeurs: [i64; 3]) -> Result<(), ErreurCopie> {
        self.repere.ecriture(&mut self.conn, |conn| {
            for (cle, v) in ["update_counter", "delete_counter", "lists_counter"].into_iter().zip(valeurs) {
                conn.exec(
                    &format!("UPDATE {META} SET `value` = ? WHERE `key` = ?"),
                    &[Val::Text(v.to_string()), Val::Text(cle.into())],
                )?;
            }
            Ok(())
        })?;
        Ok(())
    }
}

fn compteurs(conn: &mut Conn) -> Result<[i64; 3], Error> {
    if lignes::colonnes(conn, META)?.is_empty() {
        return Ok([0; 3]);
    }
    let mut lire = |cle| schema::meta_int(conn, cle);
    Ok([lire("update_counter")?, lire("delete_counter")?, lire("lists_counter")?])
}

/// Page courante, dernière page lue, date et nombre d'ouvertures.
const COLONNES_LECTURE: [&str; 4] = ["current_page", "last_page_read", "opened", "open_count"];

fn rangs_lecture(table: &Table) -> [usize; 4] {
    COLONNES_LECTURE.map(|c| table.rang(c))
}

fn a_ete_lu(l: &Ligne, rangs: &[usize; 4]) -> bool {
    rangs.iter().any(|&r| !matches!(l[r], Val::Null | Val::Int(0)))
}

fn lecture_de(l: &Ligne, rangs: &[usize; 4]) -> LectureLivre {
    let nombre = |r: usize| l[r].as_i64().and_then(|v| u32::try_from(v).ok());
    LectureLivre {
        id: identifiant(l),
        page_courante: nombre(rangs[0]),
        derniere_page: nombre(rangs[1]),
        ouvert: l[rangs[2]].clone().into_text(),
        ouvertures: nombre(rangs[3]),
    }
}

/// Compte les livres dont le fichier est aussi celui d'un autre.
#[derive(Default)]
struct Doublons(HashMap<[u8; 16], usize>);

impl Doublons {
    fn noter(&mut self, fichier: &Val) {
        if let Val::Text(f) = fichier {
            if !f.trim().is_empty() {
                let h: Empreinte = Sha256::digest(path_key(f)).into();
                *self.0.entry(h[..16].try_into().expect("16 octets")).or_default() += 1;
            }
        }
    }

    fn total(&self) -> usize {
        self.0.values().filter(|n| **n > 1).sum()
    }
}

/// Dossiers surveillés convertis, triés, sans doublon.
fn dossiers_convertis(dossiers: &[String], conv: &mut Convertisseur, rem: &mut Remarques) -> Vec<String> {
    let mut gardes = Vec::new();
    let mut convertis: Vec<String> = dossiers
        .iter()
        .map(|d| {
            conv.dossier(d).unwrap_or_else(|| {
                gardes.push(d.clone());
                d.clone()
            })
        })
        .collect();
    rem.citer("dossiers sans correspondance, gardés tels quels", gardes);
    convertis.sort();
    convertis.dedup();
    convertis
}

fn copier_lignes(
    d: &Demande,
    mut chantier: Chantier,
    source: &mut Lecture,
    suivi: &Suivi,
) -> Result<Rapport, ErreurCopie> {
    let import = d.source.comicrack();
    let nb_listes = if d.listes { source.listes } else { 0 };
    let dossiers = if d.dossiers { source.dossiers.clone() } else { Vec::new() };
    suivi.passer(Etape::Copie, source.livres + nb_listes + dossiers.len());

    let (livres, listes) = (Table::livres(), Table::listes());
    let rangs = rangs_lecture(&livres);
    let rang_fichier = livres.rang("file");
    let mut conv = Convertisseur::nouveau(&d.chemins);
    let (mut rem, mut ecrits, mut attendu) = (Remarques::default(), Ecrits::default(), Attendu::default());
    let (mut lectures, mut doublons) = (0, Doublons::default());

    // Une cible vide a pu servir : ses compteurs ne reculent pas.
    let avant = compteurs(&mut chantier.conn)?;
    let apres = match &mut source.conn {
        Some(conn) if !import => {
            let s = compteurs(conn)?;
            [avant[0].max(s[0]), avant[1].max(s[1]), avant[2].max(s[2])]
        }
        _ => [avant[0] + 1, avant[1], avant[2] + 1],
    };
    if d.listes && source.sans_xml() {
        rem.avertissements.push("ComicDb.xml non fourni : ni listes ni dossiers copiés".into());
    }

    source.lignes(&livres, &mut conv, &mut rem, |mut lignes, _| {
        for l in &mut lignes {
            lectures += usize::from(a_ete_lu(l, &rangs));
            if d.avancement == Avancement::Sans {
                rangs.iter().for_each(|&r| l[r] = Val::Null);
            }
            if import {
                l[lignes::COMPTEUR] = Val::Int(apres[0]);
            }
            doublons.noter(&l[rang_fichier]);
        }
        let n = lignes.len();
        chantier.ecrire(&livres, lignes, &mut attendu.livres, &mut ecrits)?;
        suivi.avancer(n)
    })?;
    chantier.retirer_disparues(&livres, &attendu.livres)?;
    if d.listes {
        source.lignes_listes(&listes, &mut rem, |lignes| {
            let n = lignes.len();
            chantier.ecrire(&listes, lignes, &mut attendu.listes, &mut ecrits)?;
            suivi.avancer(n)
        })?;
    }
    chantier.retirer_disparues(&listes, &attendu.listes)?;
    attendu.dossiers = dossiers_convertis(&dossiers, &mut conv, &mut rem);
    chantier.ecrire_dossiers(&attendu.dossiers)?;
    suivi.avancer(dossiers.len())?;
    let mut retires = match &mut source.conn {
        Some(conn) if !import => retraits::lire(conn)?,
        _ => Vec::new(),
    };
    for r in &mut retires {
        r.texte = conv.fichier(&r.texte).unwrap_or_else(|| r.texte.clone());
    }
    chantier.ecrire_retraits(&retires)?;
    chantier.fixer_compteurs(apres)?;
    // La lecture est finie : la source n'est plus retenue pendant la vérification.
    source.conn = None;
    point()?;

    if rem.illisibles > 0 {
        let n = rem.illisibles;
        rem.avertissements
            .push(format!("{n} valeurs illisibles dans la source (texte dans un nombre…), laissées vides"));
    }
    rem.citer("lignes refusées par la base cible", ecrits.refus);
    let mut rapport = Rapport {
        nature: if import { Nature::Import } else { Nature::Copie },
        reussie: false,
        a_basculer: true,
        source: d.source.describe(),
        cible: d.cible.describe(),
        livres: Compte { source: attendu.livres.len(), ..Default::default() },
        listes: Compte { source: attendu.listes.len(), ..Default::default() },
        dossiers: Compte { source: attendu.dossiers.len(), ..Default::default() },
        ajoutes: ecrits.ajoutes,
        conserves: 0,
        mis_a_jour: ecrits.mis_a_jour,
        ecartes: rem.ecartes,
        sans_correspondance: rem.sans_correspondance,
        lectures,
        doublons: doublons.total(),
        avertissements: Vec::new(),
    };
    suivi.passer(Etape::Verification, attendu.livres.len() + attendu.listes.len());
    let etat = verifier(d, attendu, &mut rapport, &mut rem, suivi)?;
    point()?;
    rapport.reussie =
        [rapport.livres, rapport.listes, rapport.dossiers].iter().all(|c| c.differents == 0 && c.source == c.cible);
    rapport.avertissements = rem.avertissements;
    if rapport.reussie {
        valider_repere(&mut chantier, etat)?;
    }
    Ok(rapport)
}

fn valider_repere(chantier: &mut Chantier, etat: String) -> Result<(), ErreurCopie> {
    let valide = Repere { verifiee: true, cible: etat, ..chantier.repere.clone() };
    // Verrou perdu (connexion coupée) : le jeton protège encore, mais autant le dire.
    if chantier.verrou.as_mut().is_some_and(|v| !v.tenu()) {
        return Err(ErreurCopie::Base("Verrou de la base perdu pendant la migration : reprends-la.".into()));
    }
    chantier.repere.ecriture(&mut chantier.conn, |conn| valide.ecrire(conn))?;
    Ok(point()?)
}

/// Connexion neuve, en lecture seule, sur la base en cours d'écriture.
fn relire(cible: &Cible) -> Result<Conn, ErreurCopie> {
    let mut conn = match cible {
        Cible::Fichier(p) => {
            let mut conn = sqlite_lecture(&provisoire(p))?;
            let sain = source::requete_texte(&mut conn, "PRAGMA quick_check(1)", &[])?;
            if sain.as_deref() != Some("ok") {
                return Err(ErreurCopie::Base("Le fichier copié est endommagé : vérifie le disque.".into()));
            }
            conn
        }
        Cible::MySql(c) => mysql_lecture(c)?,
    };
    source::figer(&mut conn)?;
    Ok(conn)
}

/// Compare toute la cible à ce qui était attendu ; rend l'état de la cible vérifiée.
fn verifier(
    d: &Demande,
    attendu: Attendu,
    rapport: &mut Rapport,
    rem: &mut Remarques,
    suivi: &Suivi,
) -> Result<String, ErreurCopie> {
    let mut conn = relire(&d.cible)?;
    for (table, mut attendues, compte, quoi) in [
        (Table::livres(), attendu.livres, &mut rapport.livres, "livres différents dans la cible"),
        (Table::listes(), attendu.listes, &mut rapport.listes, "listes différentes dans la cible"),
    ] {
        let mut ecarts = Vec::new();
        if let Some((lecteur, _)) = table.lecteur(&mut conn)? {
            lecteur.pages(&mut conn, |mut lignes| {
                compte.cible += lignes.len();
                for l in &mut lignes {
                    table.canoniser(l);
                    let id = identifiant(l);
                    match attendues.remove(&id) {
                        Some(e) if e == table.empreinte(l) => {}
                        Some(_) => ecarts.push(format!("{id} (contenu)")),
                        None => ecarts.push(format!("{id} (en trop)")),
                    }
                }
                point()?;
                suivi.avancer(lignes.len())
            })?;
        }
        ecarts.extend(attendues.into_keys().map(|id| format!("{id} (absent)")));
        compte.differents = ecarts.len();
        rem.citer(quoi, ecarts);
    }
    let contenu = Contenu::lire(&mut conn)?;
    let communs = contenu.dossiers.iter().filter(|c| attendu.dossiers.contains(c)).count();
    rapport.dossiers.cible = contenu.dossiers.len();
    rapport.dossiers.differents = attendu.dossiers.len().max(contenu.dossiers.len()) - communs;
    Ok(contenu.etat)
}

// ---------------------------------------------------------------------------------------
// Bascule et effacement
// ---------------------------------------------------------------------------------------

/// La copie est-elle vérifiée, et rien n'a-t-il changé depuis ?
fn verifier_bascule(d: &Demande, conn: &mut Conn, r: &Repere) -> Result<(), ErreurCopie> {
    d.reconnaitre(r)?;
    if !r.verifiee {
        return Err(ErreurCopie::Conflit("La copie n'est pas vérifiée : reprends la migration.".into()));
    }
    if Contenu::lire(conn)?.etat != r.cible {
        return Err(ErreurCopie::Conflit("La cible a changé depuis la vérification : reprends la migration.".into()));
    }
    if Lecture::ouvrir(&d.source)?.etat != r.source {
        return Err(ErreurCopie::Conflit("La source a changé depuis la copie : reprends la migration.".into()));
    }
    Ok(())
}

fn basculer_brut(d: &Demande) -> Result<Option<PathBuf>, ErreurCopie> {
    d.valider()?;
    match &d.cible {
        Cible::MySql(cfg) => {
            let _verrou = VerrouLong::prendre(cfg)?.ok_or_else(|| {
                ErreurCopie::Conflit("Une analyse ou une migration est déjà en cours sur cette base.".into())
            })?;
            let (mut conn, _) = mysql_ecriture(cfg)?;
            match Repere::lire(&mut conn)? {
                Some(r) => {
                    verifier_bascule(d, &mut conn, &r)?;
                    point()?;
                    r.retirer(&mut conn)?;
                    point()?;
                }
                None if cible::terminee(&mut conn, &d.id)? => {}
                None => return Err(aucune(&d.id)),
            }
            Ok(None)
        }
        Cible::Fichier(p) => {
            let prov = provisoire(p);
            if !prov.exists() {
                // Coupure juste après le remplacement.
                if p.exists() && cible::terminee(&mut sqlite_lecture(p)?, &d.id)? {
                    return Ok(None);
                }
                return Err(aucune(&d.id));
            }
            let mut conn = Conn::open_sqlite(&prov)?;
            match Repere::lire(&mut conn)? {
                Some(r) => {
                    verifier_bascule(d, &mut conn, &r)?;
                    let actuelle = contenu_fichier(p)?;
                    if r.origine.as_ref().is_some_and(|o| *o != actuelle.etat) {
                        return Err(ErreurCopie::Conflit(
                            "La base personnelle a changé depuis la copie : reprends la migration.".into(),
                        ));
                    }
                    if r.origine.is_none() && !actuelle.vide() && d.si_non_vide != SiNonVide::Remplacer {
                        return Err(d.non_vide(&actuelle));
                    }
                    point()?;
                    r.retirer(&mut conn)?;
                    point()?;
                }
                None if cible::terminee(&mut conn, &d.id)? => {}
                None => return Err(aucune(&d.id)),
            }
            drop(conn);
            let ancienne = cible::remplacer(p)?;
            point()?;
            Ok(ancienne)
        }
    }
}

fn effacer_brut(cible: &Cible, id: &str) -> Result<(), ErreurCopie> {
    let autre = || ErreurCopie::Conflit("Cette base n'est pas occupée par cette migration : rien n'est effacé.".into());
    match cible {
        Cible::Fichier(p) => {
            let prov = provisoire(p);
            cible::effacer_fichiers(&annexe(&prov, ".partiel"))?;
            if !prov.exists() {
                return Ok(());
            }
            let mut conn = sqlite_lecture(&prov)?;
            let a_nous = match Repere::lire(&mut conn)? {
                Some(r) => r.id == id,
                None => cible::terminee(&mut conn, id)? || Contenu::lire(&mut conn)?.vide(),
            };
            drop(conn);
            if !a_nous {
                return Err(autre());
            }
            Ok(cible::effacer_fichiers(&prov)?)
        }
        Cible::MySql(cfg) => {
            let _verrou = VerrouLong::prendre(cfg)?.ok_or_else(|| {
                ErreurCopie::Conflit("Une analyse ou une migration est déjà en cours sur cette base.".into())
            })?;
            let (mut conn, _) = mysql_ecriture(cfg)?;
            let Some(ancien) = Repere::lire(&mut conn)? else {
                // Déjà effacée : la base est restée vide.
                return if Contenu::lire(&mut conn)?.vide() { Ok(()) } else { Err(autre()) };
            };
            if ancien.id != id {
                return Err(autre());
            }
            let r = Repere { jeton: uuid::Uuid::new_v4().to_string(), verifiee: false, ..ancien.clone() };
            reprendre(&mut conn, &ancien, &r)?;
            for table in [BOOKS, LISTS, FOLDERS] {
                loop {
                    point()?;
                    let sql = format!("DELETE FROM {table} LIMIT 1000");
                    if r.ecriture(&mut conn, |conn| conn.exec(&sql, &[]))? == 0 {
                        break;
                    }
                }
            }
            if retraits::existe(&mut conn)? {
                r.ecriture(&mut conn, |conn| conn.exec(&format!("DELETE FROM {RETRAITS}"), &[]))?;
            }
            // En dernier : une coupure avant laisse la base refusée, à effacer de nouveau.
            r.ecriture(&mut conn, |conn| conn.exec(&format!("DELETE FROM {META} WHERE `key` = 'migration'"), &[]))?;
            Ok(())
        }
    }
}
