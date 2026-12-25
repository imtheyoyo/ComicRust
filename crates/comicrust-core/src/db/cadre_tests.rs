//! Cadre d'une connexion : lecture seule imposée par le serveur MySQL, chemins convertis.

use super::*;
#[cfg(unix)]
use crate::chemins::{Correspondance, Correspondances, EtatChemin};

const A: &str = "aaaaaaaa-0000-0000-0000-000000000001";
const B: &str = "aaaaaaaa-0000-0000-0000-000000000002";
const C: &str = "aaaaaaaa-0000-0000-0000-000000000003";

fn fiche(id: &str, fichier: &str) -> String {
    format!(r#"<ComicBook Id="{id}" File="{fichier}"><Series>Série</Series><Missing>true</Missing></ComicBook>"#)
}

/// Base ComicRack neuve de trois livres. `None` : pas de serveur de test.
fn base_neuve() -> Option<(std::sync::MutexGuard<'static, ()>, DbConfig, Conn)> {
    let url = test_mysql_url("COMICRUST_TEST_MYSQL absent : test MySQL ignoré")?;
    let verrou = tests::mysql_lock();
    let cfg = DbConfig::from_connection_string(&url).unwrap();
    let mut conn = connect(&cfg).unwrap();
    for sql in [
        "DROP TABLE IF EXISTS comics, changes, myisam_test, neuve_test",
        "CREATE TABLE changes (id varchar(40) not null primary key, update_counter bigint default 0, delete_counter bigint default 0)",
        "CREATE TABLE comics (id varchar(40) not null primary key, update_counter bigint default 0, data mediumtext)",
        "INSERT INTO changes VALUES ('00000000-0000-0000-0000-000000000000', 3, 0)",
    ] {
        conn.query_drop(sql).unwrap();
    }
    for (id, f) in [(A, r"\\serveur\Partage\serie\A.cbz"), (B, r"\\SERVEUR\partage\Serie\parti.cbz"), (C, r"Y:\c.cbz")]
    {
        conn.exec_drop("INSERT INTO comics VALUES (?, 1, ?)", (id, fiche(id, f))).unwrap();
    }
    Some((verrou, cfg, conn))
}

/// Lignes de `comics`, puis de `changes`.
type Contenu = (Vec<(String, i64, String)>, Vec<(String, i64, i64)>);

fn tout(conn: &mut Conn) -> Contenu {
    (conn.query("SELECT * FROM comics ORDER BY id").unwrap(), conn.query("SELECT * FROM changes").unwrap())
}

fn seul(cfg: &DbConfig) -> DbConfig {
    cfg.clone().avec_cadre(Cadre { lecture_seule: true, ..Cadre::default() })
}

/// Chaque écriture est refusée par le serveur MySQL (erreur 1792), pas par le programme.
fn tout_refuse(conn: &mut Conn) {
    for sql in [
        "INSERT INTO comics VALUES ('x', 1, 'x')",
        "REPLACE INTO comics VALUES ('x', 1, 'x')",
        "UPDATE comics SET update_counter = 99",
        "UPDATE changes SET update_counter = 99",
        "DELETE FROM comics",
        "TRUNCATE TABLE comics",
        "CREATE TABLE neuve_test (id int)",
        "CREATE INDEX i_test ON comics (update_counter)",
        "ALTER TABLE comics ADD COLUMN neuve int",
        "DROP TABLE comics",
        "INSERT INTO myisam_test VALUES (1)",
    ] {
        match conn.query_drop(sql) {
            Err(mysql::Error::MySqlError(e)) => assert_eq!(e.code, 1792, "{sql} : {e}"),
            r => panic!("{sql} : {r:?}"),
        }
        // Aussi dans une transaction, comme le fait `update_books`.
        let mut tx = conn.start_transaction(mysql::TxOpts::default()).unwrap();
        assert!(tx.query_drop(sql).is_err(), "{sql}, dans une transaction");
        tx.rollback().unwrap();
    }
}

#[test]
fn lecture_seule_imposee_par_le_serveur() {
    let Some((_v, cfg, mut admin)) = base_neuve() else { return };
    admin.query_drop("CREATE TABLE myisam_test (id int) ENGINE=MyISAM").unwrap();
    let avant = tout(&mut admin);
    let ro = seul(&cfg);

    let mut conn = connect(&ro).unwrap();
    tout_refuse(&mut conn);
    // Session remise à zéro par le pilote.
    conn.reset().unwrap();
    tout_refuse(&mut conn);
    // Connexion coupée par le serveur, puis refaite.
    admin.query_drop(format!("KILL {}", conn.connection_id())).unwrap();
    assert!(conn.query_drop("SELECT 1").is_err());
    tout_refuse(&mut connect(&ro).unwrap());

    // Surveillance : coupée, elle se reconnecte, toujours en lecture seule.
    let db = ComicDatabase::load(&ro, None).unwrap();
    assert_eq!(db.len(), 3);
    let mut w = Watcher::new(ro.clone(), &db);
    assert!(w.poll().unwrap().is_none());
    tout_refuse(w.conn.as_mut().unwrap());
    let id = w.conn.as_ref().unwrap().connection_id();
    admin.query_drop(format!("KILL {id}")).unwrap();
    assert!(w.poll().is_err());
    assert!(w.poll().unwrap().is_none());
    assert_ne!(w.conn.as_ref().unwrap().connection_id(), id);
    tout_refuse(w.conn.as_mut().unwrap());
    w.liberer();
    assert!(w.full_check().unwrap().is_none());
    tout_refuse(w.conn.as_mut().unwrap());

    // Fonctions d'écriture : refus lisible ; base ComicRust : jamais créée.
    let ids = [A.to_string()];
    assert!(update_books(&ro, &[BookEdit::new(A).rating(2.0)]).unwrap_err().to_string().contains(LECTURE_SEULE));
    assert!(delete_books(&ro, &ids).unwrap_err().to_string().contains(LECTURE_SEULE));
    let tables = |c: &mut Conn| c.query::<String, _>("SHOW TABLES").unwrap();
    let noms = tables(&mut admin);
    if let Ok(mut s) = crate::store::Store::open(&crate::store::StoreConfig::MySql(ro.clone())) {
        assert!(s.set_folders(&["/bd".into()]).is_err());
    }
    // Examen : en lecture seule quel que soit le cadre.
    let e = examiner(&cfg).unwrap();
    assert!(!e.version.is_empty() && e.chemins.len() == 3);
    assert!(e.chemins.contains(&Some(r"\\serveur\Partage\serie\A.cbz".into())));
    assert_eq!((tout(&mut admin), tables(&mut admin)), (avant, noms), "base identique");

    // Sans ce cadre (application Windows), rien ne change.
    assert_eq!(update_books(&cfg, &[BookEdit::new(A).rating(2.0)]).unwrap().written.len(), 1);
    admin.query_drop("DROP TABLE myisam_test").unwrap();
}

#[test]
fn erreurs_sans_mot_de_passe() {
    const MDP: &str = "MotDePasseFictif42";
    let ferme = DbConfig {
        host: "127.0.0.1".into(),
        port: 1,
        user: "u".into(),
        password: MDP.into(),
        ..seul(&DbConfig::default())
    };
    let mut messages = vec![
        ComicDatabase::load(&ferme, None).unwrap_err().to_string(),
        examiner(&ferme).unwrap_err().to_string(),
        Watcher::new(ferme.clone(), &ComicDatabase::default()).poll().unwrap_err().to_string(),
        format!("{ferme:?}"),
        nettoyer(&ferme, Error::Database(format!("détail {MDP}"))).to_string(),
    ];
    assert!(messages[4].contains("***"));
    if let Some((_v, cfg, _)) = base_neuve() {
        // Refusé par le serveur ; et mot de passe égal à un nom que le serveur répète.
        messages.push(test_connection(&DbConfig { password: MDP.into(), ..cfg.clone() }).unwrap_err().to_string());
        let e = connect(&DbConfig { database: format!("absente_{MDP}"), password: MDP.into(), ..cfg });
        assert!(e.is_err());
    }
    for m in messages {
        assert!(!m.contains(MDP), "{m}");
    }
    let json = serde_json::to_string(&seul(&DbConfig::default())).unwrap();
    assert!(!json.contains("cadre") && !json.contains("lecture"), "réglages Windows inchangés : {json}");
}

#[test]
fn debut_de_fiche() {
    let f = |x: &str| super::fichier_de(x);
    assert_eq!(
        f(r#"<?xml version="1.0"?><ComicBook Id="1" File="\\S\p\a &amp; b.cbz"><Ser"#).as_deref(),
        Some(r"\\S\p\a & b.cbz")
    );
    assert_eq!(f(r#"<ComicBook Id="1"><Series File="x"/></ComicBook>"#), None);
    assert_eq!((f("<pas"), f("")), (None, None));
}

/// Chargement, sondage et écriture avec une table : la base garde ses chemins, la vue a ceux du conteneur.
#[cfg(unix)]
#[test]
fn chemins_convertis_au_chargement_au_sondage_et_a_l_ecriture() {
    let Some((_v, cfg, mut admin)) = base_neuve() else { return };
    let t = tempfile::tempdir().unwrap();
    let bd = t.path().canonicalize().unwrap().join("bd");
    let ici = |f: &str| bd.join(f).to_str().unwrap().to_string();
    std::fs::create_dir_all(bd.join("Serie")).unwrap();
    for f in ["Serie/a.cbz", "Serie/nouveau.cbz", "Serie/a:b.cbz"] {
        std::fs::write(bd.join(f), "x").unwrap();
    }
    let lignes = [Correspondance { base: r"\\SERVEUR\partage".into(), dossier: bd.clone() }];
    let table = Correspondances::enregistrees(&lignes).unwrap();
    let cadre = Cadre { lecture_seule: false, correspondances: Some(table.clone()), ..Cadre::default() };
    let cfg = cfg.avec_cadre(cadre);

    let mut db = ComicDatabase::load(&cfg, None).unwrap();
    let vue = |db: &ComicDatabase, id: &str| {
        let b = db.get(id).unwrap();
        (b.file.clone().unwrap(), b.missing, db.chemin(id).unwrap().etat)
    };
    assert_eq!(vue(&db, A), (ici("Serie/a.cbz"), None, EtatChemin::Present), "marque de ComicRack ignorée");
    assert_eq!(db.chemin(&A.to_uppercase()).unwrap().base, r"\\serveur\Partage\serie\A.cbz");
    assert_eq!(vue(&db, B), (ici("Serie/parti.cbz"), Some(true), EtatChemin::Absent));
    assert_eq!(vue(&db, C), (r"Y:\c.cbz".into(), None, EtatChemin::SansCorrespondance));

    // Modification faite dans ComicRack.
    let mut w = Watcher::new(cfg.clone(), &db);
    let nouvelle = fiche(C, r"\\SERVEUR\partage\serie\NOUVEAU.cbz");
    admin.exec_drop("UPDATE comics SET data = ?, update_counter = 4 WHERE id = ?", (&nouvelle, C)).unwrap();
    admin.query_drop("UPDATE changes SET update_counter = 4").unwrap();
    db.apply(w.poll().unwrap().unwrap());
    assert_eq!(vue(&db, C), (ici("Serie/nouveau.cbz"), None, EtatChemin::Present));

    // Fiche modifiée : le texte du chemin est gardé, même si `File` est redonné.
    let lire = |admin: &mut Conn, id: &str| -> String {
        admin.exec_first("SELECT data FROM comics WHERE id = ?", (id,)).unwrap().unwrap()
    };
    let meme = Value::Text(ici("Serie/a.cbz"));
    let r = update_books(&cfg, &[BookEdit::new(A).rating(3.0).set("File", meme)]).unwrap();
    assert_eq!(r.written[0].book.file, Some(ici("Serie/a.cbz")));
    assert!(lire(&mut admin, A).contains(r#"File="\\serveur\Partage\serie\A.cbz""#));

    // Relocalisation, et nom impossible sous Windows : ce livre seul est refusé.
    let vers = |id: &str, f: &str| BookEdit::new(id).set("FilePath", Value::Text(ici(f)));
    let r = update_books(&cfg, &[vers(A, "Serie/a:b.cbz"), vers(B, "Serie/nouveau.cbz")]).unwrap();
    assert_eq!((r.failed.len(), r.written.len()), (1, 1));
    assert!(r.failed[0].0 == A && r.failed[0].1.contains("interdit sous Windows"), "{:?}", r.failed);
    assert!(lire(&mut admin, B).contains(r#"File="\\SERVEUR\partage\Serie\nouveau.cbz""#));
    db.apply_written(&r);
    assert_eq!(vue(&db, B), (ici("Serie/nouveau.cbz"), None, EtatChemin::Present));

    // Vérification des fichiers : sans la base.
    std::fs::remove_file(bd.join("Serie/a.cbz")).unwrap();
    assert!(db.revoir_chemins(&mut table.conversion()).is_empty(), "dossiers déjà lus");
    assert_eq!(db.revoir_chemins(&mut table.conversion_fraiche()), [A]);
    assert_eq!(
        vue(&db, A),
        (ici("Serie/A.cbz"), Some(true), EtatChemin::Absent),
        "plus de nom réel : celui de la base"
    );

    db.masquer(|b| !b.id.eq_ignore_ascii_case(A));
    assert!(db.chemin(A).is_none() && db.chemin(B).is_some());
    db.remove(&[B.to_string()]);
    assert!(db.chemin(B).is_none());
}
