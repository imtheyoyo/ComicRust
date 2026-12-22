//! Mode confiné, pour un serveur qui lit des fichiers fournis par des tiers au nom d'utilisateurs
//! distants (version Docker). Réglage du processus entier, activé une fois au démarrage du serveur ;
//! jamais activé par l'application Windows ni par la ligne de commande (comportement inchangé).
//!
//! Confiné :
//! - le format WebComic est refusé partout : il référence des adresses `file://`, relatives ou
//!   `http(s)`, donc n'importe quel fichier du serveur ou service du réseau ;
//! - l'analyse des dossiers ne suit pas un lien symbolique dont la cible sort des racines.

use crate::Error;
use std::path::{Path, PathBuf};
use std::sync::{PoisonError, RwLock};

/// `None` : pas de confinement. Sinon, racines autorisées.
static RACINES: RwLock<Option<Vec<PathBuf>>> = RwLock::new(None);

/// Active le confinement et ajoute `racines` à celles déjà autorisées. Il n'y a pas de retour arrière.
pub fn activer(racines: impl IntoIterator<Item = PathBuf>) {
    let mut g = RACINES.write().unwrap_or_else(PoisonError::into_inner);
    let liste = g.get_or_insert_with(Vec::new);
    for r in racines {
        if !liste.contains(&r) {
            liste.push(r);
        }
    }
}

/// Le processus est-il confiné ?
pub fn actif() -> bool {
    RACINES.read().unwrap_or_else(PoisonError::into_inner).is_some()
}

/// `chemin`, liens résolus, est-il dans une racine ? Toujours vrai sans confinement ; faux pour un
/// chemin qui n'existe pas.
pub fn permis(chemin: &Path) -> bool {
    let g = RACINES.read().unwrap_or_else(PoisonError::into_inner);
    let Some(racines) = g.as_ref() else { return true };
    let Ok(reel) = chemin.canonicalize() else { return false };
    racines.iter().filter_map(|r| r.canonicalize().ok()).any(|r| reel.starts_with(r))
}

/// Refuse le format WebComic en mode confiné.
pub(crate) fn verifier_webcomic() -> Result<(), Error> {
    if actif() {
        return Err(Error::Unsupported("WebComic (désactivé sur le serveur)".into()));
    }
    Ok(())
}
