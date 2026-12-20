//! Écriture atomique d'un fichier de données (cache, avancement, journaux tronqués…).
//!
//! Principe : écrire dans un temporaire du **même dossier** (même volume, donc renommage
//! atomique), vider les données sur le disque (`sync_all`), puis renommer sur la cible. Un
//! plantage ou une coupure de courant laisse donc soit l'ancien fichier, soit le nouveau, jamais
//! un fichier tronqué. `std::fs::rename` remplace un fichier existant sur toutes les plateformes
//! (Windows : `MoveFileExW` avec `MOVEFILE_REPLACE_EXISTING`).

use std::io::Write;
use std::path::Path;

/// Écrit `octets` dans `chemin` de façon atomique. Le temporaire est supprimé en cas d'échec.
pub fn ecrire_atomique(chemin: &Path, octets: &[u8]) -> std::io::Result<()> {
    let nom = chemin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = chemin.with_file_name(format!(".{nom}.comicrust-tmp"));
    let ecrit = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(octets)?;
        // Données sur le disque avant le renommage : pas de fichier vide après une coupure.
        f.sync_all()
    })();
    let resultat = ecrit.and_then(|()| std::fs::rename(&tmp, chemin));
    if resultat.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    resultat
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cree_puis_remplace_sans_laisser_de_temporaire() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("donnees.json");
        ecrire_atomique(&p, b"un").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"un");
        // Remplacement d'un fichier existant (cas Windows compris).
        ecrire_atomique(&p, b"deux, plus long").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"deux, plus long");
        let noms: Vec<_> = std::fs::read_dir(d.path()).unwrap().flatten().collect();
        assert_eq!(noms.len(), 1, "aucun temporaire ne doit rester");
    }

    #[test]
    fn echec_garde_l_ancien_fichier_et_nettoie() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("donnees.json");
        std::fs::write(&p, b"ancien").unwrap();
        // Une cible qui est un dossier : le renommage échoue, l'ancien contenu d'à côté reste.
        let cible = d.path().join("dossier");
        std::fs::create_dir(&cible).unwrap();
        assert!(ecrire_atomique(&cible, b"x").is_err());
        assert_eq!(std::fs::read(&p).unwrap(), b"ancien");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 2, "temporaire nettoyé");
    }
}
