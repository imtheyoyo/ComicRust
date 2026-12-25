//! Ce que le serveur web impose aux scripts (version Docker). L'application Windows n'en a pas : sans
//! encadrement, rien ne change dans [`super`].
//!
//! Le serveur fournit : où sont les scripts, comment les lancer (enfermés), quels chemins ils peuvent faire
//! modifier, et le chiffrement de leurs réglages secrets. Contrat : `docs/docker/API.md`, section 12.

use comicrust_core::scripting::{Lanceur, ScriptEntry};
use std::any::Any;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Un dossier de scripts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DossierScripts {
    pub chemin: PathBuf,
    /// Mis devant le chemin relatif de chaque fichier (`perso/`), pour que deux dossiers ne se confondent pas.
    pub prefixe: &'static str,
    /// `fourni` ou `personnel`.
    pub origine: &'static str,
}

/// De quoi lancer un script.
pub struct Lancement {
    pub lanceur: Lanceur,
    /// Dossier du module `comicrust.py`, déjà écrit, que le script ne peut pas modifier.
    pub module_dir: PathBuf,
    /// Dossiers des modules partagés, le premier l'emporte : du même lot que le script.
    pub lib_dirs: Vec<PathBuf>,
    /// Durée maximale, attente des réponses non comprise.
    pub delai: Duration,
    /// Place occupée tant que le script tourne ; rendue à sa fin.
    pub place: Box<dyn Any + Send + Sync>,
    /// Début du nom des fichiers provisoires de cette exécution, unique.
    pub provisoires: String,
}

pub trait Encadrement: Send + Sync {
    /// Dossiers de scripts. À identifiant égal, le premier l'emporte.
    fn dossiers(&self) -> Vec<DossierScripts>;

    /// Change avec les dossiers de scripts (mise à jour des scripts fournis) : la liste est alors à relire.
    fn generation(&self) -> u64;

    /// Revérifie les fichiers des scripts mis à jour ; altérés, ils sont abandonnés et [`Self::generation`] change.
    fn controler(&self);

    /// À dire à l'utilisateur avec la liste des scripts.
    fn avis(&self) -> Option<String>;

    /// Adresse d'un faux service de traduction (essais seulement) ; `None` : le vrai.
    fn service_traduction(&self) -> Option<String>;

    /// Place et commande de lancement. `ecriture` : le script peut écrire lui-même dans les fichiers des livres.
    fn lancer(&self, entree: &ScriptEntry, ecriture: bool) -> Result<Lancement, String>;

    /// Pourquoi les fichiers des livres ne peuvent pas être modifiés (`None` : ils le peuvent).
    fn motif_fichiers(&self) -> Option<String>;

    /// Script fourni qui ne sert qu'à modifier des fichiers : refusé d'avance quand c'est interdit.
    fn modifie_fichiers(&self, id: &str) -> bool;

    /// Déplacement de `de` vers `vers` : rend la destination à employer (casse des dossiers existants), ou le motif
    /// du refus. Appelé à l'aperçu, puis juste avant l'opération.
    fn verifier_deplacement(&self, de: &Path, vers: &Path) -> Result<PathBuf, String>;

    /// Écriture dans le fichier `chemin`.
    fn verifier_fichier(&self, chemin: &Path) -> Result<(), String>;

    /// Supprime les fichiers provisoires `<prefixe>….tmp` laissés dans `dossier` par un script tué. Rend leur nombre.
    fn retirer_provisoires(&self, dossier: &Path, prefixe: &str) -> usize;

    /// Ce dossier vide peut-il être supprimé ?
    fn dossier_supprimable(&self, dossier: &Path) -> bool;

    /// Forme enregistrée du réglage secret `cle` du fichier `script`.
    fn chiffrer(&self, script: &str, cle: &str, clair: &str) -> Result<String, String>;

    /// Inverse ; vide si la valeur n'est plus lisible (elle sera redemandée).
    fn dechiffrer(&self, script: &str, cle: &str, chiffre: &str) -> String;

    /// Attente maximale d'une réponse de l'utilisateur : au-delà, le script est arrêté.
    fn attente_reponse(&self) -> Duration;
}
