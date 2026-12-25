//! Écriture stricte des fiches de ComicRack par le serveur : ce qui change, et surtout ce qui ne change pas.

use super::*;
use crate::db::write::update_books_with;
use crate::db::{delete_books, test_mysql_url, tests::mysql_lock, update_books, BookEdit, Value, WriteReport};
use crate::edit::{apply_edits, EditTarget, FieldEdit};
use std::collections::HashMap;
use std::sync::Mutex;

const A: &str = "aaaaaaaa-0000-0000-0000-000000000001";
const B: &str = "aaaaaaaa-0000-0000-0000-000000000002";
/// Fiche fournie : espaces, éléments inconnus, entités, ordre inhabituel, avancement, réglage de couleurs.
const RICHE: &str = "<?xml version=\"1.0\" encoding=\"utf-16\"?>\r\n<ComicBook xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" \
    Id=\"aaaaaaaa-0000-0000-0000-000000000001\" File=\"\\\\serveur\\Partage\\serie\\A.cbz\" Autre='x &amp; y'>\r\n  \
    <Series>S&#233;rie &amp; Cie</Series>\r\n  <Number>1</Number>\r\n  <Neuf a=\"1\"><!-- gard\u{e9} --><Sous>x</Sous></Neuf>\r\n  \
    <Pages><Page Image=\"0\" Futur=\"oui\" /></Pages>\r\n  <Opened>2026-12-01T10:00:00.1234567+01:00</Opened>\r\n  \
    <OpenCount>4</OpenCount><CurrentPage>1</CurrentPage><LastPageRead>2</LastPageRead>\r\n  \
    <ColorAdjustment><Brightness>0.10</Brightness></ColorAdjustment>\r\n  <FileSize>10</FileSize>\r\n</ComicBook>\r\n";

type Contenu = (Vec<(String, Option<i64>, Option<String>)>, Vec<(String, i64, i64)>, Vec<String>);

struct Base {
    _verrou: std::sync::MutexGuard<'static, ()>,
    cfg: DbConfig,
    conn: Conn,
    /// Ce que le compte voit.
    vues: Arc<Mutex<HashMap<String, i64>>>,
}

fn base(comics: &str) -> Option<Base> {
    let url = test_mysql_url("COMICRUST_TEST_MYSQL absent : test MySQL ignoré")?;
    let verrou = mysql_lock();
    let cfg = DbConfig::from_connection_string(&url).unwrap();
    let mut conn = connect(&cfg).unwrap();
    for sql in [
        "DROP TABLE IF EXISTS comics, changes",
        "CREATE TABLE changes (id varchar(40) not null primary key, update_counter bigint default 0, delete_counter bigint default 0)",
        &format!("CREATE TABLE comics (id varchar(40) not null primary key, update_counter bigint default 0, data mediumtext) {comics}"),
        "INSERT INTO changes VALUES ('00000000-0000-0000-0000-000000000000', 7, 2)",
    ] {
        conn.query_drop(sql).unwrap();
    }
    for (id, xml) in [(A, RICHE.to_string()), (B, RICHE.replace(A, B).replace("A.cbz", "b.cbz"))] {
        conn.exec_drop("INSERT INTO comics VALUES (?, 5, ?)", (id, xml)).unwrap();
    }
    let vues = Arc::new(Mutex::new(HashMap::from([(A.to_string(), 5), (B.to_string(), 5)])));
    Some(Base { _verrou: verrou, cfg, conn, vues })
}

impl Base {
    fn droit(&self) -> EcritureFiches {
        let vues = self.vues.clone();
        EcritureFiches::nouvelle(move |id| vues.lock().unwrap().get(id).copied())
    }

    fn serveur(&self) -> DbConfig {
        let cadre = Cadre { lecture_seule: true, fiches: Some(self.droit()), ..Cadre::default() };
        self.cfg.clone().avec_cadre(cadre)
    }

    /// Le compte voit ce qu'il vient d'écrire.
    fn noter(&self, r: &WriteReport) {
        self.vues.lock().unwrap().extend(r.written.iter().map(|w| (w.id.clone(), w.record.counter)));
    }

    fn tout(&mut self) -> Contenu {
        (
            self.conn.query("SELECT * FROM comics ORDER BY id").unwrap(),
            self.conn.query("SELECT * FROM changes").unwrap(),
            self.conn.query("SHOW TABLES").unwrap(),
        )
    }

    /// Écriture comme le fait ComicRack.
    fn comicrack(&mut self, id: &str, de: &str, vers: &str) {
        self.conn.query_drop("UPDATE changes SET update_counter = update_counter + 1").unwrap();
        self.conn
            .exec_drop(
                "UPDATE comics SET data = REPLACE(data, ?, ?), update_counter = (SELECT update_counter FROM changes) WHERE id = ?",
                (de, vers, id),
            )
            .unwrap();
    }
}

#[test]
fn seuls_les_champs_demandes_changent() {
    let Some(mut b) = base("") else { return };
    let mut attendu = b.tout();
    let edits = [FieldEdit::set(A, "Writer", "Auteur \u{1F600} & Cie"), FieldEdit::set(A, "Rating", 4.5)];
    let r = apply_edits(EditTarget::ComicRack(&b.serveur()), &edits).unwrap();
    assert!(r.is_complete() && r.changed.len() == 1, "{r:?}");
    let xml = RICHE
        .replace("  <Neuf", "  <Writer>Auteur \u{1F600} &amp; Cie</Writer>\r\n  <Neuf")
        .replace("<ColorAdj", "<Rating>4.5</Rating>\r\n  <ColorAdj")
        .replace("  <FileSize", "  <ComicInfoIsDirty>true</ComicInfoIsDirty>\r\n  <FileSize");
    attendu.0[0].1 = Some(8);
    attendu.0[0].2 = Some(xml);
    attendu.1[0].1 = 8;
    assert_eq!(b.tout(), attendu, "le reste de la base est identique à l'octet près");
    b.noter(r.comicrack.as_ref().unwrap());

    // Même valeur : rien n'est écrit.
    let r = apply_edits(EditTarget::ComicRack(&b.serveur()), &edits).unwrap();
    assert_eq!(r.unchanged, [A]);
    assert_eq!(b.tout(), attendu);
}

#[test]
fn ni_avancement_ni_suppression_ni_autre_ecriture() {
    let Some(mut b) = base("") else { return };
    let (avant, cfg) = (b.tout(), b.serveur());
    let maintenant = crate::db::write::now();
    for e in [
        BookEdit::new(A).progress(3),
        BookEdit::new(A).opened(maintenant),
        BookEdit::new(A).set("OpenedCount", Value::Int(9)),
        BookEdit::new(A).remove("Missing"),
        BookEdit::new(A).set("Added", Value::Date(maintenant)),
        BookEdit::new(A).rating(2.0).set("CurrentPage", Value::Int(2)),
    ] {
        let r = update_books(&cfg, std::slice::from_ref(&e)).unwrap();
        assert!(r.written.is_empty() && r.failed.len() == 1, "{e:?} : {r:?}");
        assert!(r.failed[0].1.contains("ne s'écrit jamais"), "{r:?}");
    }
    assert!(delete_books(&cfg, &[A.into()]).unwrap_err().to_string().contains(crate::db::LECTURE_SEULE));
    // La connexion elle-même reste en lecture seule.
    for sql in ["DELETE FROM comics", "UPDATE comics SET data = ''", "INSERT INTO comics VALUES ('x', 1, 'x')"] {
        match ouvrir(&cfg).unwrap().query_drop(sql) {
            Err(mysql::Error::MySqlError(e)) => assert_eq!(e.code, 1792, "{sql}"),
            r => panic!("{sql} : {r:?}"),
        }
    }
    assert_eq!(b.tout(), avant);
}

#[test]
fn fiche_changee_entre_temps_jamais_ecrasee() {
    let Some(mut b) = base("") else { return };
    let note = |n| [BookEdit::new(A).rating(n)];
    // Changée depuis que le compte l'a lue.
    b.comicrack(A, "<Number>1<", "<Number>2<");
    let avant = b.tout();
    let r = update_books(&b.serveur(), &note(3.0)).unwrap();
    assert_eq!((r.stale.as_slice(), r.written.len()), (&[A.to_string()][..], 0));
    // Inconnue du compte.
    b.vues.lock().unwrap().clear();
    assert_eq!(update_books(&b.serveur(), &note(3.0)).unwrap().stale, [A]);
    assert_eq!(b.tout(), avant);

    // Changée entre la relecture et l'écriture ; puis sans que son compteur bouge.
    for sql in [
        "UPDATE comics SET data = REPLACE(data, '<Number>2<', '<Number>3<'), update_counter = 9 WHERE id LIKE '%1'",
        "UPDATE comics SET data = REPLACE(data, '<Number>3<', '<number>3<') WHERE id LIKE '%1'",
    ] {
        let vue: i64 = b.conn.query_first("SELECT update_counter FROM comics WHERE id LIKE '%1'").unwrap().unwrap();
        b.vues.lock().unwrap().insert(A.into(), vue);
        let cfg = b.serveur();
        let conn = &mut b.conn;
        let r = update_books_with(&cfg, &note(3.0), &mut |_, _| conn.query_drop(sql).unwrap()).unwrap();
        assert_eq!((r.stale.len(), r.written.len()), (1, 0), "{r:?}");
        let t = b.tout();
        assert!(!t.0[0].2.as_ref().unwrap().contains("<Rating>"), "{t:?}");
        assert_eq!(t.1, avant.1, "compteur général rendu");
    }
    // Supprimée par ComicRack : jamais recréée.
    b.conn.query_drop("DELETE FROM comics WHERE id LIKE '%1'").unwrap();
    assert_eq!(update_books(&b.serveur(), &note(3.0)).unwrap().missing, [A]);
    assert_eq!(b.tout().0.len(), 1);
}

#[test]
fn deux_ecritures_du_meme_livre_dans_un_appel() {
    let Some(b) = base("") else { return };
    let r = update_books(
        &b.serveur(),
        &[BookEdit::new(A).if_counter(5).rating(2.0), BookEdit::new(A).set("FileSize", Value::Int(12))],
    );
    assert_eq!(r.unwrap().written.len(), 2);
}

#[test]
fn base_qui_perd_un_caractere_rien_n_est_ecrit() {
    let Some(mut b) = base("DEFAULT CHARSET=latin1") else { return };
    // Sans mode strict, MariaDB remplacerait le caractère par « ? » sans erreur ; MySQL 8 refuse toujours.
    let avant = b.tout();
    let strict: String = b.conn.query_first("SELECT @@GLOBAL.sql_mode").unwrap().unwrap();
    let relache = b.conn.query_drop("SET GLOBAL sql_mode = ''").is_ok();
    let r = apply_edits(EditTarget::ComicRack(&b.serveur()), &[FieldEdit::set(A, "Writer", "\u{65E5}\u{672C}")]);
    if relache {
        b.conn.exec_drop("SET GLOBAL sql_mode = ?", (strict,)).unwrap();
    }
    let r = r.unwrap();
    assert_eq!((r.changed.len(), r.errors.len()), (0, 1), "{r:?}");
    assert!(r.errors[0].message.contains("à l'identique"), "{r:?}");
    assert_eq!(b.tout(), avant);
    // Un texte que cette table sait garder s'écrit normalement, accents compris.
    let r = apply_edits(EditTarget::ComicRack(&b.serveur()), &[FieldEdit::set(A, "Writer", "Aur\u{e9}lie")]).unwrap();
    assert!(r.is_complete() && r.changed.len() == 1, "{r:?}");
    let attendu = RICHE
        .replace("  <Neuf", "  <Writer>Aur\u{e9}lie</Writer>\r\n  <Neuf")
        .replace("  <FileSize", "  <ComicInfoIsDirty>true</ComicInfoIsDirty>\r\n  <FileSize");
    assert_eq!(b.tout().0[0].2.as_ref(), Some(&attendu));
}

#[test]
fn droits_controles_sans_rien_ecrire() {
    let Some(mut b) = base("") else { return };
    let avant = b.tout();
    verifier_droits_fiches(&b.cfg).unwrap();
    assert_eq!(b.tout(), avant);

    let motif = |b: &Base| verifier_droits_fiches(&b.cfg).unwrap_err().to_string();
    // Ligne du compteur absente : ni créée, ni contournée.
    b.conn.query_drop("DELETE FROM changes").unwrap();
    assert!(motif(&b).contains("changes"), "{}", motif(&b));
    let r = update_books(&b.serveur(), &[BookEdit::new(A).rating(2.0)]).unwrap();
    assert!(r.failed[0].1.contains("changes"), "{r:?}");
    let t = b.tout();
    assert_eq!((&t.0, t.1.len()), (&avant.0, 0));
    b.conn.query_drop("INSERT INTO changes VALUES ('00000000-0000-0000-0000-000000000000', 7, 2)").unwrap();

    b.conn.query_drop("ALTER TABLE comics ENGINE=MyISAM").unwrap();
    assert!(motif(&b).contains("InnoDB"), "{}", motif(&b));
    b.conn.query_drop("DROP TABLE comics").unwrap();
    assert!(motif(&b).contains("absente"), "{}", motif(&b));
}

/// Les droits donnés dans la documentation suffisent, et rien de moins ne passe pour suffisant.
#[test]
fn droits_minimaux_de_la_documentation() {
    let Some(mut b) = base("") else { return };
    let hote: String = b.conn.query_first("SELECT SUBSTRING_INDEX(CURRENT_USER(), '@', -1)").unwrap().unwrap();
    let nom = format!("cr_fiches_{}", std::process::id());
    let qui = format!("'{nom}'@'{hote}'");
    let bd = b.cfg.database.clone();
    let creer = [
        format!("CREATE USER {qui} IDENTIFIED BY 'mdp-de-test'"),
        format!("GRANT SELECT ON {bd}.comics TO {qui}"),
        format!("GRANT SELECT ON {bd}.changes TO {qui}"),
    ];
    if creer.into_iter().any(|s| b.conn.query_drop(s).is_err()) {
        eprintln!("compte MySQL de test sans droit de créer un utilisateur : test ignoré");
        let _ = b.conn.query_drop(format!("DROP USER IF EXISTS {qui}"));
        return;
    }
    let mut etroite = DbConfig { user: nom, password: "mdp-de-test".into(), ..b.serveur() };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut sql = |s: String| b.conn.query_drop(s).unwrap();
        let e = verifier_droits_fiches(&etroite).unwrap_err().to_string();
        assert!(e.contains(SANS_DROIT) && !e.contains("mdp-de-test"), "{e}");
        let ecrire = |cfg: &DbConfig| update_books(cfg, &[BookEdit::new(A).rating(2.0)]).unwrap();
        let r = ecrire(&etroite);
        assert!(r.written.is_empty() && r.failed[0].1.contains(SANS_DROIT), "{r:?}");
        sql(format!("GRANT UPDATE (data, update_counter) ON {bd}.comics TO {qui}"));
        assert!(verifier_droits_fiches(&etroite).is_err(), "le compteur de « changes » compte aussi");
        assert!(ecrire(&etroite).written.is_empty());
        sql(format!("GRANT UPDATE (update_counter) ON {bd}.changes TO {qui}"));
        verifier_droits_fiches(&etroite).unwrap();
        assert_eq!(ecrire(&etroite).written.len(), 1);
        // Les mêmes droits ne permettent rien d'autre, même hors de ce module.
        etroite.cadre = Cadre::default();
        let e = delete_books(&etroite, &[A.into()]).unwrap();
        assert_eq!((e.deleted.len(), e.failed.len()), (0, 1));
    }));
    b.conn.query_drop(format!("DROP USER {qui}")).unwrap();
    r.unwrap();
}

/// Fichier déplacé (script) puis remis : le chemin de la base redevient celui d'avant, au caractère près.
#[cfg(unix)]
#[test]
fn deplacement_en_forme_windows_et_annulation() {
    use crate::chemins::{Correspondance, Correspondances};
    use crate::edit::files::undo_move;
    use crate::edit::{restore_books, RestoreItem, RestoreScope};
    use std::path::Path;
    let Some(mut b) = base("") else { return };
    let t = tempfile::tempdir().unwrap();
    let bd = t.path().canonicalize().unwrap().join("bd");
    std::fs::create_dir_all(bd.join("Serie")).unwrap();
    std::fs::create_dir_all(t.path().join("ailleurs")).unwrap();
    std::fs::write(bd.join("Serie/a.cbz"), "contenu").unwrap();
    // Deux noms pour le même partage : un chemin reconverti prendrait le premier.
    let ligne = |b: &str| Correspondance { base: b.into(), dossier: bd.clone() };
    let table = Correspondances::enregistrees(&[ligne(r"\\AUTRE\nom"), ligne(r"\\SERVEUR\partage")]).unwrap();
    let mut cfg = b.serveur();
    cfg.cadre.correspondances = Some(table);
    let vue = crate::db::ComicDatabase::load(&cfg, None).unwrap();
    let livre = vue.get(A).unwrap().clone();
    let avant = b.tout();
    let vers = |c: &Path| crate::edit::rename_or_move(EditTarget::ComicRack(&cfg), &livre, c);

    // Refus certains : le fichier ne bouge pas.
    let long = format!("Serie/{}/{}.cbz", "d".repeat(150), "f".repeat(150));
    for c in [bd.join("Serie/a:b.cbz"), t.path().canonicalize().unwrap().join("ailleurs/a.cbz"), bd.join(long)] {
        let e = vers(&c).unwrap_err().to_string();
        assert!(!c.exists() && bd.join("Serie/a.cbz").exists(), "{e}");
        assert!(!e.contains("remis à sa place"), "déplacé puis remis : {e}");
    }
    let trop = bd.join(format!("{0}/{0}", "d".repeat(150))).to_str().unwrap().to_string();
    let r = update_books(&cfg, &[BookEdit::new(A).set("File", Value::Text(trop))]).unwrap();
    assert!(r.failed[0].1.contains("trop long"), "{r:?}");
    b.vues.lock().unwrap().insert(A.into(), 4);
    let e = vers(&bd.join("Neuf/a.cbz")).unwrap_err().to_string();
    assert!(e.contains("laissé à sa place") && !bd.join("Neuf").exists(), "{e}");
    b.vues.lock().unwrap().insert(A.into(), 5);
    assert_eq!(b.tout(), avant);

    let m = vers(&bd.join("Neuf/Tome 1.cbz")).unwrap();
    assert_eq!(m.book.file.as_deref(), bd.join("Neuf/Tome 1.cbz").to_str());
    assert_eq!(m.fichier_base.as_deref(), Some(r"\\serveur\Partage\serie\A.cbz"));
    b.noter(m.comicrack.as_ref().unwrap());
    let mut attendu = avant.clone();
    attendu.0[0] =
        (A.into(), Some(8), Some(RICHE.replace(r"\\serveur\Partage\serie\A.cbz", r"\\AUTRE\nom\Neuf\Tome 1.cbz")));
    attendu.1[0].1 = 8;
    assert_eq!(b.tout(), attendu, "chemin seul");

    undo_move(&m.moved).unwrap();
    let mut book = livre.clone();
    book.file = m.fichier_base.clone();
    let item = |book, counter, scope| RestoreItem { book, counter, scope, mark_info_dirty: false };
    let r = restore_books(EditTarget::ComicRack(&cfg), &[item(book.clone(), 8, RestoreScope::Location)]).unwrap();
    assert!(r.is_complete() && r.written.len() == 1, "{r:?}");
    assert_eq!(b.tout().0[0].2, avant.0[0].2, "fiche d'avant, à l'octet près");
    // Plus la même fiche : refusé, rien n'est écrit.
    b.noter(r.comicrack.as_ref().unwrap());
    b.comicrack(A, "<Number>1<", "<Number>2<");
    let fin = b.tout();
    let r = restore_books(EditTarget::ComicRack(&cfg), &[item(book, 9, RestoreScope::Full)]).unwrap();
    assert_eq!(r.conflicts, [A]);
    assert_eq!(b.tout(), fin);
}

#[test]
fn texte_non_demande_modifie_reconnu() {
    let c = |n: &str| [Change::remove(n)];
    let avant = "<ComicBook Id=\"1\" File=\"a\"><Series>x</Series><Neuf/></ComicBook>";
    verifier_intact(avant, "<ComicBook Id=\"1\"><Series>x</Series><Neuf/></ComicBook>", &c("FilePath")).unwrap();
    verifier_intact("<ComicBook Id=\"1\" />", "<ComicBook Id=\"1\"><Title>t</Title></ComicBook>", &c("Title")).unwrap();
    for apres in [
        "<ComicBook Id=\"1\" File=\"a\"><Series>y</Series><Neuf/></ComicBook>",
        "<ComicBook Id=\"1\" File=\"a\"><Series>x</Series></ComicBook>",
        "<ComicBook Id=\"1\" File=\"a\"><Neuf/><Series>x</Series></ComicBook>",
        "<ComicBook Id=\"2\" File=\"a\"><Series>x</Series><Neuf/></ComicBook>",
    ] {
        assert!(verifier_intact(avant, apres, &c("Title")).is_err(), "{apres}");
    }
}

/// Un attribut inconnu d'une page ne peut pas se perdre en silence.
#[test]
fn contenu_inconnu_des_pages_surveille() {
    let c = [Change::remove("Pages")];
    let fiche = |pages: &str| format!("<ComicBook Id=\"1\"><Pages>{pages}</Pages></ComicBook>");
    let avant = fiche("<Page Image=\"0\" Futur=\"a\"/><Page Image=\"1\"/>");
    for apres in ["<Page Image=\"1\"/><Page Image=\"0\" Type=\"Other\" Futur=\"a\" />", "<Page Image=\"1\"/>"] {
        verifier_intact(&avant, &fiche(apres), &c).unwrap();
    }
    for apres in ["<Page Image=\"0\"/><Page Image=\"1\"/>", "<Page Image=\"0\" Futur=\"b\"/>"] {
        assert!(verifier_intact(&avant, &fiche(apres), &c).is_err(), "{apres}");
    }
    let autre = fiche("<Page Image=\"0\"/><Inconnu/>");
    assert!(verifier_intact(&autre, &fiche("<Page Image=\"0\"/>"), &c).is_err());
}
