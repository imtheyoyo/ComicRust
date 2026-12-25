//! Déplacements de fichiers en cours : de quoi remettre d'accord un fichier et sa fiche après une coupure.
//!
//! Déplacer un livre, c'est déplacer son fichier **puis** écrire sa fiche (l'inverse pour une annulation). Un arrêt brutal
//! entre les deux laisse une fiche qui désigne un fichier absent, alors qu'il est à côté. Chaque déplacement est donc
//! noté avant, dans [`FICHIER`] (dossier de données du compte), et rayé une fois fichier et fiche d'accord. À l'ouverture
//! suivante de la bibliothèque, ce qui reste est repris ([`Biblio::reprendre_deplacements`]) : **la fiche fait foi**, le
//! fichier va où elle le dit. Aucune fiche n'est écrite, aucun fichier n'est remplacé.
//!
//! Tout se fait sous la garde d'édition ([`Biblio::prendre_edition`]) : un seul écrivain à la fois.

use crate::biblio::Biblio;
use comicrust_core::edit::files::{meme_contenu, move_file, normalize_rename, provisoire};
use comicrust_core::edit::{rename_or_move, EditTarget, MoveReport};
use comicrust_core::library::LibraryBook;
use comicrust_core::Error;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Absent en temps normal.
pub const FICHIER: &str = "deplacements-en-cours.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct EnCours {
    livre: String,
    de: PathBuf,
    vers: PathBuf,
}

fn lire(data: &Path) -> Vec<EnCours> {
    let chemin = data.join(FICHIER);
    match std::fs::read(&chemin) {
        Ok(o) => serde_json::from_slice(&o).unwrap_or_else(|e| {
            eprintln!("{} illisible : {e}", chemin.display());
            Vec::new()
        }),
        Err(_) => Vec::new(),
    }
}

/// Un journal impossible à écrire n'empêche pas l'opération : elle est seulement moins protégée d'une coupure.
fn ecrire(data: &Path, l: &[EnCours]) {
    let chemin = data.join(FICHIER);
    let r = if l.is_empty() {
        match std::fs::remove_file(&chemin) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    } else {
        serde_json::to_vec_pretty(l).map_err(std::io::Error::other).and_then(|o| {
            std::fs::create_dir_all(data).and_then(|()| comicrust_core::atomic::ecrire_atomique(&chemin, &o))
        })
    };
    if let Err(e) = r {
        eprintln!("{} : {e}", chemin.display());
    }
}

/// Déplacement noté. Reste noté si [`Suivi::fini`] n'est pas appelé.
#[must_use = "un déplacement dont la fin n'est pas notée sera repris à la prochaine ouverture"]
pub(crate) struct Suivi {
    data: PathBuf,
    note: EnCours,
}

impl Suivi {
    pub fn noter(data: &Path, livre: &str, de: &Path, vers: &Path) -> Self {
        let note = EnCours { livre: livre.to_string(), de: de.to_path_buf(), vers: vers.to_path_buf() };
        let mut l = lire(data);
        l.push(note.clone());
        ecrire(data, &l);
        Suivi { data: data.to_path_buf(), note }
    }

    /// Fichier et fiche sont d'accord, à l'ancienne place ou à la nouvelle.
    pub fn fini(self) {
        let mut l = lire(&self.data);
        l.retain(|n| *n != self.note);
        ecrire(&self.data, &l);
    }
}

/// [`rename_or_move`], noté le temps de l'opération.
pub(crate) fn deplacer(
    data: &Path,
    cible: EditTarget<'_>,
    livre: &LibraryBook,
    vers: &Path,
) -> Result<MoveReport, Error> {
    let de = PathBuf::from(livre.file.as_deref().unwrap_or_default());
    // Chemin que `rename_or_move` prendra ; refusé, il ne déplacera rien.
    let vise =
        normalize_rename(&de.to_string_lossy(), &vers.to_string_lossy()).map_or(vers.to_path_buf(), PathBuf::from);
    let suivi = Suivi::noter(data, &livre.id, &de, &vise);
    let r = rename_or_move(cible, livre, vers);
    // Échec : le fichier est normalement revenu. Sinon, à reprendre à la prochaine ouverture.
    if r.is_ok() || de.exists() || !vise.exists() {
        suivi.fini();
    }
    r
}

/// Les deux écritures d'un même chemin : le dossier réel peut avoir une autre casse que celui de la fiche.
fn meme_chemin(a: &Path, b: &str) -> bool {
    a.to_str().is_some_and(|a| a == b || a.to_lowercase() == b.to_lowercase())
}

/// Met le fichier de `n` là où la fiche le dit. `Ok(None)` : rien à faire.
fn reprendre(n: &EnCours, fiche: &str) -> Result<Option<String>, String> {
    let (attendu, autre) = match (meme_chemin(&n.de, fiche), meme_chemin(&n.vers, fiche)) {
        (true, false) => (&n.de, &n.vers),
        (false, true) => (&n.vers, &n.de),
        // Fiche changée depuis (ou simple changement de casse) : elle ne parle plus de ce déplacement.
        _ => return Ok(None),
    };
    for c in [attendu, autre] {
        let _ = std::fs::remove_file(provisoire(c));
    }
    if attendu.is_file() {
        // Coupure entre la copie et la suppression de l'original (deux volumes) : une seule des deux suffit.
        let double = autre.is_file() && !comicrust_core::edit::files::meme_fichier(attendu, autre);
        if double && meme_contenu(attendu, autre).map_err(|e| e.to_string())? {
            std::fs::remove_file(autre).map_err(|e| format!("{} : {e}", autre.display()))?;
            return Ok(Some(format!("copie en double supprimée : {}", autre.display())));
        }
        return Ok(None);
    }
    if !autre.is_file() {
        return Err(format!("introuvable à {} comme à {}", attendu.display(), autre.display()));
    }
    move_file(autre, attendu).map_err(|e| e.to_string())?;
    Ok(Some(format!("fichier remis à {}", attendu.display())))
}

impl Biblio {
    /// Termine les déplacements qu'un arrêt brutal a coupés, d'après la bibliothèque qui vient d'être chargée. Ce qui ne
    /// peut pas l'être reste noté, et le journal le dit.
    pub(crate) fn reprendre_deplacements(&self) {
        if !self.data().join(FICHIER).exists() {
            return;
        }
        // Une opération en cours : c'est la sienne.
        let Ok(_garde) = self.prendre_edition() else { return };
        let mut restes = Vec::new();
        for n in lire(self.data()) {
            let Some(fiche) = self.livre(&n.livre).and_then(|b| b.file) else {
                restes.push(n); // autre bibliothèque, ou livre retiré
                continue;
            };
            match reprendre(&n, &fiche) {
                Ok(None) => {}
                Ok(Some(m)) => {
                    eprintln!("Déplacement interrompu par un arrêt, terminé : {m}");
                    self.etat_fichier(&n.livre);
                }
                Err(m) => {
                    eprintln!("Déplacement interrompu par un arrêt, à vérifier (livre {}) : {m}", n.livre);
                    restes.push(n);
                }
            }
        }
        ecrire(self.data(), &restes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_fiche_fait_foi() {
        let t = tempfile::tempdir().unwrap();
        let (de, vers) = (t.path().join("Un/a.cbz"), t.path().join("Deux/b.cbz"));
        for d in ["Un", "Deux"] {
            std::fs::create_dir(t.path().join(d)).unwrap();
        }
        let n = EnCours { livre: "x".into(), de: de.clone(), vers: vers.clone() };
        let vide = |a: bool, b: bool| {
            for (p, la) in [(&de, a), (&vers, b)] {
                let _ = std::fs::remove_file(p);
                if la {
                    std::fs::write(p, "contenu").unwrap();
                }
            }
        };
        let (fde, fvers) = (de.to_str().unwrap().to_uppercase(), vers.to_str().unwrap().to_string());
        // Coupé avant l'écriture de la fiche, puis après ; dans les deux sens.
        vide(false, true);
        assert!(reprendre(&n, &fde).unwrap().is_some());
        assert!(de.is_file() && !vers.exists());
        assert!(reprendre(&n, &fde).unwrap().is_none(), "déjà d'accord");
        assert!(reprendre(&n, &fvers).unwrap().is_some());
        assert!(!de.exists() && vers.is_file());
        // Copie entre deux volumes terminée, original pas encore supprimé.
        vide(true, true);
        std::fs::write(provisoire(&vers), "con").unwrap();
        assert!(reprendre(&n, &fde).unwrap().unwrap().contains("double"));
        assert!(de.is_file() && !vers.exists() && !provisoire(&vers).exists());
        // Deux fichiers différents, fiche qui parle d'ailleurs, plus rien : on ne touche à rien.
        vide(true, true);
        std::fs::write(&vers, "autre").unwrap();
        assert!(reprendre(&n, &fde).unwrap().is_none() && vers.is_file());
        assert!(reprendre(&n, "/ailleurs/c.cbz").unwrap().is_none() && vers.is_file() && de.is_file());
        vide(false, false);
        assert!(reprendre(&n, &fde).is_err());
    }

    #[test]
    fn journal_raye_a_la_fin() {
        let t = tempfile::tempdir().unwrap();
        let noter = |l: &str| Suivi::noter(t.path(), l, Path::new("/a"), Path::new("/b"));
        let (un, deux) = (noter("1"), noter("2"));
        un.fini();
        assert_eq!(lire(t.path()).iter().map(|n| n.livre.as_str()).collect::<Vec<_>>(), ["2"]);
        deux.fini();
        assert!(!t.path().join(FICHIER).exists());
    }
}
