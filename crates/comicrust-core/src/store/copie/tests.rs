//! Tests de la copie. SQLite dans un dossier temporaire ; MySQL seulement si `COMICRUST_TEST_MYSQL` est
//! définie, chaque test dans sa propre base, supprimée à la fin.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::AtomicUsize;

use super::super::tests::{full_book, simple};
use super::super::{Store, SQLITE_FILE_NAME};
use super::*;
#[cfg(unix)]
use crate::chemins::Correspondance;
use crate::db::Cadre;
use crate::library::LibraryBook;
use crate::lists_edit::ListRow;

thread_local! {
    /// Points de passage avant la coupure simulée.
    static COUPURE: Cell<Option<usize>> = const { Cell::new(None) };
}

pub(super) fn point() -> Result<(), Error> {
    COUPURE.with(|c| match c.get() {
        Some(0) => {
            c.set(None);
            Err(Error::Database("coupure simulée".into()))
        }
        n => {
            c.set(n.map(|n| n - 1));
            Ok(())
        }
    })
}

/// Exécute `f`, coupé au passage n° `n`. Vrai : la coupure a eu lieu.
fn couper<T>(n: usize, f: impl FnOnce() -> Result<T, ErreurCopie>) -> bool {
    COUPURE.set(Some(n));
    let r = f();
    let coupe = COUPURE.take().is_none();
    if coupe {
        assert!(matches!(&r, Err(ErreurCopie::Base(m)) if m.contains("coupure simulée")), "{:?}", r.err());
    } else if let Err(e) = r {
        panic!("sans coupure : {e}");
    }
    coupe
}

/// Base MySQL jetable.
pub(in crate::store) struct Jetable(pub DbConfig);

impl Jetable {
    pub fn nouvelle() -> Option<Self> {
        static N: AtomicUsize = AtomicUsize::new(0);
        let url = crate::db::tests::test_mysql_url("COMICRUST_TEST_MYSQL absent : test MySQL ignoré")?;
        let mut cfg = DbConfig::from_connection_string(&url).unwrap();
        let nom = format!("comicrust_test_copie_{}_{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst));
        Conn::open_mysql(&cfg).unwrap().batch(&format!("CREATE DATABASE {nom} CHARACTER SET utf8mb4")).unwrap();
        cfg.database = nom;
        Some(Self(cfg))
    }

    pub fn conn(&self) -> Conn {
        Conn::open_mysql(&self.0).unwrap()
    }

    fn cfg(&self) -> StoreConfig {
        StoreConfig::MySql(self.0.clone())
    }

    fn vider(&self) {
        let nom = &self.0.database;
        self.conn().batch(&format!("DROP DATABASE {nom}")).unwrap();
        let ailleurs = DbConfig { database: "information_schema".into(), ..self.0.clone() };
        Conn::open_mysql(&ailleurs).unwrap().batch(&format!("CREATE DATABASE {nom} CHARACTER SET utf8mb4")).unwrap();
    }
}

impl Drop for Jetable {
    fn drop(&mut self) {
        let _ = Conn::open_mysql(&self.0).and_then(|mut c| c.batch(&format!("DROP DATABASE {}", self.0.database)));
    }
}

fn demande(source: Source, cible: Cible) -> Demande {
    Demande {
        id: "m1".into(),
        source,
        cible,
        si_non_vide: SiNonVide::Refuser,
        avancement: Avancement::Avec,
        chemins: Chemins::TelsQuels,
        listes: true,
        dossiers: true,
    }
}

fn mener(d: &Demande) -> Rapport {
    let r = copier(d, &Suivi::default()).unwrap();
    assert!(r.reussie, "{r:#?}");
    r
}

/// Toutes les lignes des tables d'une base, telles quelles. Sans la marque de fin de migration.
fn tout(cfg: &StoreConfig) -> BTreeMap<String, Vec<Ligne>> {
    let mut conn = match cfg {
        StoreConfig::MySql(c) => Conn::open_mysql(c).unwrap(),
        c => sqlite_lecture(&c.sqlite_path().unwrap().unwrap()).unwrap(),
    };
    let colonnes = schema::column_list();
    let retires = if retraits::existe(&mut conn).unwrap() {
        format!("SELECT `path`, `file_size`, `absent` FROM {RETRAITS}")
    } else {
        "SELECT 1 WHERE 1 = 0".into()
    };
    [
        (RETRAITS, retires),
        (BOOKS, format!("SELECT {colonnes} FROM {BOOKS}")),
        (LISTS, format!("SELECT `id`, `parent`, `position`, `name`, `kind`, `xml` FROM {LISTS}")),
        (FOLDERS, format!("SELECT `path` FROM {FOLDERS}")),
        (META, format!("SELECT `key`, `value` FROM {META} WHERE `key` <> 'migration_terminee'")),
    ]
    .into_iter()
    .map(|(t, sql)| {
        let mut l = conn.query(&sql, &[]).unwrap();
        l.sort_by_cached_key(|l| format!("{l:?}"));
        (t.to_string(), l)
    })
    .collect()
}

fn liste(id: &str, parent: Option<&str>, position: i64, kind: &str, corps: &str) -> ListRow {
    ListRow {
        id: id.into(),
        parent: parent.map(str::to_string),
        position,
        name: format!("Liste {id} é 🦸"),
        kind: kind.into(),
        xml: format!(r#"<Item xsi:type="{kind}" Id="{id}" Name="Liste {id} é 🦸">{corps}</Item>"#),
    }
}

/// Livres aux valeurs pièges, listes imbriquées, dossiers qui ne diffèrent que par un accent.
fn remplir(cfg: &StoreConfig, nombre: usize) {
    let mut s = Store::open(cfg).unwrap();
    let mut livres = vec![full_book("30815F16-abb9-4c38-8c24-ecae11e25b1b")];
    let mut b = simple(900_001);
    b.title = Some(String::new());
    b.series = Some("  espaces  ".into());
    b.writer = Some("é\u{301} e\u{301} 𝄞 👨‍👩‍👧 \u{0} \\ ' \" % _ \r\n\t".into());
    b.notes = Some("🦸".repeat(100_000));
    b.tags = Some("x".repeat(65_535));
    b.community_rating = Some(0.1);
    b.rating = Some(0.0);
    b.opened = Some("0001-01-01T00:00:00".into());
    b.file_size = Some(i64::MAX as u64);
    b.year = Some(i32::MIN);
    livres.push(b);
    livres.push(LibraryBook { id: "sans-rien".into(), ..Default::default() });
    livres.extend((0..nombre).map(simple));
    s.upsert(&livres).unwrap();
    s.upsert(&[simple(3)]).unwrap();
    // Retiré de la bibliothèque, fichier laissé : la liste suit aussi.
    assert_eq!(s.retirer(&[simple(1).id], &[simple(1).id]).unwrap(), 1);
    let vide = "<Items></Items>";
    let listes = [
        liste("aaaaaaaa-0000-0000-0000-000000000001", None, 1, "ComicListItemFolder", vide),
        liste("aaaaaaaa-0000-0000-0000-000000000002", None, 0, "ComicLibraryListItem", ""),
        liste(
            "aaaaaaaa-0000-0000-0000-000000000003",
            Some("AAAAAAAA-0000-0000-0000-000000000001"),
            0,
            "ComicListItemFolder",
            vide,
        ),
        liste(
            "aaaaaaaa-0000-0000-0000-000000000004",
            Some("aaaaaaaa-0000-0000-0000-000000000003"),
            7,
            "ComicSmartListItem",
            r#"<Matchers><ComicBookMatcher xsi:type="ComicBookSeriesMatcher"><MatchValue>é &amp; 🦸</MatchValue></ComicBookMatcher></Matchers>"#,
        ),
        liste("aaaaaaaa-0000-0000-0000-000000000005", None, 1, "ComicIdListItem", &"<Books/>".repeat(20_000)),
    ];
    s.save_list_rows(&listes, 0).unwrap();
    s.set_folders(&["/bd/é", "/bd/e", "/bd/E", "/bd/e "].map(PathBuf::from)).unwrap();
}

fn fichier(dir: &Path, nom: &str) -> StoreConfig {
    StoreConfig::Sqlite(dir.join(nom).join(SQLITE_FILE_NAME))
}

fn chemin(cfg: &StoreConfig) -> PathBuf {
    cfg.sqlite_path().unwrap().unwrap()
}

fn conflit<T: std::fmt::Debug>(r: Result<T, ErreurCopie>, texte: &str) {
    match r {
        Err(ErreurCopie::Conflit(m)) => assert!(m.contains(texte), "{m}"),
        r => panic!("conflit attendu ({texte}) : {r:?}"),
    }
}

fn invalide<T: std::fmt::Debug>(r: Result<T, ErreurCopie>, texte: &str) {
    match r {
        Err(ErreurCopie::Invalide(m)) => assert!(m.contains(texte), "{m}"),
        r => panic!("refus attendu ({texte}) : {r:?}"),
    }
}

#[test]
fn aller_retour_identique() {
    let Some(base) = Jetable::nouvelle() else { return };
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (fichier(dir.path(), "a"), fichier(dir.path(), "b"));
    remplir(&a, 450);
    let (depart, octets) = (tout(&a), std::fs::read(chemin(&a)).unwrap());

    let aller = demande(Source::Comicrust(a.clone()), Cible::MySql(base.0.clone()));
    let r = mener(&aller);
    assert_eq!((r.nature, r.livres.source, r.livres.cible, r.livres.differents), (Nature::Copie, 452, 452, 0));
    assert_eq!((r.listes.cible, r.dossiers.cible, r.ajoutes), (5, 4, 452));
    // Refusée partout avant la bascule.
    let e = Store::open(&base.cfg()).err().unwrap();
    assert!(e.to_string().contains("inachevée"), "{e}");
    conflit(examiner_source(&Source::Comicrust(base.cfg())), "inachevée");
    let x = examiner_cible(&aller.cible).unwrap();
    assert_eq!((x.migration.as_deref(), x.verifiee, x.vide), (Some("m1"), true, false));
    let repere = format!("{:?}", tout(&base.cfg())[META]);
    assert!(!repere.contains(&base.0.password), "{repere}");
    basculer(&aller).unwrap();
    basculer(&aller).unwrap();
    assert_eq!(tout(&base.cfg()), depart);
    assert_eq!(std::fs::read(chemin(&a)).unwrap(), octets, "source intacte");

    let avant = tout(&base.cfg());
    let retour = demande(Source::Comicrust(base.cfg()), Cible::Fichier(chemin(&b)));
    mener(&retour);
    assert!(!chemin(&b).exists());
    basculer(&retour).unwrap();
    basculer(&retour).unwrap();
    assert_eq!(tout(&b), depart);
    assert_eq!(depart[RETRAITS].len(), 1);
    assert_eq!(tout(&base.cfg()), avant, "source MySQL intacte");
    assert_eq!(std::fs::read_dir(dir.path().join("b")).unwrap().count(), 1, "aucun fichier provisoire");
    assert_eq!(Store::open(&b).unwrap().count().unwrap(), 452);
}

/// Coupe à chaque passage, contrôle qu'aucune cible incomplète ne s'ouvre, puis reprend.
fn couper_partout(d: &Demande, attendu: &BTreeMap<String, Vec<Ligne>>, neuf: impl Fn(), base: &StoreConfig) -> usize {
    let mut n = 0;
    loop {
        neuf();
        let coupe = couper(n, || copier(d, &Suivi::default()));
        if coupe {
            // Fichier définitif absent, ou base MySQL refusée ou encore vide.
            if let Cible::Fichier(p) = &d.cible {
                assert!(!p.exists(), "passage {n}");
            } else if let Ok(mut s) = Store::open(base) {
                assert_eq!(s.count().unwrap(), 0, "passage {n}");
            }
            if !examiner_cible(&d.cible).unwrap().verifiee {
                conflit(basculer(d), "");
            }
            // Deuxième coupure pendant la reprise, puis reprise complète.
            couper(n, || copier(d, &Suivi::default()));
            mener(d);
        }
        for i in 0.. {
            if !couper(i, || basculer(d)) {
                break;
            }
            // Jamais de base à moitié valide, même coupé pendant la bascule.
            if let Ok(mut s) = Store::open_existing(base) {
                assert_eq!(s.count().unwrap(), attendu[BOOKS].len(), "bascule, passage {i}");
            }
        }
        assert_eq!(&tout(base)[BOOKS], &attendu[BOOKS], "passage {n}");
        assert_eq!(&tout(base)[LISTS], &attendu[LISTS], "passage {n}");
        assert_eq!(&tout(base)[FOLDERS], &attendu[FOLDERS], "passage {n}");
        if !coupe {
            return n;
        }
        n += 1;
    }
}

#[test]
fn coupure_a_chaque_etape_sqlite() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (fichier(dir.path(), "a"), fichier(dir.path(), "b"));
    remplir(&a, 450);
    let d = demande(Source::Comicrust(a.clone()), Cible::Fichier(chemin(&b)));
    let neuf = || drop(std::fs::remove_dir_all(dir.path().join("b")));
    let n = couper_partout(&d, &tout(&a), neuf, &b);
    assert!(n > 15, "{n} passages");
}

#[test]
fn coupure_a_chaque_etape_mysql() {
    let Some(base) = Jetable::nouvelle() else { return };
    let dir = tempfile::tempdir().unwrap();
    let a = fichier(dir.path(), "a");
    remplir(&a, 250);
    let d = demande(Source::Comicrust(a.clone()), Cible::MySql(base.0.clone()));
    let n = couper_partout(&d, &tout(&a), || base.vider(), &base.cfg());
    assert!(n > 12, "{n} passages");
}

/// Connexion réellement fermée par le serveur pendant la copie.
#[test]
fn connexion_perdue_puis_reprise() {
    let Some(base) = Jetable::nouvelle() else { return };
    let dir = tempfile::tempdir().unwrap();
    let a = fichier(dir.path(), "a");
    remplir(&a, 6000);
    let d = demande(Source::Comicrust(a.clone()), Cible::MySql(base.0.clone()));
    let suivi = Suivi::default();
    let ailleurs = DbConfig { database: "information_schema".into(), ..base.0.clone() };
    std::thread::scope(|s| {
        let copie = s.spawn(|| copier(&d, &suivi));
        while !(suivi.etape() == Etape::Copie && suivi.avancee().0 >= 400) {
            assert!(!copie.is_finished(), "copie finie trop tôt");
            std::thread::yield_now();
        }
        let mut c = Conn::open_mysql(&ailleurs).unwrap();
        let ids = c
            .query("SELECT id FROM information_schema.processlist WHERE db = ?", &[Val::Text(base.0.database.clone())])
            .unwrap();
        for l in ids {
            let _ = c.batch(&format!("KILL {}", l[0].as_i64().unwrap()));
        }
        let t = std::time::Instant::now();
        let r = copie.join().unwrap();
        eprintln!("coupure vue en {:.1?}", t.elapsed());
        assert!(matches!(r, Err(ErreurCopie::Base(_))), "{r:?}");
    });
    assert!(Store::open(&base.cfg()).is_err());
    let t = std::time::Instant::now();
    let r = mener(&d);
    eprintln!("reprise : {:.1?}", t.elapsed());
    assert!(r.ajoutes < r.livres.source, "les lots déjà écrits sont gardés : {r:?}");
    basculer(&d).unwrap();
    assert_eq!(tout(&base.cfg())[BOOKS], tout(&a)[BOOKS]);
}

#[test]
fn annulation_puis_effacement() {
    let Some(base) = Jetable::nouvelle() else { return };
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (fichier(dir.path(), "a"), fichier(dir.path(), "b"));
    remplir(&a, 450);
    // Table étrangère dans la même base : jamais touchée.
    base.conn().batch("CREATE TABLE comics (id varchar(40) primary key)").unwrap();
    base.conn().batch("INSERT INTO comics VALUES ('x')").unwrap();
    for cible in [Cible::MySql(base.0.clone()), Cible::Fichier(chemin(&b))] {
        let d = demande(Source::Comicrust(a.clone()), cible);
        let suivi = Suivi::default();
        suivi.annuler();
        assert_eq!(copier(&d, &suivi).unwrap_err(), ErreurCopie::Annulee);
        assert!(couper(8, || copier(&d, &Suivi::default())));
        conflit(effacer(&d.cible, "autre"), "rien n'est effacé");
        // Une autre migration ne prend pas la place ; la même avec d'autres options non plus.
        conflit(copier(&Demande { id: "m2".into(), ..d.clone() }, &Suivi::default()), "autre migration");
        conflit(copier(&Demande { listes: false, ..d.clone() }, &Suivi::default()), "autres options");
        if matches!(d.cible, Cible::MySql(_)) {
            assert!(couper(1, || effacer(&d.cible, "m1")));
            assert!(Store::open(&base.cfg()).is_err(), "à moitié effacée : refusée");
        }
        effacer(&d.cible, "m1").unwrap();
        effacer(&d.cible, "m1").unwrap();
        let x = examiner_cible(&d.cible).unwrap();
        assert!(x.vide && x.migration.is_none());
        mener(&Demande { id: "m2".into(), ..d.clone() });
        effacer(&d.cible, "m2").unwrap();
    }
    assert_eq!(base.conn().query("SELECT * FROM comics", &[]).unwrap().len(), 1);
    assert_eq!(std::fs::read_dir(dir.path().join("b")).unwrap().count(), 0);
}

#[test]
fn refus() {
    let Some(base) = Jetable::nouvelle() else { return };
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (fichier(dir.path(), "a"), fichier(dir.path(), "b"));
    remplir(&a, 5);
    remplir(&b, 2);
    let vers_b = demande(Source::Comicrust(a.clone()), Cible::Fichier(chemin(&b)));
    let suivi = Suivi::default();
    let avant = tout(&b);
    conflit(copier(&vers_b, &suivi), "pas vide");
    invalide(copier(&demande(Source::Comicrust(a.clone()), Cible::Fichier(chemin(&a))), &suivi), "même base");
    invalide(copier(&Demande { si_non_vide: SiNonVide::Fusionner, ..vers_b.clone() }, &suivi), "ComicRack");
    assert_eq!(tout(&b), avant);

    // Source modifiée entre la copie et la bascule : reprise nécessaire.
    let d = Demande { si_non_vide: SiNonVide::Remplacer, ..vers_b };
    mener(&d);
    Store::open(&a).unwrap().upsert(&[simple(77)]).unwrap();
    conflit(basculer(&d), "source a changé");
    let r = mener(&d);
    assert_eq!((r.ajoutes, r.mis_a_jour), (1, 0));
    // Base remplacée encore ouverte.
    let ouverte = Store::open(&b).unwrap();
    conflit(basculer(&d), "ouverte");
    drop(ouverte);
    let ancienne = basculer(&d).unwrap().unwrap();
    assert!(ancienne.file_name().unwrap().to_string_lossy().starts_with("comicrust.avant-"));
    assert_eq!(tout(&StoreConfig::Sqlite(ancienne)), avant);
    assert_eq!(tout(&b)[BOOKS], tout(&a)[BOOKS]);

    // MySQL : base occupée par une opération longue, source identique, cible non vide, lecture seule.
    let vers_mysql = demande(Source::Comicrust(a.clone()), Cible::MySql(base.0.clone()));
    let mut verrou = VerrouLong::prendre(&base.0).unwrap().unwrap();
    assert!(verrou.tenu() && VerrouLong::prendre(&base.0).unwrap().is_none());
    conflit(copier(&vers_mysql, &suivi), "déjà en cours");
    drop(verrou);
    mener(&vers_mysql);
    basculer(&vers_mysql).unwrap();
    // Même base sous un autre nom de serveur.
    let alias = DbConfig { host: "localhost".into(), ..base.0.clone() };
    let memes = demande(Source::Comicrust(base.cfg()), Cible::MySql(alias));
    invalide(copier(&memes, &suivi), "même base");
    conflit(copier(&Demande { id: "m3".into(), ..vers_mysql.clone() }, &suivi), "pas vide");
    let cadre = Cadre { lecture_seule: true, ..Cadre::default() };
    let seule = Cible::MySql(base.0.clone().avec_cadre(cadre));
    invalide(copier(&Demande { cible: seule, ..vers_mysql.clone() }, &suivi), "lecture seule");

    // Mot de passe refusé : jamais répété.
    let faux = DbConfig { password: "secret-reconnaissable".into(), ..base.0.clone() };
    let d = demande(Source::Comicrust(a), Cible::MySql(faux));
    let e = copier(&d, &suivi).unwrap_err();
    assert!(!format!("{e:?} {e} {d:?}").contains("secret-reconnaissable"));
}

/// La session de la source ne peut pas écrire, même si une requête le demandait.
#[test]
fn source_protegee() {
    let dir = tempfile::tempdir().unwrap();
    let a = fichier(dir.path(), "a");
    remplir(&a, 2);
    let mut conn = sqlite_lecture(&chemin(&a)).unwrap();
    assert!(conn.batch(&format!("DELETE FROM {BOOKS}")).is_err());
    assert!(sqlite_lecture(&dir.path().join("absente.db")).is_err());
    assert!(!dir.path().join("absente.db").exists());
    let Some(base) = Jetable::nouvelle() else { return };
    drop(Store::open(&base.cfg()).unwrap());
    let mut conn = mysql_lecture(&base.0).unwrap();
    source::figer(&mut conn).unwrap();
    for sql in [format!("DELETE FROM {BOOKS}"), format!("DROP TABLE {BOOKS}"), "CREATE TABLE x (i int)".into()] {
        assert!(conn.batch(&sql).unwrap_err().to_string().contains("1792"), "{sql}");
    }
}

/// Dossier où rien ne peut être écrit : la source se lit quand même. Sans effet si le test tourne en root.
#[cfg(unix)]
#[test]
fn source_sur_support_sans_ecriture() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let a = fichier(dir.path(), "a");
    remplir(&a, 2);
    let dossier = dir.path().join("a");
    let droits = |m| std::fs::set_permissions(&dossier, std::fs::Permissions::from_mode(m)).unwrap();
    droits(0o555);
    let root = std::fs::write(dossier.join("essai"), b"").is_ok();
    let r = examiner_source(&Source::Comicrust(a.clone()));
    droits(0o755);
    assert_eq!(r.unwrap().livres, 5);
    eprintln!("root : {root}, fichiers : {}", std::fs::read_dir(&dossier).unwrap().count());
}

/// Ce que MySQL ne peut pas garder tel quel bloque la bascule.
#[test]
fn valeurs_refusees_par_mysql() {
    let Some(base) = Jetable::nouvelle() else { return };
    let dir = tempfile::tempdir().unwrap();
    let a = fichier(dir.path(), "a");
    {
        let mut s = Store::open(&a).unwrap();
        let mut long = simple(1);
        long.title = Some("é".repeat(40_000));
        let id = |i: &str| LibraryBook { id: i.into(), ..Default::default() };
        // SQLite distingue ces identifiants, pas MySQL.
        s.upsert(&[long, id("livre-é"), id("livre-e"), simple(2)]).unwrap();
    }
    let d = demande(Source::Comicrust(a.clone()), Cible::MySql(base.0.clone()));
    for _ in 0..2 {
        let r = copier(&d, &Suivi::default()).unwrap();
        assert!(!r.reussie && r.livres.differents == 2 && r.livres.cible == 2, "{r:#?}");
        let tout = r.avertissements.join("\n");
        assert!(tout.contains("« title » trop long") && tout.contains("confondu"), "{tout}");
        conflit(basculer(&d), "pas vérifiée");
    }
    // Corrigée dans la source, la reprise aboutit.
    let mut s = Store::open(&a).unwrap();
    s.upsert(&[simple(1)]).unwrap();
    s.delete(&["livre-é".into()]).unwrap();
    drop(s);
    mener(&d);
    basculer(&d).unwrap();
    assert_eq!(tout(&base.cfg())[BOOKS].len(), 3);
}

/// Une cible modifiée après l'écriture est détectée par la vérification ou à la bascule.
#[test]
fn cible_alteree() {
    let Some(base) = Jetable::nouvelle() else { return };
    let dir = tempfile::tempdir().unwrap();
    let a = fichier(dir.path(), "a");
    remplir(&a, 5);
    let d = demande(Source::Comicrust(a.clone()), Cible::MySql(base.0.clone()));
    // Un déclencheur abîme les données pendant leur écriture.
    drop(Store::open(&base.cfg()).unwrap());
    let declencheur =
        format!("CREATE TRIGGER t BEFORE INSERT ON {BOOKS} FOR EACH ROW SET NEW.series = UPPER(NEW.series)");
    base.conn().batch(&declencheur).unwrap();
    let r = copier(&d, &Suivi::default()).unwrap();
    assert!(!r.reussie && r.livres.differents > 0);
    base.conn().batch("DROP TRIGGER t").unwrap();
    let r = mener(&d);
    assert!(r.mis_a_jour > 0 && r.ajoutes == 0, "{r:?}");
    base.conn().batch(&format!("DELETE FROM {BOOKS} WHERE id = 'sans-rien'")).unwrap();
    conflit(basculer(&d), "cible a changé");
    // Reprise ailleurs : l'ancien programme ne peut plus écrire.
    let vieux = Repere::lire(&mut base.conn()).unwrap().unwrap();
    mener(&d);
    assert!(matches!(vieux.ecriture(&mut base.conn(), |_| Ok(())), Err(Error::Conflict(_))));
}

#[test]
fn avancement_a_part() {
    let Some(base) = Jetable::nouvelle() else { return };
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (fichier(dir.path(), "a"), fichier(dir.path(), "b"));
    remplir(&a, 10);
    let d =
        Demande { avancement: Avancement::Sans, ..demande(Source::Comicrust(a.clone()), Cible::MySql(base.0.clone())) };
    assert_eq!(mener(&d).lectures, 2);
    basculer(&d).unwrap();
    let mut lectures = Vec::new();
    let prendre = |v: &mut Vec<LectureLivre>, s: &Source| {
        lire_avancement(s, |l| {
            v.extend_from_slice(l);
            Ok(())
        })
        .unwrap()
    };
    prendre(&mut lectures, &Source::Comicrust(base.cfg()));
    assert!(lectures.is_empty(), "rien dans la base commune");
    prendre(&mut lectures, &d.source);
    assert_eq!(lectures.len(), 2);

    let retour = Demande { source: Source::Comicrust(base.cfg()), cible: Cible::Fichier(chemin(&b)), ..d };
    conflit(ecrire_avancement(&chemin(&b), "m1", &lectures), "Aucune copie");
    mener(&retour);
    assert_eq!(ecrire_avancement(&chemin(&b), "m1", &lectures).unwrap(), 2);
    basculer(&retour).unwrap();
    assert_eq!(tout(&b)[BOOKS], tout(&a)[BOOKS]);
}

/// Base v0.7 (sans listes ni colonnes récentes) : copiée sans être mise à niveau.
#[test]
fn source_ancienne_et_types_inattendus() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (fichier(dir.path(), "a"), fichier(dir.path(), "b"));
    remplir(&a, 3);
    let c = rusqlite::Connection::open(chemin(&a)).unwrap();
    c.execute_batch(&format!(
        "DROP TABLE {LISTS}; ALTER TABLE {BOOKS} DROP COLUMN new_pages; ALTER TABLE {BOOKS} ADD COLUMN futur TEXT; \
         UPDATE {META} SET value = '2' WHERE key = 'schema_version'; \
         UPDATE {BOOKS} SET year = 'inconnue', checked = 'true' WHERE id = 'sans-rien'"
    ))
    .unwrap();
    drop(c);
    let octets = std::fs::read(chemin(&a)).unwrap();
    let d = demande(Source::Comicrust(a.clone()), Cible::Fichier(chemin(&b)));
    let r = mener(&d);
    let textes = r.avertissements.join("\n");
    assert!(textes.contains("futur") && textes.contains("1 valeurs illisibles"), "{textes}");
    basculer(&d).unwrap();
    let livre = Store::open(&b).unwrap().get(&["sans-rien".into()]).unwrap().remove(0);
    assert_eq!((livre.year, livre.checked), (None, Some(true)));
    assert_eq!(std::fs::read(chemin(&a)).unwrap(), octets);
    let c = rusqlite::Connection::open(chemin(&a)).unwrap();
    c.execute(&format!("UPDATE {META} SET value = '99' WHERE key = 'schema_version'"), []).unwrap();
    drop(c);
    invalide(examiner_source(&Source::Comicrust(a)), "plus récente");
}

// ---------------------------------------------------------------------------------------
// ComicRack
// ---------------------------------------------------------------------------------------

const CR1: &str = "cccccccc-0000-0000-0000-000000000001";
const CR2: &str = "cccccccc-0000-0000-0000-000000000002";
const CR3: &str = "cccccccc-0000-0000-0000-000000000003";

fn fiches() -> Vec<LibraryBook> {
    let livre = |id: &str, f: &str| LibraryBook { file: Some(f.into()), missing: Some(true), ..full_book(id) };
    vec![
        livre(CR1, r"\\serveur\Partage\serie\un.cbz"),
        livre(CR2, r"\\SERVEUR\partage\Série\parti 🦸.cbz"),
        livre(CR3, r"\\AUTRE\x\trois.cbz"),
    ]
}

fn comicdb(dir: &Path, livres: &[LibraryBook]) -> PathBuf {
    let books: String =
        livres.iter().map(|b| quick_xml::se::to_string_with_root("Book", b).unwrap()).collect::<Vec<_>>().join("\n  ");
    let id = |n: u8| format!("dddddddd-0000-0000-0000-00000000000{n}");
    let xml = format!(
        r#"<?xml version="1.0"?>
<ComicDatabase xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" Id="x">
 <Books>
  {books}
 </Books>
 <ComicLists>
  <Item xsi:type="ComicListItemFolder" Id="{}" Name="Dossier"><Items>
   <Item xsi:type="ComicIdListItem" Id="{}" Name="Lecture"><BookIds><guid>{CR2}</guid><guid>{CR3}</guid><guid>{CR1}</guid></BookIds></Item>
   <Item xsi:type="ComicSmartListItem" Id="{}" Name="Critères 🦸"><Matchers/></Item></Items></Item>
 </ComicLists>
 <WatchFolders><WatchFolder Folder="\\SERVEUR\partage" Watch="true"/><WatchFolder Folder="\\SERVEUR\partage\serie"/></WatchFolders>
</ComicDatabase>"#,
        id(1),
        id(2),
        id(3)
    );
    let p = dir.join("ComicDb.xml");
    std::fs::write(&p, format!("\u{feff}{xml}")).unwrap();
    p
}

#[cfg(unix)]
fn table(dir: &Path) -> (Correspondances, String) {
    let bd = dir.canonicalize().unwrap().join("bd");
    std::fs::create_dir_all(bd.join("Serie")).unwrap();
    std::fs::write(bd.join("Serie/Un.cbz"), b"x").unwrap();
    let t = Correspondances::enregistrees(&[Correspondance { base: r"\\SERVEUR\partage".into(), dossier: bd.clone() }]);
    (t.unwrap(), bd.to_string_lossy().into_owned())
}

/// Tables de ComicRack, à côté de celles de ComicRust.
#[cfg(unix)]
fn comics_mysql(base: &Jetable, livres: &[LibraryBook]) {
    let mut c = base.conn();
    for sql in [
        "CREATE TABLE changes (id varchar(40) primary key, update_counter bigint, delete_counter bigint)",
        "CREATE TABLE comics (id varchar(40) primary key, update_counter bigint, data mediumtext)",
        "INSERT INTO changes VALUES ('00000000-0000-0000-0000-000000000000', 3, 0)",
        "INSERT INTO comics VALUES ('zz-illisible', 1, '<ComicBook')",
    ] {
        c.batch(sql).unwrap();
    }
    for b in livres {
        let v = [Val::Text(b.id.clone()), Val::Text(b.to_record_xml().unwrap())];
        c.exec("INSERT INTO comics VALUES (?, 1, ?)", &v).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn import_comicrack() {
    let dir = tempfile::tempdir().unwrap();
    let (t, bd) = table(dir.path());
    let xml = comicdb(dir.path(), &fiches());
    let b = fichier(dir.path(), "b");
    let base = Jetable::nouvelle();
    let mut sources = vec![Source::Comicdb(xml.clone())];
    if let Some(base) = &base {
        comics_mysql(base, &fiches());
        sources.push(Source::ComicrackMysql { connexion: base.0.clone(), comicdb: Some(xml.clone()) });
    }
    for s in sources {
        let _ = std::fs::remove_dir_all(dir.path().join("b"));
        let d = Demande { chemins: Chemins::VersConteneur(t.clone()), ..demande(s, Cible::Fichier(chemin(&b))) };
        let r = mener(&d);
        assert_eq!((r.nature, r.ajoutes, r.sans_correspondance, r.lectures), (Nature::Import, 3, 1, 3));
        assert_eq!((r.listes.cible, r.dossiers.cible), (3, 2));
        assert_eq!(r.ecartes, usize::from(matches!(d.source, Source::ComicrackMysql { .. })));
        basculer(&d).unwrap();
        let mut store = Store::open(&b).unwrap();
        let livres = store.load(None).unwrap();
        let un = livres.get(CR1).unwrap();
        assert_eq!((un.file.as_deref(), un.missing), (Some(format!("{bd}/Serie/Un.cbz").as_str()), None));
        let deux = livres.get(CR2).unwrap();
        assert_eq!(
            (deux.file.as_deref(), deux.missing),
            (Some(format!("{bd}/Série/parti 🦸.cbz").as_str()), Some(true))
        );
        assert_eq!(livres.get(CR3).unwrap().file.as_deref(), Some(r"\\AUTRE\x\trois.cbz"));
        // Tout le reste est identique.
        for f in fiches() {
            let l = livres.get(&f.id).unwrap();
            let l = LibraryBook { file: f.file.clone(), missing: f.missing, ..l.clone() };
            super::super::tests::same(&l, &f);
        }
        assert_eq!(store.folders().unwrap(), [PathBuf::from(&bd), PathBuf::from(format!("{bd}/Serie"))]);
        assert_eq!(store.comic_lists().unwrap().len(), 1);
    }
    let Some(base) = base else { return };
    // Dans la même base MySQL que ComicRack, chemins gardés en UNC, avancement à part.
    let avant = base.conn().query("SELECT * FROM comics ORDER BY id", &[]).unwrap();
    let d = Demande {
        avancement: Avancement::Sans,
        ..demande(Source::ComicrackMysql { connexion: base.0.clone(), comicdb: None }, Cible::MySql(base.0.clone()))
    };
    let r = mener(&d);
    assert!(r.avertissements.iter().any(|a| a.contains("non fourni")));
    basculer(&d).unwrap();
    assert_eq!(base.conn().query("SELECT * FROM comics ORDER BY id", &[]).unwrap(), avant);
    let livres = Store::open(&base.cfg()).unwrap().load(None).unwrap();
    let un = livres.get(CR1).unwrap();
    assert_eq!((un.file.as_deref(), un.current_page), (Some(r"\\serveur\Partage\serie\un.cbz"), None));

    // Vers la forme de la base, puis retour.
    let dossiers = Demande {
        chemins: Chemins::VersBase(t),
        ..demande(Source::Comicrust(b.clone()), Cible::Fichier(chemin(&fichier(dir.path(), "c"))))
    };
    let r = mener(&dossiers);
    assert_eq!(r.sans_correspondance, 1);
    basculer(&dossiers).unwrap();
    let c = fichier(dir.path(), "c");
    let livres = Store::open(&c).unwrap().load(None).unwrap();
    assert_eq!(livres.get(CR1).unwrap().file.as_deref(), Some(r"\\SERVEUR\partage\Serie\Un.cbz"));
    let c = tout(&c);
    assert_eq!(
        c[FOLDERS],
        [vec![Val::Text(r"\\SERVEUR\partage".into())], vec![Val::Text(r"\\SERVEUR\partage\Serie".into())]]
    );
}

#[test]
fn comicdb_incorrect() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("x.xml");
    let suivi = Suivi::default();
    let d = demande(Source::Comicdb(p.clone()), Cible::Fichier(dir.path().join("b/x.db")));
    invalide(copier(&d, &suivi), "x.xml");
    let entier = std::fs::read_to_string(comicdb(dir.path(), &fiches())).unwrap();
    // Coupé pendant sa copie sur le NAS.
    for fin in [entier.len() / 3, entier.len() - 5] {
        let fin = (fin..).find(|i| entier.is_char_boundary(*i)).unwrap();
        std::fs::write(&p, &entier[..fin]).unwrap();
        invalide(copier(&d, &suivi), "illisible");
    }
    std::fs::write(&p, "<ComicDatabase><Books/></ComicDatabase>").unwrap();
    invalide(copier(&d, &suivi), "aucun livre");
    std::fs::write(&p, "<html></html>").unwrap();
    invalide(copier(&d, &suivi), "illisible");
    assert!(!dir.path().join("b").exists(), "rien n'est créé");
}

/// Base qui contient déjà : un livre de ComicRack (même identifiant), un autre au même fichier sous un autre
/// identifiant, et des livres à elle.
fn deja_remplie(cfg: &StoreConfig) {
    remplir(cfg, 4);
    let mut s = Store::open(cfg).unwrap();
    let vieux = LibraryBook { last_page_read: Some(99), title: Some("Ancien".into()), ..fiches().remove(0) };
    let autre = LibraryBook { id: GARDE.into(), file: fiches().remove(1).file, ..Default::default() };
    s.upsert(&[vieux, autre]).unwrap();
    // Listes à elle : une qui désigne le livre gardé, une de ComicRack corrigée depuis.
    let mut listes = s.list_rows().unwrap();
    listes.rows.push(liste("aaaaaaaa-0000-0000-0000-000000000006", None, 9, "ComicIdListItem", &ids(&[GARDE, CR1])));
    listes.rows.push(liste(CRITERES, None, 10, "ComicIdListItem", "corrigée"));
    s.save_list_rows(&listes.rows, listes.counter).unwrap();
}

/// Livre de la base au même fichier que [`CR2`], jamais lu.
const GARDE: &str = "eeeeeeee-0000-0000-0000-000000000001";
const CRITERES: &str = "dddddddd-0000-0000-0000-000000000003";

fn ids(l: &[&str]) -> String {
    format!("<BookIds>{}</BookIds>", l.iter().map(|i| format!("<guid>{i}</guid>")).collect::<String>())
}

type Lignes = BTreeMap<String, Vec<Ligne>>;

/// Tout ce qui était dans la base y est encore, à l'identique (compteurs et avancement repris à part).
fn rien_perdu(avant: &Lignes, apres: &Lignes, repris: Option<&str>) {
    let sans_compteur =
        |l: &Ligne| l.iter().enumerate().filter(|(i, _)| *i != 1).map(|(_, v)| v.clone()).collect::<Vec<_>>();
    for l in &avant[BOOKS] {
        if repris != Some(identifiant(l).as_str()) {
            assert!(apres[BOOKS].iter().any(|a| sans_compteur(a) == sans_compteur(l)), "{}", identifiant(l));
        }
    }
    assert!(avant[LISTS].iter().all(|l| apres[LISTS].contains(l)), "listes intactes, parent et rang compris");
    assert!(avant[FOLDERS].iter().all(|l| apres[FOLDERS].contains(l)));
}

fn verifier_fusion(cfg: &StoreConfig) {
    let mut s = Store::open(cfg).unwrap();
    let l = s.load(None).unwrap();
    assert_eq!(l.len(), 6 + 3);
    let un = l.get(CR1).unwrap();
    assert_eq!((un.title.as_deref(), un.last_page_read), (Some("Ancien"), Some(99)), "fiche corrigée gardée");
    // Même fichier sous un autre identifiant : le livre d'ici reste, jamais lu il prend l'avancement.
    assert!(l.get(CR2).is_none() && l.get(CR3).is_some());
    let garde = l.get(GARDE).unwrap();
    assert_eq!((garde.title.as_deref(), garde.last_page_read), (None, fiches()[1].last_page_read));
    let rows = s.list_rows().unwrap().rows;
    assert_eq!(rows.len(), 7 + 2);
    let xml = |id: &str| rows.iter().find(|r| r.id == id).unwrap().xml.clone();
    assert!(xml("dddddddd-0000-0000-0000-000000000002").contains(&ids(&[GARDE, CR3, CR1])), "désigne le livre gardé");
    assert!(xml(CRITERES).contains("corrigée"));
    assert_eq!(s.folders().unwrap().len(), 4 + 2);
}

#[test]
fn fusion_dans_une_copie() {
    let dir = tempfile::tempdir().unwrap();
    let b = fichier(dir.path(), "b");
    let xml = comicdb(dir.path(), &fiches());
    let d = Demande { si_non_vide: SiNonVide::Fusionner, ..demande(Source::Comicdb(xml), Cible::Fichier(chemin(&b))) };
    let mut n = 0;
    loop {
        let _ = std::fs::remove_dir_all(dir.path().join("b"));
        deja_remplie(&b);
        let avant = tout(&b);
        let coupe = couper(n, || copier(&d, &Suivi::default()));
        assert_eq!(tout(&b), avant, "base d'origine intacte, passage {n}");
        let r = mener(&d);
        assert_eq!((r.nature, r.a_basculer), (Nature::Fusion, true));
        if !coupe {
            break;
        }
        for i in 0.. {
            if !couper(i, || basculer(&d)) {
                break;
            }
            Store::open_existing(&b).unwrap();
        }
        verifier_fusion(&b);
        rien_perdu(&avant, &tout(&b), Some(GARDE));
        n += 1;
    }
    assert!(n > 6, "{n} passages");
    // Fiche changée dans ComicRack avant la bascule : la reprise prend la nouvelle.
    let mut neuves = fiches();
    neuves[2].title = Some("Titre récent".into());
    comicdb(dir.path(), &neuves);
    conflit(basculer(&d), "source a changé");
    let r = mener(&d);
    assert_eq!((r.ajoutes, r.conserves), (1, 2));
    let p = rapprocher(&d, true).unwrap();
    assert_eq!((p.ajoutes, p.conserves, p.ids[CR2].as_str(), p.ids[CR3].as_str()), (0, 3, GARDE, CR3));
    // Base personnelle modifiée depuis : bascule refusée, la reprise repart d'elle.
    Store::open(&b).unwrap().upsert(&[simple(50)]).unwrap();
    conflit(basculer(&d), "personnelle a changé");
    mener(&d);
    basculer(&d).unwrap();
    assert_eq!(Store::open(&b).unwrap().count().unwrap(), 10);
    assert_eq!(Store::open(&b).unwrap().get(&[CR3.into()]).unwrap()[0].title.as_deref(), Some("Titre récent"));
}

#[test]
fn fusion_sur_place() {
    let Some(base) = Jetable::nouvelle() else { return };
    let dir = tempfile::tempdir().unwrap();
    deja_remplie(&base.cfg());
    let source = Source::Comicdb(comicdb(dir.path(), &fiches()));
    let d = Demande { si_non_vide: SiNonVide::Fusionner, ..demande(source, Cible::MySql(base.0.clone())) };
    let avant = tout(&base.cfg());
    let p = rapprocher(&d, false).unwrap();
    assert_eq!((p.ajoutes, p.conserves), (1, 2));
    assert_eq!(tout(&base.cfg()), avant, "rapprochement sans écriture");
    let mut n = 0;
    while couper(n, || copier(&d, &Suivi::default())) {
        assert!(Store::open(&base.cfg()).unwrap().count().unwrap() >= 8, "utilisable pendant la fusion");
        n += 1;
    }
    verifier_fusion(&base.cfg());
    let r = mener(&d);
    assert_eq!((r.ajoutes, r.conserves, r.mis_a_jour, r.a_basculer), (0, 3, 0, false));
    verifier_fusion(&base.cfg());
    rien_perdu(&avant, &tout(&base.cfg()), Some(GARDE));
}

/// Pic de mémoire du processus, en Mio.
fn pic() -> u64 {
    let t = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let l = t.lines().find(|l| l.starts_with("VmHWM")).unwrap_or_default();
    l.split_whitespace().nth(1).and_then(|n| n.parse::<u64>().ok()).unwrap_or(0) / 1024
}

/// Mesure et contrôle à 20 000 livres (`-- --ignored --nocapture vingt_mille`).
#[test]
#[ignore = "mesure de durée"]
fn vingt_mille_livres() {
    let Some(base) = Jetable::nouvelle() else { return };
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (fichier(dir.path(), "a"), fichier(dir.path(), "b"));
    remplir(&a, 0);
    let mut s = Store::open(&a).unwrap();
    for lot in 0..100 {
        let livres: Vec<LibraryBook> = (0..200)
            .map(|i| {
                let mut l = full_book(&format!("bbbbbbbb-0000-0000-0000-{:012}", lot * 200 + i));
                l.file = Some(format!(r"\\SERVEUR\partage\Série {lot}\{i}.cbz"));
                l
            })
            .collect();
        s.upsert(&livres).unwrap();
    }
    drop(s);
    let depart = Contenu::lire(&mut sqlite_lecture(&chemin(&a)).unwrap()).unwrap();
    eprintln!(
        "base : {} livres, {} Mio, pic {} Mio",
        depart.livres,
        std::fs::metadata(chemin(&a)).unwrap().len() >> 20,
        pic()
    );
    let aller = demande(Source::Comicrust(a.clone()), Cible::MySql(base.0.clone()));
    let retour = demande(Source::Comicrust(base.cfg()), Cible::Fichier(chemin(&b)));
    for (nom, d) in [("SQLite vers MySQL", &aller), ("MySQL vers SQLite", &retour)] {
        for tour in ["copie", "reprise sans changement"] {
            let t = std::time::Instant::now();
            mener(d);
            eprintln!("{nom}, {tour} : {:.1?}, pic {} Mio", t.elapsed(), pic());
        }
        basculer(d).unwrap();
    }
    assert!(tout(&a) == tout(&b));
}
