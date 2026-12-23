//! Thèmes livrés servis depuis le programme (serveur web) : le dossier d'un compte ne contient que ses
//! thèmes importés, et un thème livré seulement s'il l'a modifié (son fichier passe alors avant).
//! Mêmes opérations que [`crate::themes`], qui recopie les thèmes livrés (application).

use crate::themes::{
    self, charger_brut, chemin_avant, decrire, exporter_charge, id_valide, normaliser, trier, ErreurTheme, ThemeCharge,
    ThemeInfo, THEMES_ANCIENS, THEMES_LIVRES,
};
use crate::themes_css::TAILLE_MAX_CSS;
use std::path::Path;

/// CSS du thème livré `id`.
fn livre(id: &str) -> Option<&'static str> {
    THEMES_LIVRES.iter().find(|(l, _)| *l == id).map(|(_, css)| *css)
}

/// Le texte est-il celui d'un thème livré non modifié (version actuelle ou ancienne) ?
fn est_copie_livree(id: &str, css: &str) -> bool {
    let n = normaliser(css);
    THEMES_LIVRES.iter().chain(THEMES_ANCIENS).any(|(l, c)| *l == id && normaliser(c) == n)
}

/// Thèmes du dossier et thèmes livrés, triés par nom affiché.
pub fn lister_themes(dossier: &Path) -> Result<Vec<ThemeInfo>, ErreurTheme> {
    let mut liste = match themes::lister_themes(dossier) {
        Err(ErreurTheme::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        autre => autre?,
    };
    for (id, css) in THEMES_LIVRES {
        if !liste.iter().any(|t| t.id == *id) {
            liste.push(decrire(id, Ok(css.to_string())));
        }
    }
    trier(&mut liste);
    Ok(liste)
}

/// Thème du dossier, sinon thème livré.
pub fn charger_theme(dossier: &Path, id: &str) -> Result<ThemeCharge, ErreurTheme> {
    match (themes::charger_theme(dossier, id), livre(id)) {
        (Err(ErreurTheme::Introuvable(_)), Some(css)) => charger_brut(css),
        (r, _) => r,
    }
}

/// Comme [`themes::exporter_theme`].
pub fn exporter_theme(dossier: &Path, id: &str) -> Result<String, ErreurTheme> {
    Ok(exporter_charge(id, charger_theme(dossier, id)?))
}

/// Revient aux thèmes livrés : un fichier modifié est renommé `<id>.css.avant`, une simple copie est
/// supprimée. Renvoie les thèmes qui étaient modifiés.
pub fn reinitialiser_themes_livres(dossier: &Path) -> Result<Vec<String>, ErreurTheme> {
    retirer_copies(dossier);
    let mut remis = Vec::new();
    for (id, _) in THEMES_LIVRES {
        let chemin = dossier.join(format!("{id}.css"));
        if chemin.is_file() {
            std::fs::rename(&chemin, chemin_avant(dossier, id))?;
            remis.push((*id).to_string());
        }
    }
    Ok(remis)
}

/// Supprime du dossier les copies **non modifiées** des thèmes livrés, puis le dossier s'il est vide.
/// Aucun lien symbolique n'est suivi. Renvoie le nombre de fichiers supprimés.
pub fn retirer_copies(dossier: &Path) -> usize {
    if !std::fs::symlink_metadata(dossier).is_ok_and(|m| m.is_dir()) {
        return 0;
    }
    let mut supprimes = 0;
    for (id, _) in THEMES_LIVRES {
        debug_assert!(id_valide(id));
        let chemin = dossier.join(format!("{id}.css"));
        let ordinaire =
            std::fs::symlink_metadata(&chemin).is_ok_and(|m| m.is_file() && m.len() <= TAILLE_MAX_CSS as u64);
        if ordinaire
            && std::fs::read_to_string(&chemin).is_ok_and(|css| est_copie_livree(id, &css))
            && std::fs::remove_file(&chemin).is_ok()
        {
            supprimes += 1;
        }
    }
    // Échoue si le dossier contient encore quelque chose : c'est voulu.
    let _ = std::fs::remove_dir(dossier);
    supprimes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn livres_sans_dossier_et_version_modifiee_prioritaire() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path().join("themes");
        assert_eq!(lister_themes(&d).unwrap().len(), THEMES_LIVRES.len());
        for (id, _) in THEMES_LIVRES {
            assert!(charger_theme(&d, id).unwrap().css.contains("--cr-fond"));
            assert!(exporter_theme(&d, id).unwrap().contains("--cr-fond"));
        }
        assert!(!d.exists(), "rien n'est copié");
        assert!(matches!(charger_theme(&d, "absent"), Err(ErreurTheme::Introuvable(_))));
        assert!(matches!(charger_theme(&d, "../x"), Err(ErreurTheme::IdInvalide(_))));

        std::fs::create_dir(&d).unwrap();
        std::fs::write(d.join("classique.css"), "/* @nom: Le mien */ :root{}").unwrap();
        let l = lister_themes(&d).unwrap();
        assert_eq!(l.len(), THEMES_LIVRES.len());
        assert!(l.iter().any(|t| t.id == "classique" && t.nom == "Le mien" && t.livre));
        assert_eq!(charger_theme(&d, "classique").unwrap().css, "/* @nom: Le mien */ :root{}");
        // Réinitialiser : la version modifiée est gardée de côté.
        assert_eq!(reinitialiser_themes_livres(&d).unwrap(), ["classique"]);
        assert!(d.join("classique.css.avant").exists() && !d.join("classique.css").exists());
        assert!(charger_theme(&d, "classique").unwrap().css.contains("--cr-fond"));
    }

    #[cfg(unix)]
    #[test]
    fn seules_les_copies_intactes_partent() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path().join("themes");
        themes::installer_themes_livres(&d).unwrap();
        // Ancienne version livrée, fins de ligne Windows : toujours une copie.
        let (ancien, css) = THEMES_ANCIENS[0];
        std::fs::write(d.join(format!("{ancien}.css")), css.replace('\n', "\r\n")).unwrap();
        assert_eq!(retirer_copies(&d), THEMES_LIVRES.len());
        assert!(!d.exists());

        themes::installer_themes_livres(&d).unwrap();
        let modifie = THEMES_LIVRES[0].1.replace("--cr-fond:", "--cr-fond: #123456; --cr-autre:");
        std::fs::write(d.join(format!("{}.css", THEMES_LIVRES[0].0)), &modifie).unwrap();
        std::fs::write(d.join("perso.css"), ":root{}").unwrap();
        // Un lien vers une copie intacte : ni suivi ni supprimé.
        let ailleurs = tmp.path().join("ailleurs.css");
        std::fs::rename(d.join(format!("{}.css", THEMES_LIVRES[1].0)), &ailleurs).unwrap();
        std::os::unix::fs::symlink(&ailleurs, d.join(format!("{}.css", THEMES_LIVRES[1].0))).unwrap();
        assert_eq!(retirer_copies(&d), 1);
        assert_eq!(std::fs::read_to_string(d.join(format!("{}.css", THEMES_LIVRES[0].0))).unwrap(), modifie);
        assert!(d.join("perso.css").exists() && ailleurs.exists());
        // Dossier qui est un lien : rien n'est touché.
        let lien = tmp.path().join("lien");
        themes::installer_themes_livres(&d).unwrap();
        std::os::unix::fs::symlink(&d, &lien).unwrap();
        assert_eq!(retirer_copies(&lien), 0);
    }
}
