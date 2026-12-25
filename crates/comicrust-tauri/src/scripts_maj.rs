//! Mise à jour des scripts d'exemple depuis GitHub, sans mettre à jour l'application
//! (`tauri-v1.0.6`). Contrat IPC : `docs/tauri/ipc-scripts-maj.md` ; fonctionnement : `docs/scripts.md`.
//!
//! - **Manifeste publié** : `scripts-exemples/manifeste.json` dans le dépôt (copié dans `scripts\`
//!   du zip) liste chaque fichier livré (chemin relatif à `scripts\`, SHA-256, taille), la version
//!   du lot (`AAAA.MM.JJ[.N]`) et la version minimale de l'application. Un test vérifie qu'il
//!   correspond exactement aux fichiers du dossier (régénération : voir `tests_scripts_maj.rs`).
//! - **Source** : `https://raw.githubusercontent.com/imtheyoyo/ComicRust/main/scripts-exemples/`
//!   (branche `main`, qui n'avance qu'après une recette validée). La variable d'environnement
//!   [`VAR_URL`] la remplace (recette, tests : faux serveur local) ; jamais montrée à l'utilisateur.
//!   HTTPS obligatoire (adresse locale `127.0.0.1` / `localhost` admise pour les essais),
//!   redirections HTTPS seulement : client HTTP de la mise à jour de l'application ([`crate::maj`]).
//! - **Suivi local** : `data\scripts-livres.txt`, le même fichier que la mise à jour de
//!   l'application (`<sha256>\t<scripts/chemin>`) : empreinte de chaque fichier tel que livré.
//!   Un fichier est « non modifié » si son empreinte est celle notée là, ou celle du manifeste
//!   local `scripts\manifeste.json` (premier usage, fichier livré par le zip).
//! - **Vérification** : chaque fichier est classé (à jour, mise à jour disponible, modifié
//!   localement, nouveau, supprimé par l'utilisateur, retiré du lot). Refus si la version minimale
//!   de l'application n'est pas atteinte ; rien n'est proposé si le lot publié est plus ancien que
//!   celui installé (release publiée avant l'avancée de `main`).
//! - **Installation** : téléchargement des fichiers retenus dans `data\maj-scripts\`, contrôle de
//!   la taille et du SHA-256, puis remplacement **tout ou rien** (une erreur défait tout). Un
//!   fichier modifié localement n'est remplacé que s'il est coché, après sauvegarde dans
//!   `data\sauvegardes\scripts\<date>\`. Jamais d'écriture hors de `scripts\` et `data\`, jamais
//!   de suppression d'un fichier de l'utilisateur, jamais à travers un lien symbolique.

use crate::maj::{self, sha256_of};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Nom du manifeste, à la racine de `scripts\` (et de `scripts-exemples/` dans le dépôt).
pub const FICHIER_MANIFESTE: &str = "manifeste.json";
/// Adresse des scripts publiés (branche `main`).
pub const URL_BASE: &str = "https://raw.githubusercontent.com/imtheyoyo/ComicRust/main/scripts-exemples/";
/// Variable d'environnement qui remplace [`URL_BASE`] (recette, tests).
pub const VAR_URL: &str = "COMICRUST_SCRIPTS_URL";
/// Format du manifeste compris par cette version.
pub const FORMAT_MANIFESTE: u32 = 1;
/// Dossier de travail dans `data\` (téléchargements, anciens fichiers pendant le remplacement).
pub const DOSSIER_TRAVAIL: &str = "maj-scripts";
/// Dossier des sauvegardes dans `data\` (`sauvegardes\scripts\<date>\…`).
pub const DOSSIER_SAUVEGARDES: &str = "sauvegardes";
const DOSSIER_SCRIPTS: &str = "scripts";
const TAILLE_MAX_MANIFESTE: u64 = 1 << 20;
const TAILLE_MAX_FICHIER: u64 = 20 << 20;
const TAILLE_MAX_TOTALE: u64 = 100 << 20;
const NB_MAX_FICHIERS: usize = 2000;
const PROFONDEUR_MAX: usize = 8;
const LONGUEUR_MAX_CHEMIN: usize = 200;

// ─────────────────────────────── Manifeste ───────────────────────────────

/// Un fichier du lot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FichierManifeste {
    /// Chemin relatif à `scripts\`, séparateur `/`.
    pub chemin: String,
    /// SHA-256 en hexadécimal minuscule.
    pub sha256: String,
    /// Taille en octets.
    pub taille: u64,
}

/// `manifeste.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifeste {
    pub format: u32,
    /// Version du lot : `AAAA.MM.JJ` ou `AAAA.MM.JJ.N`.
    pub version: String,
    /// Version minimale de ComicRust qui accepte ce lot (`1.0.6`).
    pub version_minimale_application: String,
    pub fichiers: Vec<FichierManifeste>,
}

/// Chemin relatif → clé de comparaison (minuscules : Windows ignore la casse).
fn cle(chemin: &str) -> String {
    chemin.to_lowercase()
}

/// Clé du suivi local `data\scripts-livres.txt` (relative au dossier de l'application).
fn cle_suivi(chemin: &str) -> String {
    format!("{DOSSIER_SCRIPTS}/{}", cle(chemin))
}

/// Vérifie un chemin du manifeste : relatif, `/` comme séparateur, sans `..`, `.`, composant
/// vide, `\`, `:`, caractère interdit par Windows ou de contrôle, nom réservé (`CON`, `NUL`…),
/// fin par un point ou une espace, `__pycache__` ; profondeur et longueur bornées. Le manifeste
/// lui-même n'est pas listé.
pub fn verifier_chemin(chemin: &str) -> Result<(), String> {
    let refus = |motif: &str| Err(format!("chemin refusé dans le manifeste « {chemin} » : {motif}"));
    if chemin.is_empty() || chemin.len() > LONGUEUR_MAX_CHEMIN {
        return refus("vide ou trop long");
    }
    if chemin.starts_with('/') {
        return refus("chemin absolu");
    }
    let parties: Vec<&str> = chemin.split('/').collect();
    if parties.len() > PROFONDEUR_MAX {
        return refus("trop de sous-dossiers");
    }
    for p in &parties {
        if p.is_empty() || *p == "." || *p == ".." {
            return refus("composant vide, « . » ou « .. »");
        }
        if p.chars().any(|c| c.is_control() || matches!(c, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*')) {
            return refus("caractère interdit");
        }
        if p.ends_with('.') || p.ends_with(' ') || p.starts_with(' ') {
            return refus("espace ou point en bord de nom");
        }
        let base = p.split('.').next().unwrap_or("").to_ascii_uppercase();
        let reserve = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ((base.starts_with("COM") || base.starts_with("LPT"))
                && base.len() == 4
                && base.as_bytes()[3].is_ascii_digit());
        if reserve {
            return refus("nom réservé par Windows");
        }
        if p.eq_ignore_ascii_case("__pycache__") {
            return refus("__pycache__");
        }
    }
    if chemin.eq_ignore_ascii_case(FICHIER_MANIFESTE) {
        return refus("le manifeste ne se liste pas lui-même");
    }
    Ok(())
}

/// Version de lot bien formée : 1 à 4 nombres séparés par des points.
fn version_lot_valide(v: &str) -> bool {
    let parties: Vec<&str> = v.split('.').collect();
    (1..=4).contains(&parties.len())
        && parties.iter().all(|p| !p.is_empty() && p.len() <= 9 && p.chars().all(|c| c.is_ascii_digit()))
}

/// Compare deux versions de lot (`2026.11.29` < `2026.11.29.1` < `2026.12.01`).
pub fn comparer_versions_lot(a: &str, b: &str) -> Ordering {
    let nombres = |v: &str| v.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    let (mut x, mut y) = (nombres(a), nombres(b));
    let n = x.len().max(y.len());
    x.resize(n, 0);
    y.resize(n, 0);
    x.cmp(&y)
}

/// SHA-256 en hexadécimal minuscule.
pub fn hex(octets: &[u8]) -> String {
    Sha256::digest(octets).iter().map(|b| format!("{b:02x}")).collect()
}

impl Manifeste {
    /// Lit et valide un manifeste (publié ou local). Tout chemin douteux fait refuser le
    /// manifeste entier.
    pub fn analyser(octets: &[u8]) -> Result<Manifeste, String> {
        if octets.len() as u64 > TAILLE_MAX_MANIFESTE {
            return Err("manifeste des scripts trop gros : refusé".into());
        }
        let texte = std::str::from_utf8(octets).map_err(|_| "manifeste des scripts illisible (UTF-8)".to_string())?;
        let m: Manifeste = serde_json::from_str(texte.trim_start_matches('\u{feff}'))
            .map_err(|e| format!("manifeste des scripts illisible : {e}"))?;
        if m.format > FORMAT_MANIFESTE {
            return Err(format!(
                "manifeste des scripts au format {} (cette version de ComicRust lit le format {FORMAT_MANIFESTE}) : \
                 mettez d'abord ComicRust à jour",
                m.format
            ));
        }
        if !version_lot_valide(&m.version) {
            return Err(format!("version du lot de scripts illisible : « {} »", m.version));
        }
        if maj::parse_version(&m.version_minimale_application).is_none() {
            return Err(format!("version minimale illisible : « {} »", m.version_minimale_application));
        }
        if m.fichiers.len() > NB_MAX_FICHIERS {
            return Err("manifeste des scripts : trop de fichiers".into());
        }
        let mut vus = BTreeSet::new();
        let mut total = 0u64;
        for f in &m.fichiers {
            verifier_chemin(&f.chemin)?;
            if !vus.insert(cle(&f.chemin)) {
                return Err(format!("manifeste des scripts : « {} » est listé deux fois", f.chemin));
            }
            if f.sha256.len() != 64 || !f.sha256.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')) {
                return Err(format!("manifeste des scripts : empreinte de « {} » illisible", f.chemin));
            }
            if f.taille > TAILLE_MAX_FICHIER {
                return Err(format!("manifeste des scripts : « {} » est trop gros", f.chemin));
            }
            total += f.taille;
        }
        if total > TAILLE_MAX_TOTALE {
            return Err("manifeste des scripts : lot trop gros".into());
        }
        // Un fichier ne peut pas être aussi un dossier d'un autre (`a` et `a/b`).
        for f in &m.fichiers {
            let k = cle(&f.chemin);
            if vus.range(format!("{k}/")..).next().is_some_and(|s| s.starts_with(&format!("{k}/"))) {
                return Err(format!("manifeste des scripts : « {} » est à la fois fichier et dossier", f.chemin));
            }
        }
        Ok(m)
    }

    /// Manifeste des fichiers présents dans `dossier` (dépôt : `scripts-exemples/`), triés par
    /// chemin. Ignorés : le manifeste, `__pycache__`, `*.pyc`/`*.pyo`, fichiers parasites des
    /// systèmes et éditeurs (`Thumbs.db`, `desktop.ini`, `.DS_Store`, `*~`, `*.swp`), liens.
    pub fn depuis_dossier(dossier: &Path, version: &str, version_minimale: &str) -> std::io::Result<Manifeste> {
        let mut fichiers = Vec::new();
        lister(dossier, dossier, &mut fichiers)?;
        fichiers.sort_by(|a, b| a.chemin.cmp(&b.chemin));
        Ok(Manifeste {
            format: FORMAT_MANIFESTE,
            version: version.to_string(),
            version_minimale_application: version_minimale.to_string(),
            fichiers,
        })
    }

    /// Texte JSON tel qu'écrit dans le dépôt (indenté, fin de ligne finale).
    pub fn en_json(&self) -> String {
        let mut s = serde_json::to_string_pretty(self).unwrap_or_default();
        s.push('\n');
        s
    }

    fn par_cle(&self) -> BTreeMap<String, &FichierManifeste> {
        self.fichiers.iter().map(|f| (cle(&f.chemin), f)).collect()
    }
}

fn parasite(nom: &str) -> bool {
    let n = nom.to_ascii_lowercase();
    matches!(n.as_str(), "thumbs.db" | "desktop.ini" | ".ds_store")
        || n.ends_with(".pyc")
        || n.ends_with(".pyo")
        || n.ends_with('~')
        || n.ends_with(".swp")
}

fn lister(racine: &Path, dir: &Path, out: &mut Vec<FichierManifeste>) -> std::io::Result<()> {
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let nom = e.file_name().to_string_lossy().into_owned();
        let t = e.file_type()?;
        if t.is_dir() {
            if !nom.eq_ignore_ascii_case("__pycache__") {
                lister(racine, &e.path(), out)?;
            }
        } else if t.is_file() && !parasite(&nom) {
            let rel = e.path().strip_prefix(racine).map(maj::texte_rel).unwrap_or(nom);
            if rel.eq_ignore_ascii_case(FICHIER_MANIFESTE) {
                continue;
            }
            let octets = std::fs::read(e.path())?;
            out.push(FichierManifeste { chemin: rel, sha256: hex(&octets), taille: octets.len() as u64 });
        }
    }
    Ok(())
}

/// Manifeste local (`scripts\manifeste.json`), s'il est présent et valide.
fn manifeste_local(app_dir: &Path) -> Option<Manifeste> {
    let octets = std::fs::read(app_dir.join(DOSSIER_SCRIPTS).join(FICHIER_MANIFESTE)).ok()?;
    Manifeste::analyser(&octets).ok()
}

/// Premier lancement sans `data\scripts-livres.txt` mais avec `scripts\manifeste.json` (zip
/// 1.0.6 ou plus récent) : relevé des fichiers livrés, c'est-à-dire ceux dont l'empreinte
/// correspond au manifeste local, plus le manifeste lui-même (appelé par
/// [`maj::assurer_manifeste_scripts`]). `None` sans manifeste local valide.
pub fn releve_depuis_manifeste_local(app_dir: &Path) -> Option<maj::Manifeste> {
    let local = manifeste_local(app_dir)?;
    let scripts = app_dir.join(DOSSIER_SCRIPTS);
    let mut m = maj::Manifeste::new();
    for f in &local.fichiers {
        let p = scripts.join(&f.chemin);
        if fichier_ordinaire(&p) && sha256_of(&p).is_ok_and(|h| h == f.sha256) {
            m.insert(cle_suivi(&f.chemin), (f.sha256.clone(), format!("{DOSSIER_SCRIPTS}/{}", f.chemin)));
        }
    }
    let p = scripts.join(FICHIER_MANIFESTE);
    if let Ok(h) = sha256_of(&p) {
        m.insert(cle_suivi(FICHIER_MANIFESTE), (h, format!("{DOSSIER_SCRIPTS}/{FICHIER_MANIFESTE}")));
    }
    Some(m)
}

/// Fichier ordinaire (ni dossier, ni lien symbolique).
fn fichier_ordinaire(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_file())
}

// ─────────────────────────────── Classement ───────────────────────────────

/// Classement d'un fichier (`ChangementScript.etat`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EtatFichier {
    /// Identique à la version publiée.
    AJour,
    /// Version publiée différente, fichier local non modifié : coché par défaut.
    MiseAJour,
    /// Nouveau fichier du lot : coché par défaut.
    Nouveau,
    /// Modifié par l'utilisateur (empreinte différente de celle livrée) : décoché par défaut,
    /// sauvegardé avant remplacement.
    Modifie,
    /// Livré puis supprimé par l'utilisateur : décoché par défaut (réinstallé si coché).
    Supprime,
    /// Livré autrefois, absent du lot publié : signalé, jamais supprimé.
    Retire,
}

impl EtatFichier {
    /// Coché par défaut dans la liste.
    pub fn coche_par_defaut(self) -> bool {
        matches!(self, EtatFichier::MiseAJour | EtatFichier::Nouveau)
    }

    /// Peut être installé (si l'utilisateur le coche).
    pub fn installable(self) -> bool {
        matches!(self, EtatFichier::MiseAJour | EtatFichier::Nouveau | EtatFichier::Modifie | EtatFichier::Supprime)
    }
}

/// Un fichier à montrer (tout sauf « à jour »).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangementScript {
    /// Chemin relatif à `scripts\` (`/`).
    pub chemin: String,
    pub etat: EtatFichier,
    /// Taille publiée en octets (0 pour un fichier retiré).
    pub taille: u64,
    /// Coché par défaut.
    pub coche: bool,
    /// La version publiée diffère de celle livrée à l'origine (vraie mise à jour) : toujours vrai
    /// pour `miseAJour` et `nouveau`, faux pour `retire` ; pour `modifie` et `supprime`, faux
    /// seulement si l'empreinte livrée est connue et égale à la publiée (rien de nouveau : le fichier
    /// peut seulement être remis dans sa version d'origine).
    pub nouvelle_version: bool,
}

/// Résultat de `scripts_maj_verifier`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifScripts {
    /// Version du lot publié.
    pub version_lot: String,
    /// Version du lot installé (`scripts\manifeste.json`), absente avant la 1.0.6.
    pub version_lot_installee: Option<String>,
    pub version_minimale: String,
    pub version_application: String,
    /// Lot publié plus ancien que le lot installé : rien n'est proposé.
    pub lot_plus_ancien: bool,
    /// Fichiers identiques à la version publiée.
    pub a_jour: usize,
    /// Mises à jour et nouveaux fichiers (cochés par défaut).
    pub disponibles: usize,
    /// Rien de nouveau à installer : aucun changement avec `nouvelle_version` (il peut rester des
    /// fichiers seulement signalés : retirés du lot, modifiés ou supprimés sans nouvelle version).
    pub scripts_a_jour: bool,
    /// Changements, triés par catégorie puis par chemin.
    pub changements: Vec<ChangementScript>,
}

/// Ligne du classement (avec ce qu'il faut pour installer).
#[derive(Debug, Clone)]
struct Ligne {
    etat: EtatFichier,
    chemin: String,
    fichier: Option<FichierManifeste>,
    /// Voir [`ChangementScript::nouvelle_version`].
    nouvelle_version: bool,
}

/// Classe les fichiers du lot publié par rapport à `scripts\` et au suivi local.
fn classer(app_dir: &Path, distant: &Manifeste) -> Vec<Ligne> {
    let scripts = app_dir.join(DOSSIER_SCRIPTS);
    let suivi = maj::lire_manifeste(app_dir).unwrap_or_default();
    let local = manifeste_local(app_dir);
    let local_par_cle = local.as_ref().map(Manifeste::par_cle).unwrap_or_default();
    // Empreinte « livrée » d'un fichier : suivi local, sinon manifeste local (premier usage).
    let livree = |k: &str, h: &str| {
        suivi.get(&cle_suivi(k)).is_some_and(|(x, _)| x == h) || local_par_cle.get(k).is_some_and(|f| f.sha256 == h)
    };
    // Empreinte d'origine d'un fichier (pour `nouvelle_version`) : le suivi ; sinon le manifeste
    // local, sauf s'il est déjà celui du lot publié (écrit par une installation précédente, il
    // décrit alors la version publiée et non celle sur laquelle l'utilisateur a travaillé).
    let local_d_origine = local.as_ref().is_some_and(|m| m.version != distant.version);
    let livree_origine = |k: &str| -> Option<String> {
        suivi
            .get(&cle_suivi(k))
            .map(|(h, _)| h.clone())
            .or_else(|| local_d_origine.then(|| local_par_cle.get(k).map(|f| f.sha256.clone())).flatten())
    };
    let mut lignes = Vec::new();
    for f in &distant.fichiers {
        let k = cle(&f.chemin);
        let p = scripts.join(&f.chemin);
        let etat = match std::fs::symlink_metadata(&p) {
            Ok(m) if m.file_type().is_file() => match sha256_of(&p) {
                Ok(h) if h == f.sha256 => EtatFichier::AJour,
                Ok(h) if livree(&k, &h) => EtatFichier::MiseAJour,
                _ => EtatFichier::Modifie,
            },
            // Dossier ou lien à la place du fichier : traité comme une modification de
            // l'utilisateur (l'installation le refusera s'il est coché).
            Ok(_) => EtatFichier::Modifie,
            Err(_) if suivi.contains_key(&cle_suivi(&k)) => EtatFichier::Supprime,
            Err(_) => EtatFichier::Nouveau,
        };
        let nouvelle_version = match etat {
            EtatFichier::AJour | EtatFichier::Retire => false,
            EtatFichier::MiseAJour | EtatFichier::Nouveau => true,
            // Version publiée = version livrée : rien de nouveau (livrée inconnue : par prudence,
            // considérée comme nouvelle).
            EtatFichier::Modifie | EtatFichier::Supprime => livree_origine(&k).is_none_or(|h| h != f.sha256),
        };
        lignes.push(Ligne { etat, chemin: f.chemin.clone(), fichier: Some(f.clone()), nouvelle_version });
    }
    // Retirés du lot : livrés (suivi ou manifeste local), encore présents, absents du lot publié.
    let distants = distant.par_cle();
    let mut retires: BTreeMap<String, String> = BTreeMap::new();
    for (_, rel) in suivi.values() {
        if let Some(c) = rel.strip_prefix("scripts/").or_else(|| rel.strip_prefix("Scripts/")) {
            retires.insert(cle(c), c.to_string());
        }
    }
    for f in local.iter().flat_map(|m| &m.fichiers) {
        retires.entry(cle(&f.chemin)).or_insert_with(|| f.chemin.clone());
    }
    for (k, c) in retires {
        if !distants.contains_key(&k)
            && !k.eq_ignore_ascii_case(FICHIER_MANIFESTE)
            && verifier_chemin(&c).is_ok()
            && fichier_ordinaire(&scripts.join(&c))
        {
            lignes.push(Ligne { etat: EtatFichier::Retire, chemin: c, fichier: None, nouvelle_version: false });
        }
    }
    lignes.sort_by(|a, b| a.etat.cmp(&b.etat).then_with(|| a.chemin.cmp(&b.chemin)));
    lignes
}

/// Version minimale atteinte, sinon message de refus.
fn verifier_version_minimale(distant: &Manifeste, version_app: &str) -> Result<(), String> {
    let (Some(min), Some(app)) =
        (maj::parse_version(&distant.version_minimale_application), maj::parse_version(version_app))
    else {
        return Err("version de l'application illisible".into());
    };
    if app < min {
        return Err(format!(
            "les scripts publiés demandent ComicRust {} ou plus récent (version actuelle : {version_app}) : \
             mettez d'abord l'application à jour (Aide ▸ Rechercher des mises à jour)",
            distant.version_minimale_application
        ));
    }
    Ok(())
}

/// Lot publié strictement plus ancien que le lot installé.
fn lot_plus_ancien(app_dir: &Path, distant: &Manifeste) -> (Option<String>, bool) {
    let installee = manifeste_local(app_dir).map(|m| m.version);
    let ancien = installee.as_deref().is_some_and(|v| comparer_versions_lot(&distant.version, v) == Ordering::Less);
    (installee, ancien)
}

/// Vérification à partir d'un manifeste publié déjà téléchargé (noyau de `scripts_maj_verifier`).
pub fn verifier_avec(app_dir: &Path, distant: &Manifeste, version_app: &str) -> Result<VerifScripts, String> {
    verifier_version_minimale(distant, version_app)?;
    let (version_lot_installee, ancien) = lot_plus_ancien(app_dir, distant);
    let lignes = if ancien { Vec::new() } else { classer(app_dir, distant) };
    let a_jour = lignes.iter().filter(|l| l.etat == EtatFichier::AJour).count();
    let changements: Vec<ChangementScript> = lignes
        .into_iter()
        .filter(|l| l.etat != EtatFichier::AJour)
        .map(|l| ChangementScript {
            taille: l.fichier.as_ref().map_or(0, |f| f.taille),
            coche: l.etat.coche_par_defaut(),
            chemin: l.chemin,
            etat: l.etat,
            nouvelle_version: l.nouvelle_version,
        })
        .collect();
    Ok(VerifScripts {
        version_lot: distant.version.clone(),
        version_lot_installee,
        version_minimale: distant.version_minimale_application.clone(),
        version_application: version_app.to_string(),
        lot_plus_ancien: ancien,
        a_jour,
        disponibles: changements.iter().filter(|c| c.coche).count(),
        scripts_a_jour: !changements.iter().any(|c| c.nouvelle_version),
        changements,
    })
}

// ─────────────────────────────── Installation ───────────────────────────────

/// Bilan de `scripts_maj_installer`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BilanScripts {
    /// Version du lot installé.
    pub version_lot: String,
    /// Fichiers installés (remplacés ou ajoutés), chemins relatifs à `scripts\`.
    pub installes: Vec<String>,
    /// Fichiers modifiés localement sauvegardés avant remplacement.
    pub sauvegardes: Vec<String>,
    /// Dossier de la sauvegarde (`data\sauvegardes\scripts\<date>`), s'il y en a une.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dossier_sauvegarde: Option<String>,
}

// Remplacement tout ou rien (installation : fonction `reseau` et tests).
#[cfg(any(test, feature = "reseau"))]
use remplacement::*;

#[cfg(any(test, feature = "reseau"))]
mod remplacement {
    use std::path::{Path, PathBuf};

    /// Refuse d'écrire à travers un lien : chaque dossier existant entre `scripts\` et la cible doit
    /// être un vrai dossier, la cible (si elle existe) un fichier ordinaire.
    pub(super) fn verifier_cible(scripts: &Path, chemin: &str) -> Result<(), String> {
        let mut p = scripts.to_path_buf();
        let parties: Vec<&str> = chemin.split('/').collect();
        for (i, part) in parties.iter().enumerate() {
            p.push(part);
            let Ok(m) = std::fs::symlink_metadata(&p) else { return Ok(()) };
            let derniere = i + 1 == parties.len();
            let ok = if derniere { m.file_type().is_file() } else { m.file_type().is_dir() };
            if !ok {
                return Err(format!(
                    "« {chemin} » : {} est un lien ou n'est pas du type attendu, rien n'a été modifié",
                    p.display()
                ));
            }
        }
        Ok(())
    }

    /// Déplace un fichier (renommage, sinon copie puis suppression : `data\` et `scripts\` sont
    /// normalement sur le même disque).
    pub(super) fn deplacer(de: &Path, vers: &Path) -> std::io::Result<()> {
        if let Some(p) = vers.parent() {
            std::fs::create_dir_all(p)?;
        }
        if std::fs::rename(de, vers).is_ok() {
            return Ok(());
        }
        std::fs::copy(de, vers)?;
        std::fs::remove_file(de)
    }

    /// Changement fait pendant le remplacement, pour pouvoir le défaire.
    pub(super) enum Fait {
        Remplace { cible: PathBuf, ancien: PathBuf },
        Cree(PathBuf),
        Dossier(PathBuf),
    }

    /// Défait les changements (du dernier au premier). Renvoie les anciens fichiers qui n'ont pas pu
    /// être remis (restés dans le dossier de travail, qui n'est alors pas supprimé).
    pub(super) fn defaire(faits: Vec<Fait>) -> Vec<PathBuf> {
        let mut restes = Vec::new();
        for f in faits.into_iter().rev() {
            match f {
                Fait::Remplace { cible, ancien } => {
                    let _ = std::fs::remove_file(&cible);
                    if deplacer(&ancien, &cible).is_err() {
                        restes.push(ancien);
                    }
                }
                Fait::Cree(p) => {
                    let _ = std::fs::remove_file(&p);
                }
                Fait::Dossier(d) => {
                    let _ = std::fs::remove_dir(&d);
                }
            }
        }
        restes
    }

    /// Crée les dossiers manquants de `p` sous `racine` en les notant (pour les défaire).
    pub(super) fn creer_dossiers(racine: &Path, chemin: &str, faits: &mut Vec<Fait>) -> std::io::Result<()> {
        let mut d = racine.to_path_buf();
        let parties: Vec<&str> = chemin.split('/').collect();
        for part in &parties[..parties.len().saturating_sub(1)] {
            d.push(part);
            if !d.exists() {
                std::fs::create_dir(&d)?;
                faits.push(Fait::Dossier(d.clone()));
            }
        }
        Ok(())
    }

    /// Pose les fichiers préparés (`prep/<chemin>`) dans `scripts\`, tout ou rien. Les anciens fichiers
    /// passent par `anciens/` (dans `data\`) le temps du remplacement.
    pub(super) fn remplacer(scripts: &Path, prep: &Path, anciens: &Path, chemins: &[String]) -> Result<(), String> {
        let mut faits = Vec::new();
        let res = (|| -> Result<(), String> {
            for c in chemins {
                let cible = scripts.join(c);
                creer_dossiers(scripts, c, &mut faits)
                    .map_err(|e| format!("« {c} » : dossier impossible à créer : {e}"))?;
                if cible.exists() {
                    let ancien = anciens.join(c);
                    deplacer(&cible, &ancien).map_err(|e| {
                        format!("« {c} » impossible à remplacer (fichier ouvert dans un autre programme ?) : {e}")
                    })?;
                    faits.push(Fait::Remplace { cible: cible.clone(), ancien });
                } else {
                    faits.push(Fait::Cree(cible.clone()));
                }
                deplacer(&prep.join(c), &cible).map_err(|e| format!("« {c} » impossible à écrire : {e}"))?;
            }
            Ok(())
        })();
        match res {
            Ok(()) => Ok(()),
            Err(e) => {
                let restes = defaire(faits);
                if restes.is_empty() {
                    Err(format!("{e}. Mise à jour des scripts annulée : rien n'a été modifié."))
                } else {
                    let noms: Vec<String> = restes.iter().map(|p| p.display().to_string()).collect();
                    Err(format!(
                        "{e}. Mise à jour des scripts annulée, mais certains fichiers n'ont pas pu être remis en place \
                         (copies conservées) : {}",
                        noms.join(", ")
                    ))
                }
            }
        }
    }
}

/// Adresse d'un fichier du lot (chemin déjà validé ; octets hors caractères sûrs encodés).
pub fn url_fichier(base: &str, chemin: &str) -> String {
    let mut s = String::from(base);
    if !s.ends_with('/') {
        s.push('/');
    }
    for b in chemin.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/') {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

/// Adresse de base acceptée : `https://…`, ou une adresse de la machine (essais, tests).
pub fn url_base_valide(url: &str) -> bool {
    let u = url.to_ascii_lowercase();
    let local = ["http://127.0.0.1:", "http://127.0.0.1/", "http://localhost:", "http://localhost/", "http://[::1]:"];
    (u.starts_with("https://") || local.iter().any(|l| u.starts_with(l))) && !u.chars().any(char::is_whitespace)
}

/// Adresse de base effective ([`VAR_URL`] si elle est définie et valide, sinon [`URL_BASE`]).
pub fn url_base() -> String {
    std::env::var(VAR_URL)
        .ok()
        .map(|u| u.trim().to_string())
        .filter(|u| url_base_valide(u))
        .map(|u| if u.ends_with('/') { u } else { format!("{u}/") })
        .unwrap_or_else(|| URL_BASE.to_string())
}

/// Horodatage du dossier de sauvegarde (`2026-11-29_14-05-31`).
pub fn horodatage() -> String {
    chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string()
}

#[cfg(any(test, feature = "reseau"))]
pub use reseau::*;

#[cfg(any(test, feature = "reseau"))]
mod reseau {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering as Ord_};
    use std::sync::Arc;

    use maj::ErreurReseau;

    /// Conseil ajouté aux refus qui peuvent venir du cache de GitHub juste après une publication.
    ///
    /// raw.githubusercontent.com est servi par un cache (Fastly, `Cache-Control: max-age=300`) :
    /// pendant quelques minutes après une publication, le manifeste et les fichiers peuvent venir de
    /// versions différentes. Ni un paramètre de requête unique (`?t=…`) ni l'en-tête
    /// `Cache-Control: no-cache` ne contournent ce cache (vérifié : réponse `X-Cache: HIT` avec le
    /// même `Source-Age`) ; le refus est donc gardé (la vérification d'empreinte protège
    /// l'installation) et le message explique d'attendre.
    pub const CONSEIL_PUBLICATION: &str = "si une nouvelle version des scripts vient d'être publiée sur GitHub, \
        son cache peut encore servir l'ancienne pendant quelques minutes : réessaie dans quelques minutes";

    /// Message d'un échec de téléchargement du manifeste publié.
    pub fn message_erreur_manifeste(e: &ErreurReseau) -> String {
        match e {
            ErreurReseau::Statut(404) => {
                "Aucun lot de scripts publié à cette adresse (manifeste introuvable, code 404)".into()
            }
            ErreurReseau::Statut(code) => {
                format!("GitHub a répondu une erreur (code {code}) : réessaie plus tard")
            }
            ErreurReseau::Injoignable(d) => format!("GitHub injoignable : vérifie la connexion ({d})"),
            ErreurReseau::TropGros(_) => "manifeste des scripts trop gros : refusé".into(),
            ErreurReseau::Autre(d) => format!("manifeste des scripts impossible à télécharger ({d})"),
        }
    }

    /// Message d'un échec de téléchargement d'un fichier du lot (`chemin`).
    pub fn message_erreur_fichier(chemin: &str, e: &ErreurReseau) -> String {
        match e {
            // Plus long qu'annoncé : le fichier publié ne correspond pas au manifeste lu.
            ErreurReseau::TropGros(_) => message_non_conforme(chemin, "taille différente"),
            ErreurReseau::Statut(404) => format!(
                "« {chemin} » : introuvable sur GitHub (code 404) alors que le manifeste publié l'annonce ; \
                 {CONSEIL_PUBLICATION}"
            ),
            ErreurReseau::Statut(code) => {
                format!("« {chemin} » : GitHub a répondu une erreur (code {code}) : réessaie plus tard")
            }
            ErreurReseau::Injoignable(d) => {
                format!("« {chemin} » : GitHub injoignable pendant le téléchargement : vérifie la connexion ({d})")
            }
            ErreurReseau::Autre(d) => format!("« {chemin} » : téléchargement impossible ({d})"),
        }
    }

    /// Fichier téléchargé qui ne correspond pas au manifeste publié (taille ou empreinte). Le plus
    /// souvent : cache de GitHub juste après une publication ; sinon, fichier abîmé en route.
    pub fn message_non_conforme(chemin: &str, motif: &str) -> String {
        format!(
            "« {chemin} » : le fichier téléchargé ne correspond pas au manifeste publié ({motif}) : installation \
             refusée par sécurité ; {CONSEIL_PUBLICATION}"
        )
    }

    /// Télécharge et valide le manifeste publié.
    pub fn telecharger_manifeste(base: &str) -> Result<(Manifeste, Vec<u8>), String> {
        if !url_base_valide(base) {
            return Err("adresse des scripts refusée (HTTPS obligatoire)".into());
        }
        let url = url_fichier(base, FICHIER_MANIFESTE);
        let octets =
            maj::telecharger_octets(&url, TAILLE_MAX_MANIFESTE, None).map_err(|e| message_erreur_manifeste(&e))?;
        Ok((Manifeste::analyser(&octets)?, octets))
    }

    /// Télécharge un fichier du lot publié à `base` et vérifie sa taille et son empreinte. `delai` : réception du corps.
    pub fn telecharger_fichier(
        base: &str,
        f: &FichierManifeste,
        delai: std::time::Duration,
    ) -> Result<Vec<u8>, String> {
        let octets = maj::telecharger_octets(&url_fichier(base, &f.chemin), f.taille, Some(delai))
            .map_err(|e| message_erreur_fichier(&f.chemin, &e))?;
        if octets.len() as u64 != f.taille {
            return Err(message_non_conforme(&f.chemin, "taille différente"));
        }
        if hex(&octets) != f.sha256 {
            return Err(message_non_conforme(&f.chemin, "empreinte SHA-256 différente"));
        }
        Ok(octets)
    }

    /// Télécharge, vérifie et installe les fichiers `chemins` du lot publié à `base`.
    pub fn installer_depuis(
        app_dir: &Path,
        base: &str,
        version_app: &str,
        chemins: &[String],
        horodatage: &str,
    ) -> Result<BilanScripts, String> {
        let (distant, octets_manifeste) = telecharger_manifeste(base)?;
        verifier_version_minimale(&distant, version_app)?;
        if lot_plus_ancien(app_dir, &distant).1 {
            return Err("les scripts installés sont plus récents que ceux publiés : rien à installer".into());
        }
        let lignes = classer(app_dir, &distant);
        let voulus: BTreeSet<String> = chemins.iter().map(|c| cle(c)).collect();
        let mut retenues = Vec::new();
        for v in &voulus {
            let Some(l) = lignes.iter().find(|l| cle(&l.chemin) == *v) else {
                return Err(format!("« {v} » ne fait pas partie des scripts publiés : relancer la recherche"));
            };
            match l.etat {
                EtatFichier::AJour => {}
                EtatFichier::Retire => {
                    return Err(format!("« {} » est retiré du lot : il n'est jamais modifié", l.chemin))
                }
                _ => retenues.push(l.clone()),
            }
        }
        let mut bilan = BilanScripts { version_lot: distant.version.clone(), ..Default::default() };
        if retenues.is_empty() {
            return Ok(bilan);
        }
        let scripts = app_dir.join(DOSSIER_SCRIPTS);
        let data = app_dir.join("data");
        // Cibles sûres avant tout téléchargement.
        for l in &retenues {
            verifier_cible(&scripts, &l.chemin)?;
        }
        verifier_cible(&scripts, FICHIER_MANIFESTE)?;
        // Fichiers livrés d'après l'ancien manifeste local (remplacé plus bas) : gardés dans le
        // suivi, pour que les fichiers retirés du lot restent reconnus comme livrés.
        let releve_ancien = releve_depuis_manifeste_local(app_dir).unwrap_or_default();
        let travail = data.join(DOSSIER_TRAVAIL);
        let prep = travail.join("nouveaux");
        let anciens = travail.join("anciens");
        // Copies d'une installation précédente qui n'ont pas pu être remises en place : jamais
        // effacées automatiquement (ce sont peut-être les seules copies des fichiers).
        if std::fs::read_dir(&anciens).is_ok_and(|mut d| d.next().is_some()) {
            return Err(format!(
                "des fichiers d'une mise à jour des scripts interrompue sont restés dans {} : \
                 les remettre dans scripts\\ (ou supprimer ce dossier) puis réessayer",
                anciens.display()
            ));
        }
        let _ = std::fs::remove_dir_all(&travail);
        let nettoyer = || {
            let _ = std::fs::remove_dir_all(&travail);
        };
        // 1. Téléchargement et contrôle de chaque fichier (rien n'est encore touché).
        let telecharger = || -> Result<(), String> {
            for l in &retenues {
                let f = l.fichier.as_ref().ok_or("fichier sans description")?;
                let octets = telecharger_fichier(base, f, maj::delai_corps(f.taille))?;
                let dest = prep.join(&f.chemin);
                if let Some(p) = dest.parent() {
                    std::fs::create_dir_all(p).map_err(|e| format!("{} : {e}", p.display()))?;
                }
                std::fs::write(&dest, &octets).map_err(|e| format!("{} : {e}", dest.display()))?;
            }
            std::fs::write(prep.join(FICHIER_MANIFESTE), &octets_manifeste).map_err(|e| e.to_string())
        };
        if let Err(e) = telecharger() {
            nettoyer();
            return Err(format!("{e}. Rien n'a été modifié."));
        }
        // 2. Sauvegarde des fichiers modifiés localement (copies, dans `data\`).
        // Dossier propre à cette installation (jamais celui d'une sauvegarde précédente).
        let racine_sauvegardes = data.join(DOSSIER_SAUVEGARDES).join(DOSSIER_SCRIPTS);
        let dossier_sauvegarde = std::iter::once(racine_sauvegardes.join(horodatage))
            .chain((2..).map(|i| racine_sauvegardes.join(format!("{horodatage}-{i}"))))
            .find(|d| !d.exists())
            .expect("nom libre");
        for l in retenues.iter().filter(|l| l.etat == EtatFichier::Modifie) {
            let src = scripts.join(&l.chemin);
            if !src.exists() {
                continue;
            }
            let dest = dossier_sauvegarde.join(&l.chemin);
            let copie = dest
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::copy(&src, &dest).map(drop));
            if let Err(e) = copie {
                let _ = std::fs::remove_dir_all(&dossier_sauvegarde);
                nettoyer();
                return Err(format!("sauvegarde de « {} » impossible ({e}) : rien n'a été modifié", l.chemin));
            }
            bilan.sauvegardes.push(l.chemin.clone());
        }
        // 3. Remplacement tout ou rien (le manifeste en dernier).
        let mut a_poser: Vec<String> = retenues.iter().map(|l| l.chemin.clone()).collect();
        a_poser.push(FICHIER_MANIFESTE.to_string());
        if let Err(e) = remplacer(&scripts, &prep, &anciens, &a_poser) {
            if !bilan.sauvegardes.is_empty() {
                let _ = std::fs::remove_dir_all(&dossier_sauvegarde);
            }
            // Le dossier de travail garde les copies non remises en place, s'il y en a.
            if !e.contains("copies conservées") {
                nettoyer();
            }
            return Err(e);
        }
        nettoyer();
        // 4. Suivi local : empreintes des fichiers tels que livrés.
        let mut suivi = maj::lire_manifeste(app_dir).unwrap_or_default();
        for (k, v) in releve_ancien {
            suivi.entry(k).or_insert(v);
        }
        for l in &retenues {
            if let Some(f) = &l.fichier {
                suivi.insert(cle_suivi(&f.chemin), (f.sha256.clone(), format!("{DOSSIER_SCRIPTS}/{}", f.chemin)));
            }
        }
        suivi.insert(
            cle_suivi(FICHIER_MANIFESTE),
            (hex(&octets_manifeste), format!("{DOSSIER_SCRIPTS}/{FICHIER_MANIFESTE}")),
        );
        maj::ecrire_manifeste(app_dir, &suivi)
            .map_err(|e| format!("scripts mis à jour, mais suivi local non enregistré : {e}"))?;
        bilan.installes = retenues.into_iter().map(|l| l.chemin).collect();
        if !bilan.sauvegardes.is_empty() {
            bilan.dossier_sauvegarde = Some(dossier_sauvegarde.display().to_string());
        }
        Ok(bilan)
    }

    /// Service partagé par les commandes IPC (`scripts_maj_verifier`, `scripts_maj_installer`).
    #[derive(Clone)]
    pub struct MajScripts {
        app_dir: PathBuf,
        url_base: String,
        version_app: String,
        en_cours: Arc<AtomicBool>,
    }

    impl MajScripts {
        /// `app_dir` : dossier de l'exe (`scripts\` et `data\` à côté).
        pub fn nouveau(app_dir: PathBuf) -> Self {
            Self {
                app_dir,
                url_base: url_base(),
                version_app: maj::version_comparee(),
                en_cours: Arc::new(AtomicBool::new(false)),
            }
        }

        /// Remplace l'adresse de base (tests).
        pub fn avec_url(mut self, url: impl Into<String>) -> Self {
            self.url_base = url.into();
            self
        }

        /// Remplace la version de l'application comparée (tests).
        pub fn avec_version(mut self, v: impl Into<String>) -> Self {
            self.version_app = v.into();
            self
        }

        /// `scripts_maj_verifier` (lecture seule).
        pub fn verifier(&self) -> Result<VerifScripts, String> {
            let (distant, _) = telecharger_manifeste(&self.url_base)?;
            verifier_avec(&self.app_dir, &distant, &self.version_app)
        }

        /// Installation en cours.
        pub fn en_cours(&self) -> bool {
            self.en_cours.load(Ord_::SeqCst)
        }

        /// `scripts_maj_installer` : une installation à la fois.
        pub fn installer(&self, chemins: &[String]) -> Result<BilanScripts, String> {
            if self.en_cours.swap(true, Ord_::SeqCst) {
                return Err("une mise à jour des scripts est déjà en cours".into());
            }
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                installer_depuis(&self.app_dir, &self.url_base, &self.version_app, chemins, &horodatage())
            }))
            .unwrap_or_else(|_| Err("erreur interne pendant la mise à jour des scripts".into()));
            self.en_cours.store(false, Ord_::SeqCst);
            r
        }
    }
}

#[cfg(test)]
#[path = "tests_scripts_maj.rs"]
mod tests;
