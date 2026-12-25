//! Scripts fournis en service : ceux de l'image, ou un lot plus récent téléchargé du dépôt officiel à la demande d'un
//! administrateur (`docs/docker/API.md`, section 12.9). Toujours un lot entier, jamais un mélange des deux.
//!
//! `/data/serveur/scripts-maj/` contient :
//! - `<version>-<aléa>/` : un lot complet et vérifié, avec son manifeste ; plus jamais modifié ;
//! - `actif` : nom du lot en service et empreinte de son manifeste. Son remplacement, atomique, est la mise en service ;
//! - `provisoire-<aléa>/` : téléchargement en cours. Reste d'une coupure : retiré au démarrage.
//!
//! Un script en cours tient son lot ([`Lot`] partagé) : un lot remplacé n'est effacé qu'à la fin du dernier.

use crate::comptes::aleatoire_hexa;
use crate::Erreur;
use comicrust_tauri::maj::{parse_version, VERSION_ACTUELLE};
use comicrust_tauri::scripts_maj::{
    comparer_versions_lot, hex, telecharger_fichier, telecharger_manifeste, Manifeste, FICHIER_MANIFESTE, URL_BASE,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cmp::Ordering as Ordre;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant};

const DOSSIER: &str = "scripts-maj";
const ACTIF: &str = "actif";
const PROVISOIRE: &str = "provisoire-";
/// Durée d'un téléchargement complet. Un lot fait moins d'un mégaoctet.
const DELAI: Duration = Duration::from_secs(5 * 60);
const EN_COURS: &str = "Une mise à jour des scripts est déjà en cours : attendre sa fin.";

/// Contenu du fichier [`ACTIF`].
#[derive(Serialize, Deserialize)]
struct Actif {
    dossier: String,
    /// SHA-256 du manifeste, qui donne lui-même l'empreinte de chaque fichier.
    manifeste: String,
}

/// Un lot de scripts fournis.
pub struct Lot {
    pub dossier: PathBuf,
    /// Lot mis à jour : son manifeste, et l'empreinte de celui-ci. `None` : image.
    maj: Option<(Manifeste, String)>,
    /// Remplacé : à effacer quand plus aucun script ne l'emploie.
    a_effacer: AtomicBool,
}

impl Lot {
    /// Téléchargé, donc rangé dans `/data` ?
    pub fn est_une_mise_a_jour(&self) -> bool {
        self.maj.is_some()
    }
}

impl Drop for Lot {
    fn drop(&mut self) {
        if self.maj.is_some() && *self.a_effacer.get_mut() {
            let _ = std::fs::remove_dir_all(&self.dossier);
        }
    }
}

/// Téléchargement en préparation : effacé s'il n'aboutit pas.
struct Preparation(PathBuf);

impl Drop for Preparation {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub struct ScriptsFournis {
    racine: PathBuf,
    image: Arc<Lot>,
    manifeste_image: Option<Manifeste>,
    actif: Mutex<Arc<Lot>>,
    avis: Mutex<Option<String>>,
    generation: AtomicU64,
    /// Tenu pendant une installation ou un retour à l'image.
    installation: Mutex<()>,
    /// Dépôt officiel, sauf essais.
    adresse: String,
}

fn verrou<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Ajoute à `sortie` chaque fichier de `dossier`, par chemin relatif. Refuse liens et fichiers spéciaux.
fn inventaire(racine: &Path, dossier: &Path, sortie: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    let illisible = |e: std::io::Error| format!("dossier illisible : {e}");
    if !std::fs::symlink_metadata(dossier).map_err(illisible)?.is_dir() {
        return Err("le dossier du lot est un lien".into());
    }
    for e in std::fs::read_dir(dossier).map_err(illisible)? {
        let e = e.map_err(illisible)?;
        let chemin = e.path();
        let nom = chemin.strip_prefix(racine).unwrap_or(&chemin).to_string_lossy().into_owned();
        let t = e.file_type().map_err(illisible)?;
        if t.is_dir() {
            inventaire(racine, &chemin, sortie)?;
        } else if t.is_file() {
            sortie.push((nom, chemin));
        } else {
            return Err(format!("« {nom} » est un lien"));
        }
    }
    Ok(())
}

/// Le dossier contient-il exactement ce lot ? Un fichier en trop compte : Python pourrait l'importer.
fn verifier_lot(dossier: &Path, manifeste: &Manifeste, empreinte: &str) -> Result<(), String> {
    let mut presents = Vec::new();
    inventaire(dossier, dossier, &mut presents)?;
    let mut attendus: BTreeMap<&str, (&str, Option<u64>)> =
        manifeste.fichiers.iter().map(|f| (f.chemin.as_str(), (f.sha256.as_str(), Some(f.taille)))).collect();
    attendus.insert(FICHIER_MANIFESTE, (empreinte, None));
    for (nom, chemin) in presents {
        let Some((sha256, taille)) = attendus.remove(nom.as_str()) else {
            return Err(format!("« {nom} » est en trop"));
        };
        let modifie = || format!("« {nom} » a été modifié");
        let longueur = std::fs::metadata(&chemin).map_err(|e| format!("« {nom} » illisible : {e}"))?.len();
        if taille.is_some_and(|t| t != longueur) {
            return Err(modifie());
        }
        if hex(&std::fs::read(&chemin).map_err(|e| format!("« {nom} » illisible : {e}"))?) != sha256 {
            return Err(modifie());
        }
    }
    match attendus.keys().next() {
        Some(nom) => Err(format!("« {nom} » manque")),
        None => Ok(()),
    }
}

/// Écrit un fichier neuf, jusqu'au disque.
fn ecrire(chemin: &Path, octets: &[u8]) -> std::io::Result<()> {
    let mut f = std::fs::File::create_new(chemin)?;
    f.write_all(octets)?;
    f.sync_all()
}

/// Écrit sur le disque les noms contenus dans ce dossier et ses sous-dossiers.
fn valider_dossiers(dossier: &Path) -> std::io::Result<()> {
    for e in std::fs::read_dir(dossier)?.flatten() {
        if e.file_type()?.is_dir() {
            valider_dossiers(&e.path())?;
        }
    }
    std::fs::File::open(dossier)?.sync_all()
}

/// Ce lot convient-il à cette version de ComicRust ?
fn convient(m: &Manifeste) -> bool {
    parse_version(VERSION_ACTUELLE) >= parse_version(&m.version_minimale_application)
}

fn rien_change(e: impl std::fmt::Display) -> Erreur {
    Erreur::interne(format!("Mise à jour des scripts impossible à enregistrer : {e}. Rien n'a été modifié."))
}

impl ScriptsFournis {
    /// Scripts de l'image seulement (scripts désactivés).
    pub fn de_l_image(image: &Path, serveur: &Path, adresse: Option<&str>) -> ScriptsFournis {
        let image = Arc::new(Lot { dossier: image.to_path_buf(), maj: None, a_effacer: AtomicBool::new(false) });
        let manifeste = std::fs::read(image.dossier.join(FICHIER_MANIFESTE)).ok();
        ScriptsFournis {
            racine: serveur.join(DOSSIER),
            manifeste_image: manifeste.and_then(|o| Manifeste::analyser(&o).ok()),
            actif: Mutex::new(image.clone()),
            image,
            avis: Mutex::default(),
            generation: AtomicU64::new(1),
            installation: Mutex::default(),
            adresse: adresse.unwrap_or(URL_BASE).to_string(),
        }
    }

    /// Démarrage : reprend le lot mis à jour s'il est intact, plus récent que l'image et convient ; sinon l'efface, avec
    /// tous les restes d'une coupure.
    pub fn ouvrir(image: &Path, serveur: &Path, adresse: Option<&str>) -> ScriptsFournis {
        let s = Self::de_l_image(image, serveur, adresse);
        if !s.racine.exists() {
            return s;
        }
        let garde = match s.relire() {
            Ok(Some(lot)) => {
                println!("Scripts fournis : mise à jour {} en service.", s.version_de(&lot).unwrap_or_default());
                *verrou(&s.actif) = Arc::new(lot);
                Some(verrou(&s.actif).dossier.clone())
            }
            Ok(None) => None,
            Err(motif) => {
                s.annoncer(motif);
                None
            }
        };
        if garde.is_none() {
            let _ = std::fs::remove_file(s.racine.join(ACTIF));
        }
        for e in std::fs::read_dir(&s.racine).into_iter().flatten().flatten() {
            let chemin = e.path();
            if garde.as_ref() == Some(&chemin) || (garde.is_some() && e.file_name() == ACTIF) {
                continue;
            }
            // Jamais à travers un lien : `remove_dir_all` et `remove_file` retirent le lien lui-même.
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                let _ = std::fs::remove_dir_all(chemin);
            } else {
                let _ = std::fs::remove_file(chemin);
            }
        }
        s
    }

    /// Lot désigné par [`ACTIF`]. `Ok(None)` : aucun, ou l'image fait aussi bien. `Err` : à dire à l'administrateur.
    fn relire(&self) -> Result<Option<Lot>, String> {
        let texte = match std::fs::read(self.racine.join(ACTIF)) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("fichier « {ACTIF} » illisible : {e}")),
        };
        let a: Actif = serde_json::from_slice(&texte).map_err(|_| format!("fichier « {ACTIF} » illisible"))?;
        // Un nom de dossier d'ici, et rien d'autre.
        if !a.dossier.starts_with(|c: char| c.is_ascii_digit())
            || !a.dossier.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        {
            return Err(format!("fichier « {ACTIF} » incorrect"));
        }
        let dossier = self.racine.join(&a.dossier);
        let octets =
            std::fs::read(dossier.join(FICHIER_MANIFESTE)).map_err(|e| format!("manifeste illisible : {e}"))?;
        let manifeste = Manifeste::analyser(&octets)?;
        let recent = self
            .version_image()
            .is_some_and(|image| comparer_versions_lot(&manifeste.version, image) == Ordre::Greater);
        if !recent {
            println!(
                "Mise à jour {} des scripts effacée : l'image contient {}.",
                manifeste.version,
                self.version_image().unwrap_or("un lot sans numéro")
            );
            return Ok(None);
        }
        if !convient(&manifeste) {
            return Err("elle demande une version plus récente de ComicRust".into());
        }
        verifier_lot(&dossier, &manifeste, &a.manifeste)?;
        Ok(Some(Lot { dossier, maj: Some((manifeste, a.manifeste)), a_effacer: AtomicBool::new(false) }))
    }

    fn annoncer(&self, motif: String) {
        let avis = format!(
            "Mise à jour des scripts abandonnée ({motif}) : ComicRust a repris les scripts fournis avec l'image."
        );
        eprintln!("{avis}");
        *verrou(&self.avis) = Some(avis);
    }

    pub fn version_image(&self) -> Option<&str> {
        self.manifeste_image.as_ref().map(|m| m.version.as_str())
    }

    fn manifeste_de<'a>(&'a self, lot: &'a Lot) -> Option<&'a Manifeste> {
        lot.maj.as_ref().map(|m| &m.0).or(self.manifeste_image.as_ref())
    }

    fn version_de(&self, lot: &Lot) -> Option<String> {
        self.manifeste_de(lot).map(|m| m.version.clone())
    }

    /// Lot en service, sans le relire.
    pub fn actif(&self) -> Arc<Lot> {
        verrou(&self.actif).clone()
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    pub fn avis(&self) -> Option<String> {
        verrou(&self.avis).clone()
    }

    /// Lot en service, revérifié fichier par fichier. Altéré : abandonné pour celui de l'image.
    pub fn controler(&self) -> Arc<Lot> {
        let mut g = verrou(&self.actif);
        if let Some((manifeste, empreinte)) = &g.maj {
            if let Err(motif) = verifier_lot(&g.dossier, manifeste, empreinte) {
                self.annoncer(motif);
                // Un échec ici n'est pas grave : le lot sera de nouveau vérifié au démarrage.
                let _ = std::fs::remove_file(self.racine.join(ACTIF));
                self.remplacer(&mut g, self.image.clone());
            }
        }
        g.clone()
    }

    fn remplacer(&self, g: &mut MutexGuard<Arc<Lot>>, neuf: Arc<Lot>) {
        g.a_effacer.store(true, Ordering::SeqCst);
        **g = neuf;
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    /// `EtatMajScripts`.
    pub fn etat(&self) -> Value {
        let lot = self.controler();
        let mut v = json!({
            "source": self.source(&lot),
            "versionImage": self.version_image(),
            "versionInstallee": self.version_de(&lot),
        });
        if let Some(a) = self.avis() {
            v["avis"] = json!(a);
        }
        v
    }

    fn source(&self, lot: &Lot) -> &'static str {
        if lot.est_une_mise_a_jour() {
            "miseAJour"
        } else {
            "image"
        }
    }

    /// Manifeste publié, et ses octets.
    fn publie(&self) -> Result<(Manifeste, Vec<u8>), Erreur> {
        if self.manifeste_image.is_none() {
            // Sans numéro, rien ne garantirait qu'une nouvelle image passe avant une ancienne mise à jour.
            return Err(Erreur::nouvelle(
                409,
                "Les scripts de l'image n'ont pas de manifeste lisible : mise à jour impossible.",
            ));
        }
        let (m, octets) = telecharger_manifeste(&self.adresse)
            .map_err(|e| Erreur::nouvelle(502, format!("{e}. Rien n'a été modifié.")))?;
        if !convient(&m) {
            return Err(Erreur::nouvelle(
                409,
                "Les scripts publiés demandent une version plus récente de ComicRust : mettre d'abord à jour l'image \
                 Docker. Rien n'a été modifié.",
            ));
        }
        Ok((m, octets))
    }

    /// `scripts_maj_verifier`.
    pub fn verifier(&self) -> Result<Value, Erreur> {
        let (publie, _) = self.publie()?;
        let lot = self.controler();
        let installes = self.manifeste_de(&lot);
        let ordre = installes.map_or(Ordre::Greater, |m| comparer_versions_lot(&publie.version, &m.version));
        let avant: BTreeMap<&str, &str> =
            installes.iter().flat_map(|m| &m.fichiers).map(|f| (f.chemin.as_str(), f.sha256.as_str())).collect();
        let (mut a_jour, mut changements) = (0, Vec::new());
        if ordre == Ordre::Greater {
            for f in &publie.fichiers {
                let etat = match avant.get(f.chemin.as_str()) {
                    Some(h) if *h == f.sha256 => {
                        a_jour += 1;
                        continue;
                    }
                    Some(_) => "miseAJour",
                    None => "nouveau",
                };
                changements.push(json!({ "chemin": f.chemin, "etat": etat, "taille": f.taille, "coche": true,
                    "nouvelleVersion": true }));
            }
            for chemin in avant.keys().filter(|c| !publie.fichiers.iter().any(|f| f.chemin == **c)) {
                changements.push(json!({ "chemin": chemin, "etat": "retire", "taille": 0, "coche": true,
                    "nouvelleVersion": false }));
            }
        }
        Ok(json!({
            "versionLot": publie.version,
            "versionLotInstallee": self.version_de(&lot),
            "versionImage": self.version_image(),
            "source": self.source(&lot),
            "versionMinimale": publie.version_minimale_application,
            "versionApplication": VERSION_ACTUELLE,
            "lotPlusAncien": ordre == Ordre::Less,
            "scriptsAJour": ordre != Ordre::Greater,
            "aJour": a_jour,
            "disponibles": changements.len(),
            "changements": changements,
        }))
    }

    fn reserver(&self) -> Result<MutexGuard<'_, ()>, Erreur> {
        match self.installation.try_lock() {
            Ok(g) => Ok(g),
            Err(TryLockError::Poisoned(p)) => Ok(p.into_inner()),
            Err(TryLockError::WouldBlock) => Err(Erreur::nouvelle(409, EN_COURS)),
        }
    }

    /// `scripts_maj_installer` : installe le lot publié s'il porte encore ce numéro. Rend le bilan.
    pub fn installer(&self, voulue: &str) -> Result<Value, Erreur> {
        let _seul = self.reserver()?;
        let fin = Instant::now() + DELAI;
        let (m, octets) = self.publie()?;
        if m.version != voulue {
            return Err(Erreur::nouvelle(
                409,
                "La version publiée a changé depuis la recherche : relancer la recherche. Rien n'a été modifié.",
            ));
        }
        let ancien = self.version_de(&self.controler()).unwrap_or_default();
        if comparer_versions_lot(&m.version, &ancien) != Ordre::Greater {
            return Err(Erreur::nouvelle(409, "Les scripts en service sont déjà aussi récents : rien à installer."));
        }
        // 1. Lot complet, vérifié et écrit sur le disque, dans un dossier provisoire.
        std::fs::create_dir_all(&self.racine).map_err(rien_change)?;
        let prep = Preparation(self.racine.join(format!("{PROVISOIRE}{}", aleatoire_hexa(8))));
        std::fs::create_dir(&prep.0).map_err(rien_change)?;
        for f in &m.fichiers {
            let reste = fin.saturating_duration_since(Instant::now());
            if reste.is_zero() {
                return Err(Erreur::nouvelle(
                    502,
                    "Téléchargement des scripts trop lent : abandonné. Rien n'a été modifié.",
                ));
            }
            let octets = telecharger_fichier(&self.adresse, f, reste)
                .map_err(|e| Erreur::nouvelle(502, format!("{e}. Rien n'a été modifié.")))?;
            let vers = prep.0.join(&f.chemin);
            std::fs::create_dir_all(vers.parent().unwrap_or(&prep.0)).map_err(rien_change)?;
            ecrire(&vers, &octets).map_err(rien_change)?;
        }
        let empreinte = hex(&octets);
        ecrire(&prep.0.join(FICHIER_MANIFESTE), &octets).map_err(rien_change)?;
        verifier_lot(&prep.0, &m, &empreinte).map_err(rien_change)?;
        valider_dossiers(&prep.0).map_err(rien_change)?;
        // 2. Nom définitif, unique : jamais celui d'un lot encore employé par un script.
        let nom = format!("{}-{}", m.version, aleatoire_hexa(8));
        let dossier = self.racine.join(&nom);
        std::fs::rename(&prep.0, &dossier).map_err(rien_change)?;
        let bilan = json!({
            "versionLot": m.version,
            "installes": m.fichiers.iter().map(|f| &f.chemin).collect::<Vec<_>>(),
            "sauvegardes": [],
        });
        // Effacé si la mise en service échoue.
        let lot = Lot { dossier, maj: Some((m, empreinte.clone())), a_effacer: AtomicBool::new(true) };
        // 3. Mise en service.
        let mut g = verrou(&self.actif);
        self.designer(&Actif { dossier: nom, manifeste: empreinte }).map_err(rien_change)?;
        lot.a_effacer.store(false, Ordering::SeqCst);
        self.remplacer(&mut g, Arc::new(lot));
        *verrou(&self.avis) = None;
        println!("Scripts fournis mis à jour à la demande d'un administrateur : {ancien} -> {voulue}.");
        Ok(bilan)
    }

    fn designer(&self, a: &Actif) -> std::io::Result<()> {
        let provisoire = self.racine.join(format!("{PROVISOIRE}{ACTIF}"));
        let _ = std::fs::remove_file(&provisoire);
        // Le nom du lot est sur le disque avant le fichier qui le désigne.
        let racine = std::fs::File::open(&self.racine)?;
        racine.sync_all()?;
        ecrire(&provisoire, &serde_json::to_vec(a)?)?;
        std::fs::rename(&provisoire, self.racine.join(ACTIF))?;
        // En service dès le renommage ; au pire, une coupure rend l'ancien état.
        let _ = racine.sync_all();
        Ok(())
    }

    /// `scripts_maj_image` : revient aux scripts de l'image.
    pub fn revenir_a_l_image(&self) -> Result<(), Erreur> {
        let _seul = self.reserver()?;
        let mut g = verrou(&self.actif);
        if g.est_une_mise_a_jour() {
            match std::fs::remove_file(self.racine.join(ACTIF)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(rien_change(e)),
                _ => {}
            }
            self.remplacer(&mut g, self.image.clone());
            println!("Scripts fournis : retour à ceux de l'image, à la demande d'un administrateur.");
        }
        *verrou(&self.avis) = None;
        Ok(())
    }
}
