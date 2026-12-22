//! Bac à sable de chemins (`docs/docker/API.md`, section 8) : **tout** chemin reçu du réseau passe
//! par [`Bac::verifier`], qui rend le chemin canonique (liens symboliques résolus) à utiliser à la
//! place de la saisie.

use crate::Erreur;
use serde::Serialize;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

/// Usage voulu du chemin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Racines de bibliothèque et d'extraction.
    Lecture,
    /// Racine d'extraction seulement.
    Ecriture,
}

/// Racine déclarée par l'administrateur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Racine {
    pub chemin: String,
    pub ecriture: bool,
    pub libelle: String,
}

/// Ensemble des racines.
#[derive(Debug, Clone)]
pub struct Bac {
    /// (chemin configuré, écriture permise).
    racines: Vec<(PathBuf, bool)>,
}

/// Texte d'une saisie, nettoyé comme le font les commandes (espaces et guillemets).
pub fn nettoyer(saisie: &str) -> &str {
    saisie.trim().trim_matches('"').trim()
}

fn refus() -> Erreur {
    // Même texte que le fichier existe ou non : rien n'est révélé hors des racines.
    Erreur::refus("Chemin refusé : il n'est pas dans un dossier autorisé.")
}

impl Bac {
    /// `bibliotheques` en lecture seule, `extraction` en écriture. `data` (comptes et profils) ne
    /// doit recouper aucune racine.
    pub fn nouveau(bibliotheques: &[PathBuf], extraction: &Path, data: &Path) -> Result<Bac, String> {
        let racines: Vec<(PathBuf, bool)> = bibliotheques
            .iter()
            .map(|p| (p.clone(), false))
            .chain(std::iter::once((extraction.to_path_buf(), true)))
            .collect();
        let data = data.canonicalize().unwrap_or_else(|_| data.to_path_buf());
        for (r, _) in &racines {
            if !r.is_absolute() {
                return Err(format!("racine non absolue : {}", r.display()));
            }
            let c = r.canonicalize().unwrap_or_else(|_| r.clone());
            if c.starts_with(&data) || data.starts_with(&c) {
                return Err(format!(
                    "le dossier de données ({}) et la racine {} se recoupent : les séparer",
                    data.display(),
                    r.display()
                ));
            }
        }
        Ok(Bac { racines })
    }

    /// Racines canoniques présentes sur le disque.
    fn canoniques(&self) -> Vec<(PathBuf, bool)> {
        self.racines.iter().filter_map(|(p, e)| p.canonicalize().ok().map(|c| (c, *e))).collect()
    }

    /// Racines annoncées au front.
    pub fn racines(&self) -> Vec<Racine> {
        self.canoniques()
            .into_iter()
            .filter_map(|(c, ecriture)| {
                let chemin = c.to_str()?.to_string();
                let libelle = c.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| chemin.clone());
                Some(Racine { chemin, ecriture, libelle })
            })
            .collect()
    }

    /// La racine la plus précise contenant `canonique` autorise-t-elle `mode` ?
    fn autorise(&self, canonique: &Path, mode: Mode) -> bool {
        self.canoniques()
            .into_iter()
            .filter(|(r, _)| canonique.starts_with(r))
            // À profondeur égale (même dossier déclaré deux fois), la lecture seule l'emporte.
            .max_by_key(|(r, e)| (r.components().count(), !*e))
            .is_some_and(|(_, ecriture)| mode == Mode::Lecture || ecriture)
    }

    /// Vérifie une saisie et rend le chemin canonique. La cible peut ne pas exister (écriture, ou
    /// fichier absent que la commande signalera) : la partie existante est alors canonicalisée.
    pub fn verifier(&self, saisie: &str, mode: Mode) -> Result<PathBuf, Erreur> {
        let texte = nettoyer(saisie);
        let chemin = Path::new(texte);
        if texte.contains('\0') || !chemin.is_absolute() || chemin.components().any(|c| c == Component::ParentDir) {
            return Err(refus());
        }
        let canonique = resoudre(chemin).ok_or_else(refus)?;
        // La commande nettoie à nouveau la chaîne reçue : elle ne doit pas changer.
        if canonique.to_str().is_none_or(|s| nettoyer(s) != s) {
            return Err(refus());
        }
        if self.autorise(&canonique, mode) {
            Ok(canonique)
        } else {
            Err(refus())
        }
    }

    /// Comme [`Bac::verifier`], rend une chaîne (argument de commande).
    pub fn verifier_texte(&self, saisie: &str, mode: Mode) -> Result<String, Erreur> {
        self.verifier(saisie, mode)?.into_os_string().into_string().map_err(|_| refus())
    }

    /// Fichier d'un livre de la base (déjà enregistré, peut-être devenu un lien vers l'extérieur).
    /// Un dossier d'images est refusé s'il contient un lien sortant des racines.
    pub fn verifier_livre(&self, fichier: &str) -> Result<PathBuf, Erreur> {
        let c = self.verifier(fichier, Mode::Lecture)?;
        if c.is_dir() {
            self.verifier_contenu(&c)?;
        }
        Ok(c)
    }

    /// Refuse un dossier contenant (au premier niveau, comme le lecteur) un lien vers l'extérieur.
    pub fn verifier_contenu(&self, dossier: &Path) -> Result<(), Erreur> {
        let entrees = std::fs::read_dir(dossier).map_err(|_| refus())?;
        for e in entrees.flatten() {
            if e.file_type().is_ok_and(|t| t.is_symlink()) {
                let cible = e.path().canonicalize().map_err(|_| refus())?;
                if !self.autorise(&cible, Mode::Lecture) {
                    return Err(refus());
                }
            }
        }
        Ok(())
    }
}

/// Canonicalise la plus longue partie existante, puis ajoute le reste. `None` : lien cassé, accès
/// refusé ou élément qui n'est pas un dossier sur le trajet.
fn resoudre(chemin: &Path) -> Option<PathBuf> {
    let mut existant = chemin.to_path_buf();
    let mut reste = Vec::new();
    loop {
        match std::fs::symlink_metadata(&existant) {
            Ok(_) => break,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                reste.push(existant.file_name()?.to_os_string());
                if !existant.pop() {
                    return None;
                }
            }
            Err(_) => return None,
        }
    }
    let mut c = existant.canonicalize().ok()?;
    c.extend(reste.into_iter().rev());
    Some(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn decor() -> (tempfile::TempDir, Bac) {
        let t = tempfile::tempdir().unwrap();
        for d in ["bd", "extraction", "data", "dehors", "bd-voisin"] {
            std::fs::create_dir(t.path().join(d)).unwrap();
        }
        std::fs::write(t.path().join("dehors/secret.cbz"), "x").unwrap();
        std::fs::write(t.path().join("bd/a.cbz"), "x").unwrap();
        let bac = Bac::nouveau(&[t.path().join("bd")], &t.path().join("extraction"), &t.path().join("data")).unwrap();
        (t, bac)
    }

    #[test]
    fn modes_et_sorties() {
        let (t, bac) = decor();
        let p = |s: &str| format!("{}/{s}", t.path().display());
        assert!(bac.verifier(&p("bd/a.cbz"), Mode::Lecture).is_ok());
        assert!(bac.verifier(&p("bd/a.cbz"), Mode::Ecriture).is_err());
        assert!(bac.verifier(&p("extraction/neuf/sous"), Mode::Ecriture).is_ok());
        for mauvais in ["dehors/secret.cbz", "bd/../dehors/secret.cbz", "bd-voisin", "data", "dehors/absent"] {
            assert_eq!(bac.verifier(&p(mauvais), Mode::Lecture).unwrap_err().statut, 403, "{mauvais}");
        }
        assert!(bac.verifier("", Mode::Lecture).is_err());
        assert!(bac.verifier("bd/a.cbz", Mode::Lecture).is_err());
        assert!(bac.verifier("/etc/passwd", Mode::Lecture).is_err());
        assert!(bac.verifier(&format!("  \"{}\" ", p("dehors/secret.cbz")), Mode::Lecture).is_err());
    }

    #[test]
    fn liens_symboliques() {
        let (t, bac) = decor();
        let p = |s: &str| format!("{}/{s}", t.path().display());
        symlink(t.path().join("dehors"), t.path().join("bd/lien")).unwrap();
        symlink(t.path().join("dehors/absent"), t.path().join("extraction/casse")).unwrap();
        symlink(t.path().join("bd"), t.path().join("extraction/vers-bd")).unwrap();
        assert!(bac.verifier(&p("bd/lien/secret.cbz"), Mode::Lecture).is_err());
        assert!(bac.verifier(&p("bd/lien/nouveau"), Mode::Lecture).is_err());
        assert!(bac.verifier(&p("extraction/casse"), Mode::Ecriture).is_err());
        assert!(bac.verifier(&p("extraction/casse/x"), Mode::Ecriture).is_err());
        assert!(bac.verifier(&p("extraction/vers-bd/x"), Mode::Ecriture).is_err());
        assert!(bac.verifier_contenu(&t.path().join("bd")).is_err());
    }

    #[test]
    fn racines_qui_recoupent_les_donnees() {
        let t = tempfile::tempdir().unwrap();
        assert!(Bac::nouveau(&[t.path().into()], &t.path().join("e"), &t.path().join("data")).is_err());
    }
}
