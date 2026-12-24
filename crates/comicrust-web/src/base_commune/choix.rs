//! Bibliothèque choisie par un compte (`<profil>/bibliotheque.json`). Une version antérieure ignore ce
//! fichier et rouvre la base personnelle.

use comicrust_tauri::reglages;
use serde::{Deserialize, Serialize};
use std::path::Path;

const FICHIER: &str = "bibliotheque.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Bibliotheque {
    Personnelle,
    Commune,
}

#[derive(Serialize, Deserialize)]
struct Contenu {
    /// `None` : la base commune qu'il utilisait a été retirée, le compte doit choisir de nouveau.
    source: Option<Bibliotheque>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choix {
    /// Personnelle, choisie ou d'origine ; vrai si elle est configurée.
    Personnelle(bool),
    Commune,
    AFaire,
}

pub fn lire(profil: &Path) -> Choix {
    let contenu: Option<Contenu> =
        std::fs::read(profil.join(FICHIER)).ok().and_then(|o| serde_json::from_slice(&o).ok());
    match contenu {
        Some(Contenu { source: Some(Bibliotheque::Commune) }) => Choix::Commune,
        Some(Contenu { source: None }) => Choix::AFaire,
        // Absent (compte d'une version antérieure) ou illisible : la base personnelle, qui est sa donnée.
        _ => Choix::Personnelle(reglages::lire(profil).is_ok_and(|r| r.mode.is_some())),
    }
}

pub fn ecrire(profil: &Path, source: Option<Bibliotheque>) -> Result<(), String> {
    std::fs::create_dir_all(profil).map_err(|e| format!("profil inutilisable : {e}"))?;
    let texte = serde_json::to_vec(&Contenu { source }).map_err(|e| e.to_string())?;
    reglages::ecrire_atomique(&profil.join(FICHIER), &texte, None)
}
