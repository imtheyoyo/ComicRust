//! Correspondance entre les chemins d'une base ComicRack (`\\SERVEUR\partage\...`, `X:\...`) et les
//! dossiers du serveur (version Docker). Contrat : `docs/docker/API.md`, section 11.4.
//!
//! **Forme de la base** : le texte enregistré par ComicRack. **Forme du conteneur** : le chemin réel,
//! avec les noms exacts du disque. La base n'est jamais modifiée par une conversion.
//!
//! Garanties :
//! - un chemin converti par une ligne reste dans le dossier de cette ligne : `..`, `.`, segment vide,
//!   octet nul et séparateur dans un nom sont refusés, un lien qui en sort aussi ;
//! - l'état est celui de la dernière lecture du dossier. Avant d'ouvrir un fichier, appeler
//!   [`Correspondances::chemin_sur`], qui refait le contrôle sur le disque ;
//! - chaque dossier est lu une seule fois pour toutes les copies d'une même table (tous les comptes),
//!   et relu au plus une fois par passe ([`Conversion`]) quand un livre y manque.
//!
//! L'application Windows n'utilise pas ce module (voir [`crate::db::Cadre`]).

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use crate::confinement;

mod examen;
#[cfg(all(test, unix))]
mod tests;

pub use examen::{
    apercu, genre_chemins, prefixes, proposer, Apercu, ApercuRegle, Exemple, GenreChemins, LimitesProposition, Prefixe,
    Proposition, Propositions, Reste,
};

/// Nombre maximal de lignes d'une table.
pub const LIGNES_MAX: usize = 100;
/// Longueur maximale d'un chemin (limite de Windows) et nombre maximal de dossiers traversés.
const LONGUEUR_MAX: usize = 32_767;
const SEGMENTS_MAX: usize = 255;

/// Une ligne de la table : préfixe dans la base, dossier du conteneur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Correspondance {
    pub base: String,
    pub dossier: PathBuf,
}

/// Table refusée. Le message, en français, est destiné à l'administrateur.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErreurCorrespondance {
    /// Saisie incorrecte (`400`).
    #[error("{0}")]
    Invalide(String),
    /// Dossier hors des racines de bibliothèque (`403`).
    #[error("{0}")]
    Interdite(String),
}

/// État du fichier d'un livre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EtatChemin {
    Present,
    /// Dossier de la ligne lisible, fichier introuvable ou ambigu.
    Absent,
    /// Dossier illisible, ou dossier de la ligne vide (disque non monté) : rien ne peut être affirmé.
    Inconnu,
    /// Aucune ligne, segment refusé, ou lien qui sort du dossier de la ligne.
    SansCorrespondance,
}

/// Résultat de la conversion d'un chemin de la base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheminConverti {
    /// Forme du conteneur, aux noms réels du disque pour la partie qui existe. `None` : sans
    /// correspondance.
    pub fichier: Option<String>,
    pub etat: EtatChemin,
    /// Absent parce que plusieurs noms du disque conviennent.
    pub ambigu: bool,
    /// Rang de la ligne utilisée (`None` : aucune, ou chemin `/...` pris tel quel).
    pub ligne: Option<usize>,
}

/// Chemin d'un livre d'une base ComicRack lue avec une table de correspondance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheminLivre {
    /// Forme de la base, au caractère près. À ne montrer qu'à un administrateur.
    pub base: String,
    pub etat: EtatChemin,
}

// ---------------------------------------------------------------------------------------
// Analyse d'un chemin de la base
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Genre {
    /// Deux premiers segments : serveur et partage.
    Unc,
    /// Premier segment : `X:`.
    Lettre,
    /// Chemin `/...`, comparé exactement.
    Unix,
}

impl Genre {
    /// Segments qui forment la racine du chemin.
    fn racine(self) -> usize {
        match self {
            Genre::Unc => 2,
            Genre::Lettre => 1,
            Genre::Unix => 0,
        }
    }

    fn composer<S: AsRef<str>>(self, segments: &[S]) -> String {
        let (debut, sep) = match self {
            Genre::Unc => ("\\\\", "\\"),
            Genre::Lettre => ("", "\\"),
            Genre::Unix => ("/", "/"),
        };
        let mut t = debut.to_string();
        for (i, s) in segments.iter().enumerate() {
            if i > 0 {
                t.push_str(sep);
            }
            t.push_str(s.as_ref());
        }
        if self == Genre::Lettre && segments.len() == 1 {
            t.push('\\');
        }
        t
    }

    /// Segment tel qu'il se compare dans un préfixe de ce genre.
    fn cle(self, segment: &str) -> String {
        if self == Genre::Unix {
            segment.to_string()
        } else {
            cle(segment)
        }
    }
}

/// Chemin de la base découpé. Les segments ne sont pas encore contrôlés ([`segment_admis`]).
struct Forme<'a> {
    genre: Genre,
    segments: Vec<&'a str>,
}

impl<'a> Forme<'a> {
    /// `None` : ni `\\serveur\partage`, ni `X:\`, ni `/`, ou chemin démesuré.
    fn lire(chemin: &'a str) -> Option<Self> {
        if chemin.len() > LONGUEUR_MAX {
            return None;
        }
        let sep = |c: char| c == '\\' || c == '/';
        // Formes longues de Windows ramenées à la forme courte.
        let long = chemin.strip_prefix("\\\\?\\");
        let unc = match long {
            Some(r) if r.get(..3).is_some_and(|t| t.eq_ignore_ascii_case("UNC")) => r[3..].strip_prefix(sep),
            Some(_) => None,
            None => chemin.strip_prefix(sep).and_then(|r| r.strip_prefix(sep)),
        };
        let forme = if let Some(r) = unc {
            let segments: Vec<&str> = r.split(sep).collect();
            if segments.len() < 2 || segments[0] == "?" || !segments[..2].iter().all(|s| segment_admis(s)) {
                return None;
            }
            Forme { genre: Genre::Unc, segments }
        } else {
            let r = long.unwrap_or(chemin);
            let b = r.as_bytes();
            if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && sep(b[2] as char) {
                let mut segments = vec![&r[..2]];
                if r.len() > 3 {
                    segments.extend(r[3..].split(sep));
                }
                Forme { genre: Genre::Lettre, segments }
            } else if long.is_none() && chemin.starts_with('/') {
                let r = &chemin[1..];
                Forme { genre: Genre::Unix, segments: if r.is_empty() { Vec::new() } else { r.split('/').collect() } }
            } else {
                return None;
            }
        };
        (forme.segments.len() <= SEGMENTS_MAX).then_some(forme)
    }
}

/// Un segment vide, `.`, `..`, ou contenant un séparateur ou un octet nul n'est jamais suivi.
fn segment_admis(s: &str) -> bool {
    !matches!(s, "" | "." | "..") && !s.contains(['/', '\0']) && !(cfg!(windows) && s.contains(['\\', ':']))
}

fn nfc(s: &str) -> String {
    if s.is_ascii() {
        s.to_string()
    } else {
        s.nfc().collect()
    }
}

/// Clé de comparaison d'un nom Windows : accents composés, sans casse. Caractère par caractère, comme
/// Windows : `ß` ne devient pas `SS`.
fn cle(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_uppercase();
    }
    s.nfc()
        .map(|c| {
            let mut m = c.to_uppercase();
            match (m.next(), m.next()) {
                (Some(u), None) => u,
                _ => c,
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------------------
// Contenu des dossiers
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Nature {
    Dossier,
    Fichier,
    Lien,
    /// Tube, prise, périphérique : jamais ouvert.
    Autre,
}

#[derive(Debug)]
enum Contenu {
    /// Noms rangés par [`cle`].
    Lu(HashMap<String, Vec<(String, Nature)>>),
    Absent,
    Illisible,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Echec {
    Absent,
    Ambigu,
    Inconnu,
    /// Lien qui sort du dossier de la ligne.
    Sorti,
}

impl Contenu {
    fn chercher(&self, segment: &str) -> Result<(&str, Nature), Echec> {
        let noms = match self {
            Contenu::Lu(noms) => noms,
            Contenu::Absent => return Err(Echec::Absent),
            Contenu::Illisible => return Err(Echec::Inconnu),
        };
        let groupe = noms.get(&cle(segment)).ok_or(Echec::Absent)?;
        if let Some((n, t)) = groupe.iter().find(|(n, _)| n == segment) {
            return Ok((n, *t));
        }
        let compose = nfc(segment);
        let mut memes = groupe.iter().filter(|(n, _)| nfc(n) == compose);
        match (memes.next(), memes.next()) {
            (Some((n, t)), None) => return Ok((n, *t)),
            (Some(_), Some(_)) => return Err(Echec::Ambigu),
            _ => {}
        }
        match groupe.as_slice() {
            [(n, t)] => Ok((n, *t)),
            _ => Err(Echec::Ambigu),
        }
    }

    /// Dossier de ligne sans contenu : disque sans doute non monté.
    fn vide(&self) -> bool {
        !matches!(self, Contenu::Lu(noms) if !noms.is_empty())
    }
}

/// Dernière lecture d'un dossier, et la passe en cours à ce moment.
type Case = Arc<Mutex<Option<(u64, Arc<Contenu>)>>>;

/// Dossiers déjà lus.
#[derive(Debug, Default)]
struct Dossiers {
    cases: Mutex<HashMap<PathBuf, Case>>,
    /// Numéro de la dernière passe commencée.
    passe: AtomicU64,
    /// Accès au disque faits : un par lien résolu, deux par dossier lu (contrôle, puis lecture).
    acces: AtomicU64,
}

fn verrou<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Dossiers {
    /// Contenu de `dossier` (canonique), lu au plus tôt pendant la passe `depuis` (0 : n'importe quand).
    /// Un même dossier demandé par plusieurs comptes à la fois n'est lu qu'une fois.
    fn contenu(&self, dossier: &Path, depuis: u64) -> Arc<Contenu> {
        let case = verrou(&self.cases).entry(dossier.to_path_buf()).or_default().clone();
        let mut case = verrou(&case);
        if let Some((_, c)) = case.as_ref().filter(|(lu, _)| *lu >= depuis) {
            return c.clone();
        }
        let lu = self.passe.load(Ordering::SeqCst);
        let c = Arc::new(self.lire(dossier));
        *case = Some((lu, c.clone()));
        c
    }

    fn lire(&self, dossier: &Path) -> Contenu {
        // Remplacé par un lien depuis sa découverte : il n'est pas suivi.
        match self.reel(dossier) {
            Ok(c) if c == dossier => {}
            Err(Echec::Absent) => return Contenu::Absent,
            _ => return Contenu::Illisible,
        }
        self.acces.fetch_add(1, Ordering::Relaxed);
        let entrees = match std::fs::read_dir(dossier) {
            Ok(e) => e,
            Err(e) => return if disparu(&e) { Contenu::Absent } else { Contenu::Illisible },
        };
        let mut noms: HashMap<String, Vec<(String, Nature)>> = HashMap::new();
        for e in entrees {
            let Ok(e) = e else { return Contenu::Illisible };
            // Nom qui n'est pas de l'UTF-8 : aucun chemin de la base ne peut le désigner.
            let Ok(nom) = e.file_name().into_string() else { continue };
            let nature = match e.file_type() {
                Ok(t) if t.is_symlink() => Nature::Lien,
                Ok(t) if t.is_dir() => Nature::Dossier,
                Ok(t) if t.is_file() => Nature::Fichier,
                Ok(_) => Nature::Autre,
                Err(e) if disparu(&e) => continue,
                Err(_) => return Contenu::Illisible,
            };
            noms.entry(cle(&nom)).or_default().push((nom, nature));
        }
        Contenu::Lu(noms)
    }

    /// Chemin, liens résolus.
    fn reel(&self, chemin: &Path) -> Result<PathBuf, Echec> {
        self.acces.fetch_add(1, Ordering::Relaxed);
        chemin.canonicalize().map_err(|e| if disparu(&e) { Echec::Absent } else { Echec::Inconnu })
    }
}

fn disparu(e: &std::io::Error) -> bool {
    #[cfg(unix)]
    if e.raw_os_error() == Some(libc::ELOOP) {
        return true; // lien qui tourne en rond : il ne mène à aucun fichier
    }
    matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

// ---------------------------------------------------------------------------------------
// Table
// ---------------------------------------------------------------------------------------

#[derive(Debug)]
struct Regle {
    genre: Genre,
    segments: Vec<String>,
    cles: Vec<String>,
    dossier: PathBuf,
}

#[derive(Debug)]
struct Interne {
    lignes: Vec<Correspondance>,
    /// Même ordre que `lignes`.
    regles: Vec<Regle>,
    /// Rangs des règles, préfixe le plus long d'abord.
    par_prefixe: Vec<usize>,
    /// Rangs des règles, dossier le plus précis d'abord, puis ordre de la table.
    par_dossier: Vec<usize>,
    dossiers: Arc<Dossiers>,
}

/// Table de correspondance. Les copies partagent les dossiers déjà lus : le serveur en crée une seule et
/// en donne une copie à chaque compte.
#[derive(Clone)]
pub struct Correspondances(Arc<Interne>);

impl PartialEq for Correspondances {
    fn eq(&self, autre: &Self) -> bool {
        self.0.lignes == autre.0.lignes
    }
}

impl Eq for Correspondances {}

impl std::fmt::Debug for Correspondances {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Correspondances").field(&self.0.lignes).finish()
    }
}

impl Correspondances {
    /// Table saisie par un administrateur. Chaque dossier doit exister dans une des `racines` de
    /// bibliothèque ; un dossier de `deja` (table enregistrée) peut être momentanément absent.
    pub fn valider(
        lignes: &[Correspondance],
        racines: &[PathBuf],
        deja: &[Correspondance],
    ) -> Result<Self, ErreurCorrespondance> {
        let racines: Vec<PathBuf> = racines.iter().filter_map(|r| confinement::resoudre(r)).collect();
        let mut propres = Vec::with_capacity(lignes.len().min(LIGNES_MAX));
        for (i, l) in lignes.iter().enumerate().take(LIGNES_MAX + 1) {
            let refus = |m: &str| format!("Correspondance n° {} : {m}", i + 1);
            if !chemin_net(&l.dossier) {
                return Err(ErreurCorrespondance::Invalide(refus(
                    "le dossier doit être un chemin complet, sans « .. ».",
                )));
            }
            let dossier = confinement::resoudre(&l.dossier)
                .filter(|d| racines.iter().any(|r| d.starts_with(r)))
                .ok_or_else(|| ErreurCorrespondance::Interdite(refus("dossier hors des bibliothèques du serveur.")))?;
            if !dossier.is_dir() && !deja.iter().any(|d| d.dossier == dossier) {
                return Err(ErreurCorrespondance::Invalide(refus("dossier introuvable.")));
            }
            propres.push(Correspondance { base: l.base.clone(), dossier });
        }
        Self::enregistrees(&propres)
    }

    /// Table relue des réglages du serveur : seule la forme est contrôlée. Un dossier absent, remplacé par
    /// un lien ou sorti des racines donne des livres à l'état inconnu, jamais un accès.
    pub fn enregistrees(lignes: &[Correspondance]) -> Result<Self, ErreurCorrespondance> {
        Self::construire(lignes, Arc::default())
    }

    fn construire(lignes: &[Correspondance], dossiers: Arc<Dossiers>) -> Result<Self, ErreurCorrespondance> {
        let invalide = |m: String| Err(ErreurCorrespondance::Invalide(m));
        if lignes.len() > LIGNES_MAX {
            return invalide(format!("{LIGNES_MAX} correspondances au plus."));
        }
        let (mut propres, mut regles) = (Vec::new(), Vec::<Regle>::new());
        for (i, l) in lignes.iter().enumerate() {
            let n = i + 1;
            let Some((genre, segments)) = lire_prefixe(&l.base) else {
                return invalide(format!(
                    "Correspondance n° {n} : le chemin de la base doit commencer par \\\\serveur\\partage, X:\\ ou /."
                ));
            };
            if !chemin_net(&l.dossier) || l.dossier.to_str().is_none() {
                return invalide(format!("Correspondance n° {n} : dossier du serveur incorrect."));
            }
            let cles: Vec<String> = segments.iter().map(|s| genre.cle(s)).collect();
            if let Some(m) = regles.iter().position(|r| r.genre == genre && r.cles == cles) {
                return invalide(format!("Correspondances n° {} et {n} : même chemin de la base.", m + 1));
            }
            propres.push(Correspondance { base: genre.composer(&segments), dossier: l.dossier.clone() });
            regles.push(Regle { genre, segments, cles, dossier: l.dossier.clone() });
        }
        let mut par_prefixe: Vec<usize> = (0..regles.len()).collect();
        par_prefixe.sort_by_key(|&i| std::cmp::Reverse(regles[i].cles.len()));
        let mut par_dossier: Vec<usize> = (0..regles.len()).collect();
        par_dossier.sort_by_key(|&i| std::cmp::Reverse(regles[i].dossier.components().count()));
        Ok(Self(Arc::new(Interne { lignes: propres, regles, par_prefixe, par_dossier, dossiers })))
    }

    /// Lignes, préfixes ramenés à leur forme courte.
    pub fn lignes(&self) -> &[Correspondance] {
        &self.0.lignes
    }

    /// Pour chaque ligne, son dossier est-il là, sans être devenu un lien ? Accède au disque.
    pub fn presentes(&self) -> Vec<bool> {
        self.0.regles.iter().map(|r| confinement::Perimetre::est_dossier_en_place(&r.dossier)).collect()
    }

    /// Nouvelle passe : les dossiers déjà lus servent encore, sauf si un livre y manque.
    pub fn conversion(&self) -> Conversion {
        self.passe(false)
    }

    /// Nouvelle passe qui relit chaque dossier une fois (vérification des fichiers manquants).
    pub fn conversion_fraiche(&self) -> Conversion {
        self.passe(true)
    }

    fn passe(&self, relire: bool) -> Conversion {
        let passe = self.0.dossiers.passe.fetch_add(1, Ordering::SeqCst) + 1;
        Conversion { table: self.clone(), passe, relire, parents: HashMap::new() }
    }

    /// Contrôle à faire juste avant d'ouvrir un fichier converti : chemin réel, liens résolus, s'il existe,
    /// s'il est resté dans le dossier d'une ligne et si c'est un fichier ou un dossier ordinaire. Ne
    /// remplace pas le périmètre du compte.
    pub fn chemin_sur(&self, chemin: &Path) -> Option<PathBuf> {
        if !chemin_net(chemin) {
            return None;
        }
        let reel = chemin.canonicalize().ok()?;
        let mut lignes = self.0.regles.iter().filter(|r| chemin.starts_with(&r.dossier)).peekable();
        let dedans = if lignes.peek().is_some() {
            lignes.any(|r| reel.starts_with(&r.dossier) && confinement::Perimetre::est_dossier_en_place(&r.dossier))
        } else {
            true // chemin `/...` pris tel quel : seules les racines du serveur le limitent
        };
        let m = std::fs::metadata(&reel).ok()?;
        (dedans && confinement::permis(&reel) && (m.is_file() || m.is_dir())).then_some(reel)
    }

    /// Ligne qui convertit ce chemin (préfixe le plus long) et suite du chemin, sans accès au disque.
    /// `None` : aucune ligne ou segment refusé. Ligne `None` : chemin `/...` pris tel quel.
    fn decouper<'a>(&self, base: &'a str) -> Option<(Option<usize>, Vec<&'a str>)> {
        let f = Forme::lire(base)?;
        let t = &self.0;
        let utiles = t.par_prefixe.first().map_or(0, |&i| t.regles[i].cles.len());
        let cles: Vec<String> = f.segments.iter().take(utiles).map(|s| f.genre.cle(s)).collect();
        let ligne = t
            .par_prefixe
            .iter()
            .copied()
            .find(|&i| t.regles[i].genre == f.genre && cles.starts_with(&t.regles[i].cles));
        let debut = match ligne {
            Some(i) => t.regles[i].cles.len(),
            None if f.genre == Genre::Unix => 0,
            None => return None,
        };
        let suite = f.segments[debut..].to_vec();
        (!suite.is_empty() && suite.iter().all(|s| segment_admis(s))).then_some((ligne, suite))
    }

    /// Forme de la base d'un chemin du conteneur (nouveau fichier d'un livre). `Err` : motif du refus.
    ///
    /// Ligne au dossier le plus précis et, à égalité, la première de la table. Une ligne dont le résultat
    /// serait relu par une autre ligne, donc vers un autre dossier, est écartée.
    pub fn vers_base(&self, conteneur: &Path) -> Result<String, String> {
        let texte = conteneur.to_str().ok_or("nom de fichier illisible")?;
        let net = Forme::lire(texte).is_some_and(|f| {
            f.genre == Genre::Unix && !f.segments.is_empty() && f.segments.iter().all(|s| segment_admis(s))
        });
        if !net {
            return Err("chemin du serveur incorrect".into());
        }
        let t = &self.0;
        if t.regles.is_empty() {
            return Ok(texte.to_string()); // base entièrement en forme du conteneur
        }
        let mut motif = None;
        for &i in &t.par_dossier {
            let r = &t.regles[i];
            let Ok(suite) = conteneur.strip_prefix(&r.dossier) else { continue };
            let suite: Vec<&str> = suite.iter().filter_map(|s| s.to_str()).collect();
            if suite.is_empty() {
                continue;
            }
            if r.genre != Genre::Unix {
                if let Some(nom) = suite.iter().find(|s| !nom_windows(s)) {
                    motif.get_or_insert(format!("nom interdit sous Windows : « {nom} »"));
                    continue;
                }
            }
            let mut segments: Vec<&str> = r.segments.iter().map(String::as_str).collect();
            segments.extend(&suite);
            let base = r.genre.composer(&segments);
            let relu = self.decouper(&base).and_then(|(l, s)| l.map(|l| (&t.regles[l].dossier, s)));
            if relu.is_some_and(|(d, s)| d.join(s.iter().collect::<PathBuf>()) == conteneur) {
                return Ok(base);
            }
            motif.get_or_insert("une autre correspondance prendrait ce chemin de la base".into());
        }
        Err(motif.unwrap_or_else(|| "aucune correspondance ne couvre ce dossier".into()))
    }
}

/// Chemin absolu, sans `..`.
fn chemin_net(c: &Path) -> bool {
    c.is_absolute() && !c.components().any(|c| c == Component::ParentDir)
}

/// Nom de fichier ou de dossier permis sous Windows.
fn nom_windows(nom: &str) -> bool {
    !nom.chars().any(|c| c.is_control() || "<>:\"|?*\\/".contains(c)) && !nom.ends_with(['.', ' '])
}

/// Préfixe d'une ligne, séparateur final retiré.
fn lire_prefixe(base: &str) -> Option<(Genre, Vec<String>)> {
    let base = base.trim();
    // `X:` seul vaut `X:\`.
    let lettre = format!("{base}\\");
    let f = Forme::lire(if base.len() == 2 && base.ends_with(':') { &lettre } else { base })?;
    let mut segments = f.segments;
    if segments.len() > f.genre.racine() && segments.last() == Some(&"") {
        segments.pop();
    }
    let admis = segments.iter().skip(if f.genre == Genre::Lettre { 1 } else { 0 }).all(|s| segment_admis(s));
    admis.then(|| (f.genre, segments.into_iter().map(str::to_string).collect()))
}

// ---------------------------------------------------------------------------------------
// Conversion
// ---------------------------------------------------------------------------------------

/// Dossier atteint : chemin aux noms réels, et chemin sans lien ou raison de l'échec.
#[derive(Debug, Clone)]
struct Atteint {
    ecrit: PathBuf,
    reel: Result<PathBuf, Echec>,
}

/// Une passe de conversion (chargement, sondage, vérification). Un dossier où il manque un livre n'y est
/// relu qu'une fois.
pub struct Conversion {
    table: Correspondances,
    passe: u64,
    relire: bool,
    /// Dossiers de livres déjà atteints.
    parents: HashMap<Trajet, Atteint>,
}

/// Ligne, suite du chemin, et dossiers tous lus pendant la passe ou non.
type Trajet = (Option<usize>, String, bool);

impl Conversion {
    /// Convertit un chemin de la base et cherche son fichier.
    pub fn convertir(&mut self, base: &str) -> CheminConverti {
        let c = self.essayer(base, self.relire);
        if self.relire || c.etat == EtatChemin::Present || (c.ligne.is_none() && c.fichier.is_none()) {
            return c;
        }
        // Livre introuvable : dossiers de son chemin relus, sauf ceux qui l'ont déjà été dans cette passe.
        self.essayer(base, true)
    }

    fn essayer(&mut self, base: &str, frais: bool) -> CheminConverti {
        let sans = CheminConverti { fichier: None, etat: EtatChemin::SansCorrespondance, ambigu: false, ligne: None };
        let table = self.table.clone();
        let Some((ligne, suite)) = table.decouper(base) else { return sans };
        let limite = ligne.map(|i| table.0.regles[i].dossier.as_path());
        let Some((nom, dossiers)) = suite.split_last() else { return sans };
        let parent = self.atteindre(ligne, limite, dossiers, frais);
        let (ecrit, trouve) = match &parent.reel {
            Err(e) => (parent.ecrit.join(nom), Err(*e)),
            Ok(reel) => match self.chercher(reel, nom, ligne.is_none(), frais) {
                Err(e) => (parent.ecrit.join(nom), Err(e)),
                Ok((vrai, nature)) => {
                    let ecrit = parent.ecrit.join(&vrai);
                    let ok = match nature {
                        Nature::Fichier | Nature::Dossier => Ok(()),
                        Nature::Autre => Err(Echec::Absent),
                        Nature::Lien => {
                            self.suivre(&reel.join(&vrai), limite).and_then(|c| match std::fs::metadata(c) {
                                Ok(m) if m.is_file() || m.is_dir() => Ok(()),
                                _ => Err(Echec::Absent),
                            })
                        }
                    };
                    (ecrit, ok)
                }
            },
        };
        let etat = match trouve {
            Ok(()) => EtatChemin::Present,
            Err(Echec::Absent | Echec::Ambigu) => EtatChemin::Absent,
            Err(Echec::Inconnu) => EtatChemin::Inconnu,
            Err(Echec::Sorti) => return CheminConverti { ligne, ..sans },
        };
        // Toujours de l'UTF-8 : dossier contrôlé à la création de la table, noms lus ou venus de la base.
        let Some(fichier) = ecrit.to_str() else { return sans };
        CheminConverti { fichier: Some(fichier.to_string()), etat, ambigu: trouve == Err(Echec::Ambigu), ligne }
    }

    /// Convertit la fiche en place : `file` prend la forme du conteneur (la forme de la base reste s'il n'y
    /// a pas de correspondance) et `missing` l'état constaté, à la place de la marque de ComicRack.
    /// `None` : fiche sans fichier.
    pub fn convertir_livre(&mut self, livre: &mut crate::library::LibraryBook) -> Option<CheminLivre> {
        livre.missing = None;
        let base = livre.file.clone().filter(|f| !f.trim().is_empty())?;
        let c = self.convertir(&base);
        if c.etat == EtatChemin::Absent {
            livre.missing = Some(true);
        }
        if c.fichier.is_some() {
            livre.file = c.fichier;
        }
        Some(CheminLivre { base, etat: c.etat })
    }

    /// Texte à écrire dans la base pour le fichier `nouveau`. `None` : c'est déjà le fichier désigné par
    /// `actuel`, dont le texte est gardé. `Err` : motif du refus.
    pub fn texte_a_ecrire(&mut self, actuel: Option<&str>, nouveau: &str) -> Result<Option<String>, String> {
        if let Some(a) = actuel {
            if a == nouveau || self.convertir(a).fichier.as_deref() == Some(nouveau) {
                return Ok(None);
            }
        }
        self.table.vers_base(Path::new(nouveau)).map(Some)
    }

    fn contenu(&self, dossier: &Path, frais: bool) -> Arc<Contenu> {
        self.table.0.dossiers.contenu(dossier, if frais { self.passe } else { 0 })
    }

    /// Nom réel de `segment` dans `dossier`.
    fn chercher(&self, dossier: &Path, segment: &str, exact: bool, frais: bool) -> Result<(String, Nature), Echec> {
        let c = self.contenu(dossier, frais);
        let (nom, nature) = c.chercher(segment)?;
        if exact && nom != segment {
            return Err(Echec::Absent);
        }
        Ok((nom.to_string(), nature))
    }

    /// Suit un lien s'il reste dans le dossier de la ligne (sans ligne : dans les racines du serveur).
    fn suivre(&self, lien: &Path, limite: Option<&Path>) -> Result<PathBuf, Echec> {
        let reel = self.table.0.dossiers.reel(lien)?;
        if limite.is_some_and(|l| !reel.starts_with(l)) || !confinement::permis(&reel) {
            return Err(Echec::Sorti);
        }
        Ok(reel)
    }

    fn atteindre(&mut self, ligne: Option<usize>, limite: Option<&Path>, dossiers: &[&str], frais: bool) -> Atteint {
        let entier = (ligne, dossiers.join("/"), frais);
        if let Some(a) = self.parents.get(&entier) {
            return a.clone();
        }
        let Some(limite) = limite else {
            let a = self.tel_quel(&entier.1);
            self.parents.insert(entier, a.clone());
            return a;
        };
        let mut chemin = String::new();
        let mut a = match self.parents.get(&(ligne, String::new(), frais)) {
            Some(a) => a.clone(),
            None => {
                let a = self.dossier_de_ligne(limite, frais);
                self.parents.insert((ligne, String::new(), frais), a.clone());
                a
            }
        };
        for (i, segment) in dossiers.iter().enumerate() {
            if i > 0 {
                chemin.push('/');
            }
            chemin.push_str(segment);
            let cle = (ligne, chemin.clone(), frais);
            if let Some(connu) = self.parents.get(&cle) {
                a = connu.clone();
                continue;
            }
            a = self.descendre(&a, segment, limite, frais);
            self.parents.insert(cle, a.clone());
        }
        a
    }

    fn dossier_de_ligne(&self, dossier: &Path, frais: bool) -> Atteint {
        let ok = !self.contenu(dossier, frais).vide() && confinement::permis(dossier);
        Atteint { ecrit: dossier.to_path_buf(), reel: if ok { Ok(dossier.to_path_buf()) } else { Err(Echec::Inconnu) } }
    }

    fn descendre(&self, parent: &Atteint, segment: &str, limite: &Path, frais: bool) -> Atteint {
        let reel = match &parent.reel {
            Err(e) => return Atteint { ecrit: parent.ecrit.join(segment), reel: Err(*e) },
            Ok(r) => r,
        };
        match self.chercher(reel, segment, false, frais) {
            Err(e) => Atteint { ecrit: parent.ecrit.join(segment), reel: Err(e) },
            Ok((nom, nature)) => Atteint {
                ecrit: parent.ecrit.join(&nom),
                reel: match nature {
                    Nature::Dossier => Ok(reel.join(&nom)),
                    Nature::Lien => self.suivre(&reel.join(&nom), Some(limite)),
                    Nature::Fichier | Nature::Autre => Err(Echec::Absent),
                },
            },
        }
    }

    /// Dossier d'un chemin `/...` sans ligne : pris tel quel, dans les racines du serveur.
    fn tel_quel(&self, dossier: &str) -> Atteint {
        let ecrit = PathBuf::from(format!("/{dossier}"));
        let reel = self.suivre(&ecrit, None);
        Atteint { ecrit, reel }
    }
}
