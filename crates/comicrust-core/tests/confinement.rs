//! Mode confiné (serveur). Réglage du processus entier : un seul test, dans son propre binaire.
#![cfg(unix)]

use comicrust_core::scanner::{scan, ScanProgress};
use comicrust_core::{confinement, open_book};
use std::sync::atomic::AtomicBool;

#[test]
fn webcomic_et_liens_sortants_refuses_une_fois_confine() {
    let t = tempfile::tempdir().unwrap();
    let (bd, dehors) = (t.path().join("bd"), t.path().join("dehors"));
    std::fs::create_dir(&bd).unwrap();
    std::fs::create_dir(&dehors).unwrap();
    std::fs::write(dehors.join("secret.json"), "secret").unwrap();
    let xml = format!("<WebComic><Images><Image Url=\"file://{}/secret.json\"/></Images></WebComic>", dehors.display());
    for nom in ["bd/a.cbw", "bd/faux.cbz", "dehors/cible.cbw"] {
        std::fs::write(t.path().join(nom), &xml).unwrap();
    }
    std::os::unix::fs::symlink(dehors.join("cible.cbw"), bd.join("lien.cbw")).unwrap();
    let analyser =
        || scan(std::slice::from_ref(&bd), &[], &ScanProgress::default(), &AtomicBool::new(false), || "id".into());

    // Sans confinement (Windows, ligne de commande) : comportement inchangé.
    assert!(!confinement::actif());
    let mut ouvert = open_book(&bd.join("a.cbw")).unwrap();
    assert_eq!(ouvert.read_page(0).unwrap(), b"secret");
    assert_eq!(analyser().added.len(), 3);

    confinement::activer([bd.clone()]);
    for nom in ["a.cbw", "faux.cbz"] {
        assert!(open_book(&bd.join(nom)).is_err(), "{nom}");
    }
    let r = analyser();
    assert!(r.added.is_empty(), "{}", r.summary());
    assert_eq!(r.errors.len(), 3, "{:?}", r.errors);
    assert!(r.errors.iter().any(|(p, m)| p.ends_with("lien.cbw") && m.contains("lien ignoré")), "{:?}", r.errors);
    // Dossier surveillé remplacé par un lien vers l'extérieur.
    std::os::unix::fs::symlink(&dehors, t.path().join("faux-dossier")).unwrap();
    let r =
        scan(&[t.path().join("faux-dossier")], &[], &ScanProgress::default(), &AtomicBool::new(false), || "id".into());
    assert!(r.added.is_empty() && r.errors.len() == 1, "{:?}", r.errors);
}
