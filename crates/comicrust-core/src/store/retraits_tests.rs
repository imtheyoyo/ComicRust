use super::*;
use crate::confinement::Perimetre;
use crate::scanner::{Portee, ScanProgress};
use crate::store::{new_book_id, StoreConfig};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

fn cbz(chemin: &Path, pages: usize) {
    std::fs::create_dir_all(chemin.parent().unwrap()).unwrap();
    let mut z = zip::ZipWriter::new(std::fs::File::create(chemin).unwrap());
    for i in 0..pages {
        z.start_file(format!("{i}.jpg"), zip::write::SimpleFileOptions::default()).unwrap();
    }
    z.finish().unwrap();
}

struct Essai {
    store: Store,
    dossier: PathBuf,
    maintenant: i64,
    _t: tempfile::TempDir,
}

impl Essai {
    /// Analyse automatique, comme celle du serveur.
    fn analyser(&mut self) -> ScanReport {
        let livres = self.store.load(None).unwrap().books;
        let retires = self.store.retraits_valables(&livres).unwrap();
        let tout = Perimetre::illimite();
        let portee = Portee { perimetre: &tout, masques: &[], retires: &retires, automatique: true, fils: 1 };
        let (p, c) = (ScanProgress::default(), AtomicBool::new(false));
        let dossiers = [self.dossier.clone()];
        let r = self.store.scan_into_dans(portee, &dossiers, &livres, &p, &c, new_book_id).unwrap().0;
        self.store.suivre_retraits(&retires, &r, self.maintenant).unwrap();
        r
    }

    fn noms(&mut self) -> Vec<String> {
        let l = self.store.retraits().unwrap();
        l.iter().map(|r| r.fichier.rsplit(['/', '\\']).next().unwrap().to_string()).collect()
    }

    fn id(&mut self, nom: &str) -> String {
        let l = self.store.load(None).unwrap().books;
        l.into_iter().find(|b| b.file.as_deref().unwrap().ends_with(nom)).unwrap().id
    }

    fn retirer(&mut self, nom: &str) {
        let id = vec![self.id(nom)];
        assert_eq!(self.store.retirer(&id, &id).unwrap(), 1);
    }
}

fn essai() -> Essai {
    let t = tempfile::tempdir().unwrap();
    let dossier = t.path().join("bd");
    for i in 1..=8 {
        cbz(&dossier.join(format!("S/T{i}.cbz")), i);
    }
    let mut store = Store::open(&StoreConfig::Sqlite(t.path().join("comicrust.db"))).unwrap();
    store.set_folders(std::slice::from_ref(&dossier)).unwrap();
    let mut e = Essai { store, dossier, maintenant: 1_000_000, _t: t };
    assert_eq!(e.analyser().added.len(), 8);
    assert!(!existe(&mut e.store.conn).unwrap(), "table créée au premier retrait seulement");
    e
}

#[test]
fn fichier_retire_ignore_deplace_puis_oublie() {
    let mut e = essai();
    e.retirer("T1.cbz");
    let r = e.analyser();
    assert_eq!((r.added.len(), r.ignored.len()), (0, 1));
    assert_eq!(e.noms(), ["T1.cbz"]);

    // Rangé ailleurs : toujours retiré, les deux places sont suivies.
    std::fs::create_dir(e.dossier.join("R")).unwrap();
    std::fs::rename(e.dossier.join("S/T1.cbz"), e.dossier.join("R/T1.cbz")).unwrap();
    let r = e.analyser();
    assert_eq!((r.added.len(), r.ignored.len(), r.removed_moved.len()), (0, 1, 1));
    assert_eq!(e.noms(), ["T1.cbz", "T1.cbz"]);
    let r = e.analyser();
    assert_eq!((r.added.len(), r.ignored.len(), r.removed_moved.len()), (0, 1, 0), "place connue");
    // L'ancienne place est oubliée au bout d'un mois ; un autre fichier peut alors y arriver.
    e.maintenant += OUBLI_SECONDES;
    e.analyser();
    assert_eq!(e.noms(), ["T1.cbz"]);
    assert!(e.store.retraits().unwrap()[0].fichier.contains("R"));

    // Supprimé, puis remis avant un mois : toujours retiré. Après : oublié.
    let (ici, cote) = (e.dossier.join("R/T1.cbz"), e.dossier.with_extension("cote"));
    std::fs::rename(&ici, &cote).unwrap();
    e.analyser();
    e.maintenant += OUBLI_SECONDES - 1;
    e.analyser();
    std::fs::rename(&cote, &ici).unwrap();
    assert_eq!(e.analyser().added.len(), 0);
    assert_eq!(e.store.retraits().unwrap()[0].absent, None, "le délai repart");
    std::fs::rename(&ici, &cote).unwrap();
    e.analyser();
    e.maintenant += OUBLI_SECONDES;
    e.analyser();
    assert!(e.noms().is_empty());
    std::fs::rename(&cote, &ici).unwrap();
    assert_eq!(e.analyser().added.len(), 1);
}

/// Un disque absent ne prouve pas la suppression du fichier.
#[test]
fn disque_absent_ne_fait_rien_oublier() {
    let mut e = essai();
    e.retirer("T1.cbz");
    let cote = e.dossier.with_extension("cote");
    std::fs::rename(&e.dossier, &cote).unwrap();
    for vide in [false, true] {
        if vide {
            std::fs::create_dir(&e.dossier).unwrap();
        }
        assert!(e.analyser().removed_absent.is_empty());
        e.maintenant += OUBLI_SECONDES;
    }
    std::fs::remove_dir(&e.dossier).unwrap();
    std::fs::rename(&cote, &e.dossier).unwrap();
    assert_eq!(e.analyser().added.len(), 0);
}

/// Une fiche revenue par n'importe quel chemin (application antérieure comprise) prime sur la liste.
#[test]
fn fiche_revenue_retire_le_fichier_de_la_liste() {
    let mut e = essai();
    let id = e.id("T2.cbz");
    let fiche = e.store.get(std::slice::from_ref(&id)).unwrap();
    e.retirer("T2.cbz");
    e.store.upsert(&fiche).unwrap();
    assert_eq!(e.noms(), ["T2.cbz"], "écrite sans connaître la liste");
    let r = e.analyser();
    assert_eq!((r.added.len(), r.ignored.len()), (0, 0));
    assert!(e.noms().is_empty());

    e.retirer("T2.cbz");
    let f = fiche[0].file.clone().unwrap();
    e.store.oublier_retraits([f.as_str()]).unwrap();
    assert_eq!(e.analyser().added.len(), 1);
}
