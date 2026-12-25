//! `db::exiger_cadre` vaut pour tout le processus, sans retour arrière : seul dans son exécutable. Seulement si
//! `COMICRUST_TEST_MYSQL` est définie ; base jetable.

use std::path::PathBuf;

use comicrust_core::chemins::Correspondances;
use comicrust_core::db::{self, Cadre, DbConfig};
use comicrust_core::library::LibraryBook;
use comicrust_core::store::copie::{self, Avancement, Chemins, Cible, Demande, ErreurCopie, SiNonVide, Source, Suivi};
use comicrust_core::store::{Store, StoreConfig};
use mysql::prelude::Queryable;

#[test]
fn copie_avec_cadre_exige() {
    let Some(url) = db::test_mysql_url("COMICRUST_TEST_MYSQL absent : test MySQL ignoré") else { return };
    let mut cfg = DbConfig::from_connection_string(&url).unwrap();
    let nom = format!("comicrust_test_exiger_{}", std::process::id());
    let opts = mysql::OptsBuilder::new()
        .ip_or_hostname(Some(cfg.host.clone()))
        .tcp_port(cfg.port)
        .user(Some(cfg.user.clone()))
        .pass(Some(cfg.password.clone()));
    let mut conn = mysql::Conn::new(opts).unwrap();
    conn.query_drop(format!("CREATE DATABASE {nom} CHARACTER SET utf8mb4")).unwrap();
    cfg.database = nom.clone();
    let essai = std::panic::catch_unwind(|| scenario(&cfg));
    conn.query_drop(format!("DROP DATABASE {nom}")).unwrap();
    essai.unwrap();
}

fn scenario(cfg: &DbConfig) {
    db::exiger_cadre();
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (dir.path().join("a.db"), dir.path().join("b.db"));
    let livre = LibraryBook { id: "un".into(), file: Some("/bd/é 🦸.cbz".into()), ..Default::default() };
    Store::open(&StoreConfig::Sqlite(a.clone())).unwrap().upsert(&[livre]).unwrap();

    let vide = || Some(Correspondances::enregistrees(&[]).unwrap());
    let ecriture = cfg.clone().avec_cadre(Cadre { lecture_seule: false, correspondances: vide(), ..Cadre::default() });
    let demande = |source, cible| Demande {
        id: "m".into(),
        source,
        cible,
        si_non_vide: SiNonVide::Refuser,
        avancement: Avancement::Avec,
        chemins: Chemins::TelsQuels,
        listes: true,
        dossiers: true,
    };
    let depart = Source::Comicrust(StoreConfig::Sqlite(a));

    // Cadre oublié sur la cible : refus, rien n'est créé.
    let oubli = demande(depart.clone(), Cible::MySql(cfg.clone()));
    let e = copie::copier(&oubli, &Suivi::default()).unwrap_err();
    assert!(matches!(&e, ErreurCopie::Base(m) if m.contains("aucun cadre")), "{e}");
    assert!(Store::open(&StoreConfig::MySql(cfg.clone())).is_err());

    // Cadre d'écriture explicite : copie, bascule, effacement.
    let aller = demande(depart, Cible::MySql(ecriture.clone()));
    assert!(copie::copier(&aller, &Suivi::default()).unwrap().reussie);
    copie::effacer(&aller.cible, "m").unwrap();
    assert!(copie::copier(&aller, &Suivi::default()).unwrap().reussie);
    copie::basculer(&aller).unwrap();

    // Une source et un examen sont toujours en lecture seule : aucun cadre à donner.
    assert_eq!(copie::examiner_cible(&Cible::MySql(cfg.clone())).unwrap().livres, 1);
    let retour = demande(Source::Comicrust(StoreConfig::MySql(cfg.clone())), Cible::Fichier(b.clone()));
    assert!(copie::copier(&retour, &Suivi::default()).unwrap().reussie);
    copie::basculer(&retour).unwrap();
    let mut s = Store::open(&StoreConfig::Sqlite(b)).unwrap();
    assert_eq!(s.get(&["un".into()]).unwrap()[0].file.as_deref(), Some("/bd/é 🦸.cbz"));

    // Lecture seule : ouvre la base commune, n'y copie rien.
    let seule = cfg.clone().avec_cadre(Cadre { lecture_seule: true, correspondances: vide(), ..Cadre::default() });
    assert_eq!(Store::open(&StoreConfig::MySql(seule.clone())).unwrap().count().unwrap(), 1);
    let vers = demande(Source::Comicdb(PathBuf::from("x")), Cible::MySql(seule));
    assert!(matches!(copie::copier(&vers, &Suivi::default()), Err(ErreurCopie::Invalide(_))));
}
