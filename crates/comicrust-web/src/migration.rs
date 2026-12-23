//! Ménage des profils créés par la version 0.1.0, à chaque démarrage (sans effet une fois fait).
//!
//! Sont supprimés, et eux seuls : les couvertures propres au profil (maintenant communes), les copies
//! non modifiées des thèmes livrés (maintenant servis par le programme) et le dossier vide
//! `scripts-desactives`. Tout fichier inattendu est laissé, ainsi que le dossier qui le contient ;
//! aucun lien symbolique n'est suivi. Le reste (comptes, bases, réglages) garde le même format : la
//! version 0.1.0 relit ces données.

use comicrust_tauri::couvertures::{est_nom_cache, DOSSIER_COUVERTURES};
use comicrust_tauri::{portable, themes_integres};
use std::path::Path;

/// `chemin` est-il un vrai dossier (pas un lien) ?
fn vrai_dossier(chemin: &Path) -> bool {
    std::fs::symlink_metadata(chemin).is_ok_and(|m| m.is_dir())
}

fn retirer_couvertures(dossier: &Path) -> usize {
    if !vrai_dossier(dossier) {
        return 0;
    }
    let mut supprimes = 0;
    for e in std::fs::read_dir(dossier).into_iter().flatten().flatten() {
        let reconnu = e.file_type().is_ok_and(|t| t.is_file()) && e.file_name().to_str().is_some_and(est_nom_cache);
        if reconnu && std::fs::remove_file(e.path()).is_ok() {
            supprimes += 1;
        }
    }
    // Échoue s'il reste un fichier inconnu : c'est voulu.
    let _ = std::fs::remove_dir(dossier);
    supprimes
}

fn retirer_scripts(dossier: &Path) {
    if vrai_dossier(dossier) {
        // `remove_dir` ne supprime qu'un dossier vide, jamais un lien.
        let _ = std::fs::remove_dir(dossier.join("scripts"));
        let _ = std::fs::remove_dir(dossier);
    }
}

/// Nettoie tous les profils de `<data>/profils`. Renvoie le nombre de fichiers supprimés.
pub fn nettoyer_profils(data: &Path) -> usize {
    let profils = data.join("profils");
    if !vrai_dossier(&profils) {
        return 0;
    }
    let mut supprimes = 0;
    for e in std::fs::read_dir(&profils).into_iter().flatten().flatten() {
        let profil = e.path();
        if !vrai_dossier(&profil) {
            continue;
        }
        supprimes += retirer_couvertures(&profil.join(DOSSIER_COUVERTURES));
        supprimes += themes_integres::retirer_copies(&portable::dossier_themes(&profil));
        retirer_scripts(&profil.join("scripts-desactives"));
    }
    supprimes
}
