//! Suppression, après confirmation, des dossiers laissés vides par les renommages d'un script
//! (v1.0.13, Library Organizer en mode « Déplacer »).
//!
//! Un script ne peut ni déplacer ni supprimer pendant son exécution : il *propose* une liste
//! de dossiers candidats (`comicrust.remove_empty_dirs_after_apply`). Après « Appliquer »,
//! l'hôte :
//!
//! 1. recalcule lesquels sont **réellement vides** ([`verifier`]) : aucun fichier, aucun
//!    sous-dossier, hors les autres candidats eux-mêmes vides (un parent dont le seul contenu
//!    est un candidat vide devient vide à son tour) ; un `Thumbs.db` suffit à garder le dossier ;
//! 2. demande confirmation à l'utilisateur ;
//! 3. ne fait que des `rmdir` ([`supprimer`]) : jamais de suppression récursive, jamais de
//!    fichier supprimé ; un dossier qui n'est plus vide au moment de la suppression est gardé.
//!
//! Garde-fous : chemin absolu, sans `..`, jamais une racine (lecteur, partage réseau sans
//! dossier), jamais un lien symbolique ni une jonction.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

/// Chemin normalisé (composants seuls, sans `.` ni séparateur final) ; `None` s'il est
/// refusé : relatif, contenant `..`, ou sans dossier (racine d'un lecteur, d'un partage).
fn normaliser(brut: &str) -> Option<PathBuf> {
    let p = Path::new(brut.trim());
    if !p.is_absolute() {
        return None;
    }
    let mut out = PathBuf::new();
    let mut noms = 0usize;
    for c in p.components() {
        match c {
            Component::ParentDir => return None,
            Component::CurDir => {}
            Component::Normal(_) => {
                noms += 1;
                out.push(c);
            }
            other => out.push(other),
        }
    }
    (noms > 0).then_some(out)
}

/// Clé de comparaison : insensible à la casse sous Windows.
fn cle(p: &Path) -> String {
    let t = p.to_string_lossy().into_owned();
    if cfg!(windows) {
        t.to_lowercase()
    } else {
        t
    }
}

fn est_vrai_dossier(p: &Path) -> bool {
    std::fs::symlink_metadata(p).map(|m| m.is_dir() && !m.file_type().is_symlink()).unwrap_or(false)
}

/// Dossiers candidats réellement vides, **du plus profond au moins profond** (ordre de
/// suppression). Les candidats refusés, absents ou non vides sont ignorés.
pub fn verifier(candidats: &[String]) -> Vec<PathBuf> {
    let mut vus = HashSet::new();
    let mut liste: Vec<PathBuf> =
        candidats.iter().filter_map(|c| normaliser(c)).filter(|p| vus.insert(cle(p))).collect();
    liste.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    let mut vides: Vec<PathBuf> = Vec::new();
    let mut cles_vides: HashSet<String> = HashSet::new();
    for d in liste {
        if !est_vrai_dossier(&d) {
            continue;
        }
        let Ok(entrees) = std::fs::read_dir(&d) else { continue };
        let mut vide = true;
        for e in entrees {
            match e {
                Ok(e) if cles_vides.contains(&cle(&d.join(e.file_name()))) => {}
                _ => {
                    vide = false;
                    break;
                }
            }
        }
        if vide {
            cles_vides.insert(cle(&d));
            vides.push(d);
        }
    }
    vides
}

/// Bilan d'une suppression.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Suppression {
    pub supprimes: Vec<PathBuf>,
    /// Dossiers gardés : chemin et motif (ex. plus vide, accès refusé).
    pub gardes: Vec<(PathBuf, String)>,
}

/// Supprime ces dossiers (du plus profond au moins profond) avec `remove_dir` uniquement :
/// l'appel échoue sur un dossier qui n'est pas vide, donc aucun fichier n'est jamais supprimé.
/// Les chemins sont revérifiés (absolus, hors racine, ni lien ni fichier).
pub fn supprimer(dossiers: &[PathBuf]) -> Suppression {
    let mut ordre: Vec<PathBuf> = dossiers.iter().filter_map(|d| normaliser(&d.to_string_lossy())).collect();
    ordre.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    let mut r = Suppression::default();
    for d in ordre {
        if !est_vrai_dossier(&d) {
            r.gardes.push((d, "dossier introuvable ou lien : rien à supprimer".into()));
            continue;
        }
        match std::fs::remove_dir(&d) {
            Ok(()) => r.supprimes.push(d),
            Err(e) => r.gardes.push((d, format!("dossier conservé : {e}"))),
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn s(p: &Path) -> String {
        p.to_string_lossy().into_owned()
    }

    /// Bout en bout sur dossiers temporaires : vide supprimé, parent devenu vide supprimé,
    /// dossier avec `Thumbs.db` gardé (et son contenu intact), racine et relatifs refusés.
    #[test]
    fn verifier_puis_supprimer_sans_toucher_aux_fichiers() {
        let t = tempfile::tempdir().unwrap();
        let base = t.path().join("BD");
        let vide = base.join("Serie A").join("Tome 1");
        let parent_vide = base.join("Serie A");
        let avec_thumbs = base.join("Serie B");
        let avec_fichier = base.join("Serie C").join("Sous");
        for d in [&vide, &avec_thumbs, &avec_fichier] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(avec_thumbs.join("Thumbs.db"), b"x").unwrap();
        fs::write(avec_fichier.join("a.cbz"), b"x").unwrap();
        let candidats = vec![
            s(&parent_vide),
            s(&vide),
            s(&avec_thumbs),
            s(&avec_fichier),
            s(&base.join("Serie C")),
            s(&base.join("absent")),
            "relatif/dossier".into(),
            s(&base.join("Serie A").join("..").join("Serie B")),
            s(&vide), // doublon
            if cfg!(windows) { "C:\\".into() } else { "/".into() },
        ];
        let vides = verifier(&candidats);
        assert_eq!(vides, vec![vide.clone(), parent_vide.clone()], "enfant d'abord, puis parent devenu vide");
        let r = supprimer(&vides);
        assert_eq!(r.supprimes, vides);
        assert!(r.gardes.is_empty());
        assert!(!vide.exists() && !parent_vide.exists());
        assert!(avec_thumbs.join("Thumbs.db").is_file(), "aucun fichier supprimé");
        assert!(avec_fichier.join("a.cbz").is_file());
        assert!(base.is_dir(), "le dossier de base n'est jamais touché");
    }

    /// Un dossier qui reçoit un fichier entre la vérification et la suppression est gardé.
    #[test]
    fn dossier_plus_vide_au_moment_de_supprimer_est_garde() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("a");
        fs::create_dir(&d).unwrap();
        let vides = verifier(&[s(&d)]);
        assert_eq!(vides, vec![d.clone()]);
        fs::write(d.join("nouveau.txt"), b"x").unwrap();
        let r = supprimer(&vides);
        assert!(r.supprimes.is_empty());
        assert_eq!(r.gardes.len(), 1);
        assert!(d.join("nouveau.txt").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn lien_symbolique_jamais_supprime() {
        let t = tempfile::tempdir().unwrap();
        let cible = t.path().join("cible");
        let lien = t.path().join("lien");
        fs::create_dir(&cible).unwrap();
        std::os::unix::fs::symlink(&cible, &lien).unwrap();
        assert!(verifier(&[s(&lien)]).is_empty());
        let r = supprimer(std::slice::from_ref(&lien));
        assert!(r.supprimes.is_empty() && lien.exists());
    }
}
