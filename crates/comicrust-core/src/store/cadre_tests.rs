//! Base ComicRust commune : chemins en forme Windows, lecture seule. Seulement si `COMICRUST_TEST_MYSQL` est
//! définie ; chaque test a sa propre base.
#![cfg(unix)]

use std::path::Path;

use super::copie::tests::Jetable;
use super::copie::VerrouLong;
use super::tests::{full_book, same, simple};
use super::*;
use crate::chemins::{Correspondance, EtatChemin};
use crate::db::{Cadre, LECTURE_SEULE};
use crate::edit::{rename_or_move, EditTarget, FieldEdit, RestoreItem, RestoreScope};
use crate::lists_edit::ListRow;

const UN: &str = "aaaaaaaa-0000-0000-0000-000000000001";
const DEUX: &str = "aaaaaaaa-0000-0000-0000-000000000002";
const AUTRE: &str = "aaaaaaaa-0000-0000-0000-000000000003";
const PARTI: &str = "aaaaaaaa-0000-0000-0000-000000000004";

/// Textes de la base, écrits comme le ferait l'application Windows.
const TEXTES: [(&str, &str); 4] = [
    (UN, r"\\serveur\Partage\serie\UN.cbz"),
    (DEUX, r"\\192.168.1.9\partage\Série\deux.cbz"),
    (AUTRE, r"\\AUTRE\x\nouveau.cbz"),
    (PARTI, r"\\SERVEUR\partage\Serie\parti.cbz"),
];

struct Essai {
    base: Jetable,
    dir: tempfile::TempDir,
    /// Racine du partage dans le conteneur.
    bd: String,
    admin: StoreConfig,
    lecteur: StoreConfig,
    /// Application Windows : aucun cadre.
    windows: StoreConfig,
}

fn cbz(chemin: &str) {
    std::fs::create_dir_all(Path::new(chemin).parent().unwrap()).unwrap();
    let mut z = zip::ZipWriter::new(std::fs::File::create(chemin).unwrap());
    z.start_file("1.jpg", zip::write::SimpleFileOptions::default()).unwrap();
    std::io::Write::write_all(&mut z, chemin.as_bytes()).unwrap();
    z.finish().unwrap();
}

impl Essai {
    fn nouveau() -> Option<Self> {
        let base = Jetable::nouvelle()?;
        let dir = tempfile::tempdir().unwrap();
        let bd = dir.path().canonicalize().unwrap().join("bd");
        let texte = bd.to_str().unwrap().to_string();
        cbz(&format!("{texte}/Serie/un.cbz"));
        cbz(&format!("{texte}/Se\u{301}rie/deux.cbz"));
        let lignes = [r"\\SERVEUR\partage", r"\\192.168.1.9\partage"]
            .map(|b| Correspondance { base: b.into(), dossier: bd.clone() });
        let table = Correspondances::enregistrees(&lignes).unwrap();
        let cadre = |lecture_seule| Cadre { lecture_seule, correspondances: Some(table.clone()), ..Cadre::default() };
        let avec = |c| StoreConfig::MySql(base.0.clone().avec_cadre(c));
        let e = Essai {
            admin: avec(cadre(false)),
            lecteur: avec(cadre(true)),
            windows: StoreConfig::MySql(base.0.clone()),
            base,
            dir,
            bd: texte,
        };
        let mut w = Store::open(&e.windows).unwrap();
        let livres = TEXTES.map(|(id, f)| LibraryBook { file: Some(f.into()), missing: None, ..full_book(id) });
        w.upsert(&livres).unwrap();
        w.set_folders(&[r"\\serveur\PARTAGE", r"\\AUTRE\x"].map(PathBuf::from)).unwrap();
        Some(e)
    }

    /// Colonne `file` de la base.
    fn texte(&self, id: &str) -> String {
        cadre::textes(&mut self.base.conn(), &[id]).unwrap().remove(id).unwrap_or_default()
    }

    fn textes_intacts(&self) {
        for (id, f) in TEXTES {
            assert_eq!(self.texte(id), f);
        }
    }

    fn ici(&self, suite: &str) -> String {
        format!("{}/{suite}", self.bd)
    }

    fn analyser(&self) -> (ScanReport, Vec<StoreWrite>) {
        let mut s = Store::open(&self.admin).unwrap();
        let connus = s.load(None).unwrap().books;
        let dossiers = s.folders().unwrap();
        s.scan_into(&dossiers, &connus, &ScanProgress::default(), &AtomicBool::new(false), new_book_id).unwrap()
    }

    fn tout(&self) -> String {
        let mut c = self.base.conn();
        ["comicrust_books", "comicrust_lists", "comicrust_folders", "comicrust_meta"]
            .map(|t| format!("{:?}", c.query(&format!("SELECT * FROM {t} ORDER BY 1"), &[]).unwrap()))
            .join("\n")
    }
}

#[test]
fn lecture_et_sondage() {
    let Some(e) = Essai::nouveau() else { return };
    let mut s = Store::open(&e.lecteur).unwrap();
    let db = s.load(None).unwrap();
    let attendus = [
        (UN, e.ici("Serie/un.cbz"), EtatChemin::Present),
        (DEUX, e.ici("Se\u{301}rie/deux.cbz"), EtatChemin::Present),
        (AUTRE, TEXTES[2].1.to_string(), EtatChemin::SansCorrespondance),
        (PARTI, e.ici("Serie/parti.cbz"), EtatChemin::Absent),
    ];
    for ((id, fichier, etat), (_, base)) in attendus.iter().zip(TEXTES) {
        let (b, c) = (db.get(id).unwrap(), db.chemin(id).unwrap());
        assert_eq!((b.file.as_ref().unwrap(), c.etat, c.base.as_str()), (fichier, *etat, base));
        assert_eq!(b.missing, None, "marque de la base gardée");
        assert_eq!(s.get(&[id.to_string()]).unwrap()[0].file.as_ref(), Some(fichier));
    }
    assert_eq!((db.len(), db.rows.len(), db.counters), (4, 4, s.counters().unwrap()));
    assert_eq!(s.folders().unwrap(), [PathBuf::from(&e.bd)]);
    assert_eq!(s.dossiers_sans_correspondance().unwrap(), [r"\\AUTRE\x"]);

    // Ajout fait sous Windows, vu par le sondage, connexion libérée entre-temps.
    let mut veille = StoreWatcher::new(e.lecteur.clone(), &db);
    assert!(veille.poll().unwrap().is_none());
    veille.liberer();
    let b = LibraryBook { file: Some(r"\\SERVEUR\PARTAGE\SERIE\un.cbz".into()), ..simple(9) };
    Store::open(&e.windows).unwrap().upsert(std::slice::from_ref(&b)).unwrap();
    let ch = veille.poll().unwrap().unwrap();
    assert_eq!(ch.updated[0].file, Some(e.ici("Serie/un.cbz")));
    assert_eq!(ch.chemins[&b.id].etat, EtatChemin::Present);

    // Sans cadre : rien n'est converti.
    let w = Store::open(&e.windows).unwrap().load(None).unwrap();
    assert!(w.get(UN).unwrap().file.as_deref() == Some(TEXTES[0].1) && w.chemin(UN).is_none());
}

/// Test 19 du contrat : l'analyse depuis le conteneur reconnaît les livres ajoutés sous Windows.
#[test]
fn analyse_sans_doublon() {
    let Some(e) = Essai::nouveau() else { return };
    // Même nom que le livre sans correspondance : pas un déplacement de celui-ci.
    cbz(&e.ici("Neuf/nouveau.cbz"));
    let taille = std::fs::metadata(e.ici("Neuf/nouveau.cbz")).unwrap().len();
    e.base.conn().batch(&format!("UPDATE {BOOKS} SET file_size = {taille} WHERE id = '{AUTRE}'")).unwrap();
    cbz(&e.ici("Neuf/quoi ?.cbz"));
    let (r, w) = e.analyser();
    assert_eq!((r.added.len(), r.moved.len()), (2, 0), "{}", r.summary());
    assert_eq!(r.missing, [PARTI]);
    e.textes_intacts();
    let refus: Vec<&RefusChemin> = w.iter().flat_map(|w| &w.refuses).collect();
    assert!(refus.len() == 1 && refus[0].motif.contains("interdit sous Windows"), "{refus:?}");
    assert!(r.errors.iter().any(|(f, m)| f.ends_with("quoi ?.cbz") && m.contains("non enregistré")));
    let neuf = r.added.iter().find(|b| b.file == Some(e.ici("Neuf/nouveau.cbz"))).unwrap();
    assert_eq!(e.texte(&neuf.id), r"\\SERVEUR\partage\Neuf\nouveau.cbz");
    let ecrits: Vec<_> = w.iter().flat_map(|w| &w.books).filter(|b| b.id == neuf.id).collect();
    assert_eq!(ecrits[0].file, neuf.file, "fiches rendues en forme du conteneur");
    assert_eq!(Store::open(&e.windows).unwrap().get(&[PARTI.into()]).unwrap()[0].missing, Some(true));

    // Relancée : rien de neuf. Le livre retrouvé ailleurs est déplacé, en forme de la base.
    std::fs::remove_file(e.ici("Neuf/quoi ?.cbz")).unwrap();
    let (r, _) = e.analyser();
    assert!(r.is_empty(), "{}", r.summary());
    std::fs::create_dir(e.ici("Ailleurs")).unwrap();
    std::fs::rename(e.ici("Serie/un.cbz"), e.ici("Ailleurs/un.cbz")).unwrap();
    let (r, _) = e.analyser();
    assert_eq!(r.moved, [UN]);
    assert_eq!(e.texte(UN), r"\\SERVEUR\partage\Ailleurs\un.cbz");
    assert_eq!(Store::open(&e.admin).unwrap().count().unwrap(), 5);

    // Analyse faite sur une copie périmée : le livre déplacé entre-temps sous Windows garde son chemin.
    let mut s = Store::open(&e.admin).unwrap();
    let vu: HashMap<String, String> = [(DEUX.to_string(), e.ici("Se\u{301}rie/deux.cbz"))].into();
    let rapport = ScanReport { missing: vec![DEUX.into()], ..Default::default() };
    e.base.conn().batch(&format!("UPDATE {BOOKS} SET file = 'Z:\\\\d.cbz' WHERE id = '{DEUX}'")).unwrap();
    assert!(s.apply_scan_seen(&rapport, Some(&vu)).unwrap().books.is_empty());
}

#[test]
fn fiches_modifiees_sans_toucher_au_chemin() {
    let Some(e) = Essai::nouveau() else { return };
    let mut s = Store::open(&e.admin).unwrap();
    let edition = FieldEdit::set(UN, "Title", "Neuf");
    let r = s.apply_edits(&[edition]).unwrap();
    assert_eq!(r.changed[0].file, Some(e.ici("Serie/un.cbz")));
    assert_eq!(r.before[0].0.file, Some(e.ici("Serie/un.cbz")));
    // Annulation avec la fiche rendue, dans les deux portées.
    let (avant, compteur) = r.before[0].clone();
    let item = |book, scope, counter| RestoreItem { book, scope, counter, mark_info_dirty: false };
    let r = s.restore_books(&[item(avant.clone(), RestoreScope::Full, compteur)]).unwrap();
    assert_eq!(r.written[0].title, avant.title);
    let c = r.store_counter.unwrap();
    s.restore_books(&[item(avant, RestoreScope::Reading, c)]).unwrap();
    // Fiches complètes relues puis réécrites, sans correspondance comprise.
    let livres = s.load(None).unwrap().books;
    s.upsert(&livres).unwrap();
    let mut frais = livres.iter().find(|b| b.id == DEUX).unwrap().clone();
    frais.page_count = Some(3);
    s.replace_file(DEUX, &frais).unwrap();
    e.textes_intacts();
    for b in Store::open(&e.windows).unwrap().load(None).unwrap().books.iter().filter(|b| b.id == PARTI) {
        same(b, &LibraryBook { file: Some(TEXTES[3].1.into()), missing: None, ..full_book(PARTI) });
    }

    // Chargé disque non monté (casse de la base), réécrit disque revenu : même texte.
    let loin = e.dir.path().join("loin");
    std::fs::rename(&e.bd, &loin).unwrap();
    std::fs::create_dir(&e.bd).unwrap();
    let table = Correspondances::enregistrees(&[Correspondance {
        base: r"\\SERVEUR\partage".into(),
        dossier: PathBuf::from(&e.bd),
    }]);
    let cadre = Cadre { lecture_seule: false, correspondances: Some(table.unwrap()), ..Cadre::default() };
    let mut s2 = Store::open(&StoreConfig::MySql(e.base.0.clone().avec_cadre(cadre))).unwrap();
    let db = s2.load(None).unwrap();
    assert_eq!(db.chemin(UN).unwrap().etat, EtatChemin::Inconnu);
    std::fs::remove_dir(&e.bd).unwrap();
    std::fs::rename(&loin, &e.bd).unwrap();
    s2.upsert(&[db.get(UN).unwrap().clone()]).unwrap();
    s2.upsert(&[db.get(DEUX).unwrap().clone()]).unwrap();
    e.textes_intacts();
}

#[test]
fn deplacements_et_dossiers() {
    let Some(e) = Essai::nouveau() else { return };
    let mut s = Store::open(&e.admin).unwrap();
    let un = s.get(&[UN.into()]).unwrap().remove(0);
    let vers = e.ici("Rangé/un.cbz");
    let r = rename_or_move(EditTarget::Store(&mut s), &un, Path::new(&vers)).unwrap();
    assert_eq!((r.book.file.as_ref(), e.texte(UN).as_str()), (Some(&vers), r"\\SERVEUR\partage\Rangé\un.cbz"));
    // Hors des correspondances : refusé avant de déplacer le fichier.
    let dehors = e.dir.path().canonicalize().unwrap().join("dehors/un.cbz");
    let m = rename_or_move(EditTarget::Store(&mut s), &r.book, &dehors).unwrap_err().to_string();
    assert!(m.contains("aucune correspondance"), "{m}");
    assert!(Path::new(&vers).exists() && !dehors.exists());
    let hors = LibraryBook { file: Some(dehors.to_string_lossy().into_owned()), ..simple(1) };
    assert!(s.upsert(&[simple(2), hors]).is_err());
    assert_eq!(s.count().unwrap(), 4, "rien n'est écrit");

    // Dossiers : textes gardés, le dossier invisible d'ici aussi.
    let bruts = |e: &Essai| Store::open(&e.windows).unwrap().folders().unwrap();
    let mut liste = s.folders().unwrap();
    liste.push(e.ici("Rangé").into());
    s.set_folders(&liste).unwrap();
    assert_eq!(bruts(&e), [r"\\AUTRE\x", r"\\SERVEUR\partage\Rangé", r"\\serveur\PARTAGE"].map(PathBuf::from));
    assert!(s.set_folders(&["/ailleurs".into()]).is_err());
    s.set_folders(&liste[1..]).unwrap();
    assert_eq!(bruts(&e), [r"\\AUTRE\x", r"\\SERVEUR\partage\Rangé"].map(PathBuf::from));
    assert!(s.import_comicrack(&ComicRackSource::default(), &ImportOptions::default(), None, None).is_err());
}

/// Compte non administrateur : refus lisible, et du serveur MySQL lui-même.
#[test]
fn lecture_seule() {
    let Some(e) = Essai::nouveau() else { return };
    let avant = e.tout();
    let mut s = Store::open(&e.lecteur).unwrap();
    assert!(s.lecture_seule());
    let b = s.load(None).unwrap().get(UN).unwrap().clone();
    let ids = [UN.to_string()];
    let ajout = ScanReport { added: vec![simple(1)], ..Default::default() };
    let (p, c) = (ScanProgress::default(), AtomicBool::new(false));
    let vers = PathBuf::from(e.ici("x.cbz"));
    let item = RestoreItem { book: b.clone(), scope: RestoreScope::Full, counter: 1, mark_info_dirty: false };
    let refus = [
        s.upsert(std::slice::from_ref(&b)).err(),
        s.apply_scan(&ajout).err(),
        s.scan_into(&[PathBuf::from(&e.bd)], &[], &p, &c, new_book_id).err(),
        s.set_comic_info_written(&ids).err(),
        s.replace_file(UN, &b).err(),
        s.delete(&ids).err(),
        s.set_progress(UN, 1, 1, "2026-12-24T00:00:00Z").err(),
        s.set_folders(&[]).err(),
        s.apply_edits(&[FieldEdit::set(UN, "Title", "x")]).err(),
        s.restore_books(&[item]).err(),
        s.save_list_rows(&[], 0).err(),
        rename_or_move(EditTarget::Store(&mut s), &b, &vers).err(),
    ];
    for (i, r) in refus.into_iter().enumerate() {
        assert!(r.as_ref().is_some_and(|m| m.to_string().contains(LECTURE_SEULE)), "{i} : {r:?}");
    }
    assert!(s.conn.batch(&format!("DELETE FROM {BOOKS}")).unwrap_err().to_string().contains("1792"));
    assert_eq!(e.tout(), avant);
    assert!(Path::new(&e.ici("Serie/un.cbz")).exists());
    // Base vide ou ancienne : jamais mise à niveau par ce compte.
    e.base.conn().batch(&format!("ALTER TABLE {BOOKS} DROP COLUMN new_pages")).unwrap();
    let m = Store::open(&e.lecteur).err().unwrap().to_string();
    assert!(m.contains("par un administrateur"), "{m}");
}

/// Listes modifiées des deux côtés, analyses concurrentes, verrou rendu après une coupure.
#[test]
fn concurrence() {
    let Some(e) = Essai::nouveau() else { return };
    let (mut a, mut w) = (Store::open(&e.admin).unwrap(), Store::open(&e.windows).unwrap());
    let vu = a.list_rows().unwrap();
    let liste = ListRow {
        id: UN.into(),
        parent: None,
        position: 0,
        name: "L".into(),
        kind: "ComicIdListItem".into(),
        xml: "<Item/>".into(),
    };
    w.save_list_rows(std::slice::from_ref(&liste), vu.counter).unwrap();
    assert!(matches!(a.save_list_rows(&[], vu.counter), Err(Error::Conflict(_))));
    assert_eq!(a.list_rows().unwrap().rows, [liste]);

    let StoreConfig::MySql(cfg) = &e.admin else { unreachable!() };
    let mut verrou = VerrouLong::prendre(cfg).unwrap().unwrap();
    assert!(VerrouLong::prendre(cfg).unwrap().is_none());
    let mut c = e.base.conn();
    let sql = "SELECT id FROM information_schema.processlist WHERE db = ? AND id <> CONNECTION_ID()";
    for l in c.query(sql, &[Val::Text(cfg.database.clone())]).unwrap() {
        let _ = c.batch(&format!("KILL {}", l[0].as_i64().unwrap()));
    }
    assert!(!verrou.tenu());
    let repris = (0..50).find_map(|_| {
        std::thread::sleep(std::time::Duration::from_millis(20));
        VerrouLong::prendre(cfg).unwrap()
    });
    assert!(repris.is_some());
}

/// Table vide : base en forme du conteneur.
#[test]
fn table_vide() {
    let Some(e) = Essai::nouveau() else { return };
    let cadre = Cadre {
        lecture_seule: false,
        correspondances: Some(Correspondances::enregistrees(&[]).unwrap()),
        ..Cadre::default()
    };
    let mut s = Store::open(&StoreConfig::MySql(e.base.0.clone().avec_cadre(cadre))).unwrap();
    let b = LibraryBook { file: Some(e.ici("Serie/un.cbz")), ..simple(1) };
    s.upsert(std::slice::from_ref(&b)).unwrap();
    assert_eq!(Some(e.texte(&b.id)), b.file);
    assert_eq!(s.load(None).unwrap().chemin(&b.id).unwrap().etat, EtatChemin::Present);
    s.set_folders(&[e.bd.clone().into()]).unwrap();
    assert_eq!(s.folders().unwrap(), [PathBuf::from(&e.bd)]);
}

/// Mesure (`-- --ignored --nocapture`) : 20 000 livres dans 2 000 dossiers.
#[test]
#[ignore = "mesure de durée"]
fn chrono_vingt_mille() {
    let Some(e) = Essai::nouveau() else { return };
    let mut livres = Vec::new();
    for d in 0..2000 {
        for i in 0..10 {
            cbz(&e.ici(&format!("S{d}/{i}.cbz")));
            let file = Some(format!(r"\\serveur\PARTAGE\s{d}\{i}.CBZ"));
            livres.push(LibraryBook { file, ..simple(100_000 + d * 10 + i) });
        }
    }
    Store::open(&e.windows).unwrap().upsert(&livres).unwrap();
    for (nom, cfg) in [("sans cadre", &e.windows), ("avec table", &e.admin), ("avec table, dossiers connus", &e.admin)]
    {
        let mut s = Store::open(cfg).unwrap();
        let t = Instant::now();
        assert_eq!(s.load(None).unwrap().len(), 20_004);
        eprintln!("chargement {nom} : {:.2?}", t.elapsed());
    }
    let t = Instant::now();
    let (r, _) = e.analyser();
    eprintln!("analyse, livres connus : {:.2?} ({})", t.elapsed(), r.summary());
    assert!(r.added.is_empty());
    e.base.conn().batch(&format!("DELETE FROM {BOOKS} WHERE id LIKE 'bbbb%'")).unwrap();
    let t = Instant::now();
    let (r, _) = e.analyser();
    eprintln!("première analyse, 20 000 ajouts : {:.2?}", t.elapsed());
    assert_eq!(r.added.len(), 20_000);
    assert_eq!(Store::open(&e.admin).unwrap().count().unwrap(), 20_004);
}
