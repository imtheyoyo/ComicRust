//! Tests de la base commune : copie de `ComicDb.xml`, dossiers montés ou démontés, veille. Les tests du
//! serveur entier sont dans `comicrust-web/tests/mysql.rs`.

use super::*;
use crate::biblio::{Biblio, SourceBiblio};
use crate::surveillance::{EvenementBase, Sondeur};
use comicrust_core::chemins::{Correspondance, EtatChemin};
use comicrust_core::confinement::Perimetre;
use comicrust_core::db::test_mysql_url;
use mysql::prelude::Queryable;
use std::sync::atomic::AtomicBool;

fn table(dossier: &Path) -> Correspondances {
    let lignes = [Correspondance { base: r"\\SERVEUR\partage".into(), dossier: dossier.to_path_buf() }];
    Correspondances::enregistrees(&lignes).unwrap()
}

fn xml(nom: &str) -> String {
    format!(
        r#"<?xml version="1.0"?><ComicDatabase xmlns:xsi="x"><Books></Books><ComicLists><Item xsi:type="ComicIdListItem" Id="L" Name="{nom}"><BookIds /></Item></ComicLists></ComicDatabase>"#
    )
}

impl ListesCommunes {
    /// Le fichier est contrôlé à la prochaine lecture.
    fn sans_attendre(&self) -> EtatComicDb {
        verrou(&self.lecture).controle = None;
        self.lire()
    }
}

/// Pages tenues une fois pour tous les comptes, sans que l'un puisse changer ce que voit l'autre.
#[test]
fn pages_partagees_entre_comptes_sans_se_meler() {
    let source = SourceCommune::nouvelle(
        CibleBase::Autonome,
        Box::new(|| Err("inutile".into())),
        Correspondances::enregistrees(&[]).unwrap(),
        None,
    );
    let fiche = |signet: &str| {
        let page = PageInfo { image: 0, bookmark: Some(signet.into()), ..Default::default() };
        let mut b = LibraryBook { id: "Livre".into(), ..Default::default() };
        b.pages.page = vec![page].into();
        b
    };
    let (mut un, mut deux, mut autre) = ([fiche("a")], [fiche("a")], [fiche("b")]);
    for f in [&mut un, &mut deux, &mut autre] {
        source.partager_pages(f);
    }
    assert!(Arc::ptr_eq(&un[0].pages.page, &deux[0].pages.page), "contenu identique : une seule copie");
    assert_eq!(autre[0].pages, fiche("b").pages, "contenu différent : gardé");
    Arc::make_mut(&mut un[0].pages.page)[0].bookmark = Some("changé".into());
    assert_eq!(deux[0].pages, fiche("a").pages, "l'autre compte ne voit rien");
}

/// Un compte à la fois lit la base ; les autres attendent, mais pas sans fin, et la place se libère toujours.
#[test]
fn un_chargement_a_la_fois_et_attente_bornee() {
    let source = SourceCommune::nouvelle(
        CibleBase::Autonome,
        Box::new(|| Err("inutile".into())),
        Correspondances::enregistrees(&[]).unwrap(),
        None,
    );
    let court = Duration::from_millis(100);
    let tour = source.tour(court).unwrap();
    let t = Instant::now();
    assert!(source.tour(court).is_none());
    assert!(t.elapsed() >= court && t.elapsed() < Duration::from_secs(5));
    std::thread::scope(|s| {
        let suivant = s.spawn(|| source.tour(Duration::from_secs(20)).is_some());
        std::thread::sleep(court);
        drop(tour);
        assert!(suivant.join().unwrap(), "réveillé dès que la place est libre");
    });
    let s = source.clone();
    let _ = std::thread::spawn(move || {
        let _tour = s.tour(court);
        panic!("chargement interrompu");
    })
    .join();
    assert!(source.tour(court).is_some(), "rendue même après une panique");
}

#[test]
fn copie_de_comicdb_en_cours_abimee_puis_remplacee() {
    let t = tempfile::tempdir().unwrap();
    let f = t.path().join("ComicDb.xml");
    let l = ListesCommunes::nouvelles(f.clone());
    let nom = |e: &EtatComicDb| e.items.first().map(|l| l.name.clone());
    let e = l.sans_attendre();
    assert!(e.items.is_empty() && e.erreur.is_some() && e.modifie.is_none(), "pas encore déposée");

    std::fs::write(&f, xml("Une")).unwrap();
    let e = l.sans_attendre();
    assert_eq!((nom(&e).as_deref(), &e.erreur, e.numero), (Some("Une"), &None, 1));
    assert_eq!(l.sans_attendre().numero, 1, "inchangée : pas relue");
    // Chaque coupure possible d'une copie, fichier vide compris : la dernière version valable reste.
    let entiere = xml("Deux, plus longue");
    for n in (0..entiere.len()).step_by(7).chain([entiere.len() - 1]) {
        std::fs::write(&f, &entiere[..n]).unwrap();
        let e = l.sans_attendre();
        assert_eq!(nom(&e).as_deref(), Some("Une"), "coupée à {n}");
        assert!(e.erreur.is_some() && e.numero == 1, "coupée à {n}");
    }
    std::fs::write(&f, "<html></html>").unwrap();
    assert!(l.sans_attendre().erreur.is_some());
    std::fs::write(&f, entiere + "\r\n").unwrap();
    let e = l.sans_attendre();
    assert_eq!((nom(&e).as_deref(), e.erreur), (Some("Deux, plus longue"), None));
}

#[test]
fn connexion_toujours_en_lecture_seule() {
    let t = tempfile::tempdir().unwrap();
    // Même si l'appelant donne une connexion sans cadre.
    let s = SourceCommune::nouvelle(CibleBase::Comicrack, Box::new(|| Ok(DbConfig::default())), table(t.path()), None);
    let c = s.config(true).unwrap().cadre;
    assert!(c.lecture_seule && c.correspondances.is_some());
}

#[test]
fn echec_recent_refuse_sans_attendre() {
    let t = tempfile::tempdir().unwrap();
    let ferme = || {
        Ok(DbConfig {
            host: "127.0.0.1".into(),
            port: 1,
            user: "lecteur".into(),
            database: "b".into(),
            ..Default::default()
        })
    };
    let s = SourceCommune::nouvelle(CibleBase::Comicrack, Box::new(ferme), table(t.path()), None);
    let bib = |admin| {
        let c = CompteCommun::nouveau(s.clone(), t.path(), admin, false, Box::new(|| false));
        Biblio::nouvelle(t.path().to_path_buf()).avec_perimetre(Perimetre::illimite()).avec_commune(Some(c))
    };
    assert!(bib(true).ouvrir().unwrap_err().contains("lecteur@127.0.0.1:1"));
    let lea = bib(false);
    assert_eq!(lea.reprendre().unwrap_err(), INJOIGNABLE);
    assert_eq!(lea.etat_base().message.as_deref(), Some(INJOIGNABLE));
    assert!(!s.a_reessayer() && lea.source() == SourceBiblio::Aucune);
}

/// Avancement illisible : la base ne s'ouvre pas, et le fichier n'est ni remplacé ni effacé.
#[test]
fn avancement_illisible_jamais_ecrase() {
    let t = tempfile::tempdir().unwrap();
    let f = t.path().join(crate::lecture_compte::FICHIER);
    std::fs::write(&f, "ceci n'est pas une base SQLite, mais un fichier abîmé".repeat(100)).unwrap();
    let avant = std::fs::read(&f).unwrap();
    let s = SourceCommune::nouvelle(CibleBase::Comicrack, Box::new(|| Err("non".into())), table(t.path()), None);
    let c = CompteCommun::nouveau(s, t.path(), true, false, Box::new(|| false));
    let b = Biblio::nouvelle(t.path().to_path_buf()).avec_commune(Some(c));
    assert!(b.ouvrir().unwrap_err().contains("avancement"));
    assert_eq!(std::fs::read(&f).unwrap(), avant);
}

struct Jetable(mysql::Conn, String);

impl Drop for Jetable {
    fn drop(&mut self) {
        let _ = self.0.query_drop(format!("DROP DATABASE IF EXISTS {}", self.1));
    }
}

/// Disque monté après coup, veille puis réveil. Ignoré si le compte ne peut pas créer de base.
#[test]
fn disque_revenu_et_veille() {
    let Some(url) = test_mysql_url("COMICRUST_TEST_MYSQL absent : test MySQL ignoré") else { return };
    let mut cfg = DbConfig::from_connection_string(&url).unwrap();
    let opts = mysql::OptsBuilder::new()
        .ip_or_hostname(Some(cfg.host.clone()))
        .tcp_port(cfg.port)
        .user(Some(cfg.user.clone()))
        .pass(Some(cfg.password.clone()))
        .prefer_socket(false);
    let mut conn = mysql::Conn::new(opts).unwrap();
    cfg.database = format!("comicrust_test_commune_{}", std::process::id());
    if conn.query_drop(format!("CREATE DATABASE {}", cfg.database)).is_err() {
        eprintln!("compte sans droit de créer une base : test ignoré");
        return;
    }
    let mut j = Jetable(conn, cfg.database.clone());
    let id = "aaaaaaaa-0000-0000-0000-000000000001";
    let fiche =
        |s: &str| format!(r#"<ComicBook Id="{id}" File="\\serveur\partage\a.cbz"><Series>{s}</Series></ComicBook>"#);
    for sql in [
        format!("USE {}", cfg.database),
        "CREATE TABLE changes (id varchar(40) primary key, update_counter bigint, delete_counter bigint)".into(),
        "CREATE TABLE comics (id varchar(40) primary key, update_counter bigint, data mediumtext)".into(),
        "INSERT INTO changes VALUES ('0', 1, 0)".into(),
    ] {
        j.0.query_drop(sql).unwrap();
    }
    j.0.exec_drop("INSERT INTO comics VALUES (?, 1, ?)", (id, fiche("Un"))).unwrap();

    let t = tempfile::tempdir().unwrap();
    let racine = t.path().canonicalize().unwrap();
    let bd = racine.join("bd");
    std::fs::create_dir(&bd).unwrap();
    let s = SourceCommune::nouvelle(CibleBase::Comicrack, Box::new(move || Ok(cfg.clone())), table(&bd), None);
    let present = Arc::new(AtomicBool::new(true));
    let p = present.clone();
    let compte = CompteCommun::nouveau(s.clone(), &racine, false, false, Box::new(move || p.load(Ordering::SeqCst)))
        .avec_veille(Duration::ZERO);
    // Compte limité à ce dossier.
    let b = Biblio::nouvelle(racine.clone())
        .avec_perimetre(Perimetre::restreint(vec![bd.clone()], None, Vec::new()))
        .avec_commune(Some(compte));
    assert_eq!(b.ouvrir().unwrap().nb_livres, 1);
    let etat = |b: &Biblio| b.base().unwrap().chemin(id).unwrap().etat;
    assert_eq!(etat(&b), EtatChemin::Inconnu, "dossier vide : disque non monté");
    let mut sondeur = Sondeur::nouveau(b.clone());
    sondeur.sonder();

    std::fs::write(bd.join("A.cbz"), "x").unwrap();
    s.oublier_controles();
    let ev = sondeur.sonder();
    assert_eq!(etat(&b), EtatChemin::Present);
    assert!(ev.iter().any(|e| matches!(e, EvenementBase::Modifiee { ids, .. } if *ids == [id])), "{ev:?}");
    // Démonté : rien n'est déclaré manquant.
    std::fs::remove_file(bd.join("A.cbz")).unwrap();
    s.oublier_controles();
    sondeur.sonder();
    assert_eq!(etat(&b), EtatChemin::Inconnu);
    assert!(b.livre(id).unwrap().missing.is_none());

    // Veille : connexion fermée, vue gardée ; au réveil, ce qui a changé est rattrapé.
    let connexions = |j: &mut Jetable| -> usize {
        let base = j.1.clone();
        let l: Vec<u64> =
            j.0.exec("SELECT id FROM information_schema.processlist WHERE db = ? AND id <> CONNECTION_ID()", (base,))
                .unwrap();
        l.len()
    };
    assert_eq!(connexions(&mut j), 1);
    present.store(false, Ordering::SeqCst);
    sondeur.sonder();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(connexions(&mut j), 0);
    j.0.query_drop("UPDATE changes SET update_counter = 2").unwrap();
    j.0.exec_drop("UPDATE comics SET data = ?, update_counter = 2", (fiche("Deux"),)).unwrap();
    assert!(sondeur.sonder().is_empty());
    assert_eq!(b.livre(id).unwrap().series.as_deref(), Some("Un"));
    assert!(b.commune().unwrap().noter_activite(), "était en veille");
    present.store(true, Ordering::SeqCst);
    sondeur.sonder();
    assert_eq!(b.livre(id).unwrap().series.as_deref(), Some("Deux"));
}
