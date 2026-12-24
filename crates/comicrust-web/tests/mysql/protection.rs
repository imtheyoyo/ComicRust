//! Ce que le serveur ne doit jamais perdre ni créer : base de ComicRack, livres et listes déjà en service.

use super::autonome::{analyser, changer_serie, finissant};
use super::migration::{demande, etat, finie, lancer};
use super::*;

fn vers_mysql(connexion: Value) -> Value {
    json!({ "genre": "mysql", "connexion": connexion })
}

#[test]
fn rien_n_est_cree_dans_la_base_de_comicrack() {
    let Some(mut d) = decor_neuf() else { return };
    d.b.ok(&d.admin, "configurer_premier_demarrage", json!({ "choix": { "mode": "autonome" } }));
    d.b.ok(&d.admin, "ajouter_dossier", json!({ "chemin": d.b.chemin("bd") }));
    analyser(&d.b, &d.admin);
    let avant = d.cr.tout();
    let personnelle = json!({ "genre": "personnelle" });
    // `changes` seule suffit à la reconnaître, quelle que soit la casse.
    d.cr.conn.query_drop(format!("CREATE TABLE {}.CHANGES (id int)", d.cr.neuve())).unwrap();
    for connexion in [d.cr.connexion(), d.cr.connexion_neuve()] {
        let (b, c) = (&d.b, d.admin.as_str());
        let t = b.ok(c, "base_tester", json!({ "cible": "autonome", "connexion": connexion }));
        assert_eq!(t["schema"], "comicrack");
        let mut reglage = d.demande_autonome(0);
        reglage["connexion"] = connexion.clone();
        let r = b.cmd(c, "base_definir", reglage);
        assert_eq!(r.statut, 400, "{}", r.texte());
        assert!(r.texte().contains("celle de ComicRack"), "{}", r.texte());
        let comicrack = json!({ "genre": "comicrack", "connexion": d.cr.connexion(), "comicdb": null });
        for source in [&personnelle, &comicrack] {
            let m = demande(source.clone(), vers_mysql(connexion.clone()), true, d.lignes());
            let a = b.ok(c, "migration_apercu", m.clone());
            assert!(a["bloque"].as_str().unwrap().contains("celle de ComicRack"), "{a}");
            assert_eq!(b.statut(c, "migration_lancer", m), 409);
        }
    }
    assert_eq!(d.cr.tout(), avant, "aucune table, aucune ligne");
    let tables: Vec<String> = d.cr.conn.query(format!("SHOW TABLES FROM {}", d.cr.neuve())).unwrap();
    assert_eq!(tables.len(), 1, "{tables:?}");
    d.cr.conn.query_drop(format!("DROP TABLE {}.CHANGES", d.cr.neuve())).unwrap();

    // Base devenue celle de ComicRack pendant une migration, puis une fois en service.
    let m = demande(personnelle, vers_mysql(d.cr.connexion_neuve()), true, json!([]));
    let id = lancer(&d.b, &d.admin, m.clone());
    assert_eq!(finie(&d.b, &d.admin)["etape"], "verifiee");
    let marquer = format!("CREATE TABLE {}.comics (id int)", d.cr.neuve());
    let demarquer = format!("DROP TABLE {}.comics", d.cr.neuve());
    let lignes = format!("SELECT `key`, value FROM {}.comicrust_meta ORDER BY 1", d.cr.neuve());
    d.cr.conn.query_drop(&marquer).unwrap();
    let meta: Vec<(String, String)> = d.cr.conn.query(&lignes).unwrap();
    assert_eq!(d.b.statut(&d.admin, "migration_basculer", json!({ "id": id })), 409);
    d.b.ok(&d.admin, "migration_reprendre", json!({ "id": id }));
    assert_eq!(finie(&d.b, &d.admin)["etape"], "echec");
    d.b.ok(&d.admin, "migration_oublier", json!({ "id": id }));
    assert_eq!(etat(&d.b, &d.admin), json!(null), "oubliée sans rien effacer là-bas");
    assert_eq!(d.cr.conn.query::<(String, String), _>(&lignes).unwrap(), meta);
    d.cr.conn.query_drop(&demarquer).unwrap();
    let neuve = d.cr.neuve().to_string();
    d.cr.conn.query_drop(format!("DROP DATABASE {neuve}")).unwrap();
    d.cr.conn.query_drop(format!("CREATE DATABASE {neuve} CHARACTER SET utf8mb4")).unwrap();
    d.b.ok(&d.admin, "base_definir", d.demande_autonome(0));
    d.choisir(&d.admin, "commune", "aucun");
    d.cr.conn.query_drop(&marquer).unwrap();
    let ajout = json!({ "chemin": d.b.chemin("bd") });
    assert_ne!(d.b.statut(&d.admin, "ajouter_dossier", ajout), 200);
    let Decor { b, mut cr, .. } = d;
    let b = b.relancer();
    let admin = Banc::cookie(&b.connexion("alice", MDP));
    b.cmd(&admin, "ouvrir_bibliotheque", json!({}));
    let n: Option<u64> = cr.conn.query_first(format!("SELECT COUNT(*) FROM {neuve}.comicrust_folders")).unwrap();
    assert_eq!(n, Some(0));
}

/// Ajout d'une base ComicRack à la commune en service : ce qui y est reste à l'identique, pour tous les comptes.
#[test]
fn fusion_sans_rien_perdre() {
    let Some(mut d) = decor_neuf() else { return };
    let comicrack = d.comicrack();
    d.b.ok(&d.admin, "base_definir", d.demande_autonome(0));
    let bob = d.bob();
    for c in [&d.admin, &bob] {
        d.choisir(c, "commune", "aucun");
    }
    let lea = d.lea();
    let b = &d.b;
    b.ok(&bob, "ajouter_dossier", json!({ "chemin": b.chemin("bd") }));
    analyser(b, &bob);
    attendre_que("livre chez lea", || !ids(b, &lea, None).is_empty());
    let (a, prive) = (finissant(b, &bob, "Serie/a.cbz"), finissant(b, &bob, "Prive/b.cbz"));
    assert_eq!(changer_serie(b, &bob, &a, "Corrigée à la main"), 200);
    let l = json!({ "demande": { "type": "lecture", "nom": "À nous", "livres": [prive, a] } });
    let liste = b.ok(&bob, "creer_liste", l)["creee"].as_str().unwrap().to_string();
    lire_jusqu_a(b, &lea, &a, 2);
    lire_jusqu_a(b, &bob, &prive, 1);

    let source = json!({ "genre": "comicrack", "connexion": d.cr.connexion(),
                         "comicdb": b.chemin("bd/comicrack/ComicDb.xml") });
    let mut m = demande(source, json!({ "genre": "commune" }), true, d.lignes());
    let v = b.ok(&bob, "migration_apercu", m.clone());
    assert_eq!(v["ajout"], json!({ "ajoutes": 4, "conserves": 2 }), "{v}");
    m["confirmerFusion"] = json!(true);
    for (tour, ajoutes) in [4, 0].into_iter().enumerate() {
        let id = lancer(b, &bob, m.clone());
        let e = finie(b, &bob);
        assert_eq!(e["etape"], "terminee", "{e}");
        assert_eq!((&e["bilan"]["ajoutes"], &e["bilan"]["conserves"]), (&json!(ajoutes), &json!(6 - ajoutes)));
        // Repris une fois : le livre lu dans ComicRack, jamais ouvert ici par bob.
        assert_eq!(e["bilan"]["lectures"], json!(1 - tour), "{e}");
        b.ok(&bob, "migration_oublier", json!({ "id": id }));
        attendre_que("livres ajoutés", || ids(b, &d.admin, None).contains(&ABSENT.to_string()));
        assert_eq!(livres(b, &d.admin, None).len(), 3 + 4);
        assert!(b.statut(&d.admin, "detail_livre", json!({ "id": A })) != 200, "pas de second exemplaire");
        for c in [&d.admin, &bob, &lea] {
            assert_eq!(livre(b, c, &a)["serie"], "Corrigée à la main");
        }
        let lus =
            [(&lea, &a), (&bob, &prive), (&bob, &a), (&d.admin, &a)].map(|(c, l)| livre(b, c, l)["pageLue"].clone());
        assert_eq!(lus, [json!(3), json!(2), json!(2), json!(null)]);
        assert_eq!(ids(b, &bob, Some(&liste)), [prive.clone(), a.clone()], "place dans la liste");
        assert_eq!(ids(b, &bob, Some("L-MIXTE")), [prive.as_str(), a.as_str(), SANS], "liste importée");
        // Marqué non lu ici : un nouvel ajout ne le remet pas.
        b.ok(&bob, "marquer_lecture", json!({ "ids": [a], "lu": false }));
        b.ok(&bob, "marquer_lecture", json!({ "ids": [a], "lu": true }));
        b.ok(&bob, "marquer_lecture", json!({ "ids": [a], "lu": false }));
        if tour == 0 {
            lire_jusqu_a(b, &bob, &a, 1);
        }
    }
    assert_eq!(d.lus_en_base(), 0);
    assert_eq!(d.comicrack(), comicrack);
}

/// Bascule réussie, avancement impossible à écrire : la commune est en service, et l'avancement se reprend.
#[test]
fn bascule_sans_l_avancement_puis_reprise() {
    let Some(d) = Decor::commun("aucun").filter(|d| d.cr.neuve.is_some()) else { return };
    let lea = d.lea();
    // Administrateur qui n'a jamais rien ouvert : pas de dossier de profil.
    let bob = d.bob();
    let b = &d.b;
    assert!(!b.profil("bob").exists());
    let source = json!({ "genre": "comicrack", "connexion": d.cr.connexion(), "comicdb": null });
    let id = lancer(b, &bob, demande(source, vers_mysql(d.cr.connexion_neuve()), true, d.lignes()));
    assert_eq!(finie(b, &bob)["etape"], "verifiee");
    // Un dossier à la place du fichier d'avancement : il ne s'ouvre pas.
    let obstacle = b.profil("bob").join("lecture-commune.db");
    std::fs::create_dir_all(&obstacle).unwrap();
    b.ok(&bob, "migration_basculer", json!({ "id": id, "ouverteAuxComptes": true }));
    let e = etat(b, &bob);
    assert_eq!((&e["etape"], &e["peut"]), (&json!("terminee"), &json!(["avancement", "oublier"])), "{e}");
    assert!(e["message"].as_str().unwrap().contains("avancement de lecture"), "{e}");
    assert_eq!(b.ok(&lea, "ouvrir_bibliotheque", json!({}))["nbLivres"], 2);
    let c = b.ok(&lea, "capacites", json!({}))["base"].clone();
    assert_eq!(c["cible"], "autonome", "profil rouvert sur la nouvelle base : {c}");
    assert_eq!(b.statut(&bob, "migration_avancement", json!({ "id": id })), 500);
    std::fs::remove_dir(&obstacle).unwrap();
    std::fs::remove_dir(b.profil("bob")).unwrap();
    b.ok(&bob, "migration_avancement", json!({ "id": id }));
    let e = etat(b, &bob);
    assert_eq!((&e["message"], &e["peut"]), (&json!(null), &json!(["oublier"])));
    d.choisir(&bob, "commune", "aucun");
    assert_eq!(livre(b, &bob, A)["pageLue"], json!(2));
}

/// Import dans une bibliothèque personnelle remplie, avancement compris.
#[test]
fn import_personnel_sans_rien_perdre() {
    for de_la_commune in [false, true] {
        let Some(mut d) = decor_neuf() else { return };
        // Le livre de ComicRack « lu » là-bas est aussi lu ici, plus loin ; l'autre n'y est jamais lu.
        let c = d.admin.clone();
        d.b.ok(&c, "configurer_premier_demarrage", json!({ "choix": { "mode": "autonome" } }));
        d.b.ok(&c, "ajouter_dossier", json!({ "chemin": d.b.chemin("bd") }));
        analyser(&d.b, &c);
        let (a, prive) = (finissant(&d.b, &c, "Serie/a.cbz"), finissant(&d.b, &c, "Prive/b.cbz"));
        assert_eq!(changer_serie(&d.b, &c, &a, "À moi"), 200);
        let l = json!({ "demande": { "type": "lecture", "nom": "Ma liste", "livres": [prive, a] } });
        let liste = d.b.ok(&c, "creer_liste", l)["creee"].as_str().unwrap().to_string();
        lire_jusqu_a(&d.b, &c, &a, 2);
        let lu = "<PageCount>3</PageCount><CurrentPage>1</CurrentPage><LastPageRead>1</LastPageRead><OpenCount>1</OpenCount>";
        d.cr.ecrire(B, &fiche(B, r"\\SERVEUR\partage\Prive\b.cbz", lu));
        let b = &d.b;
        let source = if de_la_commune {
            d.regler();
            d.choisir(&c, "commune", "comicrack");
            json!({ "genre": "commune" })
        } else {
            json!({ "genre": "comicrack", "connexion": d.cr.connexion(), "comicdb": b.chemin("bd/comicrack/ComicDb.xml") })
        };
        let id = lancer(b, &c, demande(source, json!({ "genre": "personnelle" }), true, d.lignes()));
        let e = finie(b, &c);
        assert_eq!((&e["bilan"]["ajoutes"], &e["bilan"]["conserves"]), (&json!(4), &json!(2)), "{e}");
        b.ok(&c, "migration_basculer", json!({ "id": id }));
        b.ok(&c, "ouvrir_bibliotheque", json!({}));
        assert_eq!(livres(b, &c, None).len(), 3 + 4);
        let f = livre(b, &c, &a);
        assert_eq!((&f["serie"], &f["pageLue"]), (&json!("À moi"), &json!(3)), "{de_la_commune}");
        assert_eq!(livre(b, &c, &prive)["pageLue"], json!(2), "jamais lu ici : avancement de ComicRack");
        assert_eq!(ids(b, &c, Some(&liste)), [prive.clone(), a.clone()]);
        let mut mixte = ids(b, &c, Some("L-MIXTE"));
        let mut attendus = [prive.clone(), a.clone(), SANS.to_string()];
        mixte.sort();
        attendus.sort();
        assert_eq!(mixte, attendus, "la liste importée désigne les livres d'ici");
    }
}

/// Commune neuve, déjà réglée avec sa table : l'ajout s'y fait sur place, et ses livres s'ouvrent. La demande y
/// ajoute un partage que la table ne connaît pas.
#[test]
fn ajout_a_une_commune_vide_avec_table() {
    let Some(mut d) = decor_neuf() else { return };
    cbz(Path::new(&d.b.chemin("bd/demonte/f.cbz")));
    let mut reglage = d.demande_autonome(0);
    reglage["correspondances"] = json!([d.lignes()[0]]);
    d.b.ok(&d.admin, "base_definir", reglage);
    d.choisir(&d.admin, "commune", "aucun");
    let lea = d.lea();
    let source = json!({ "genre": "comicrack", "connexion": d.cr.connexion(), "comicdb": null });
    let mut m = demande(source, json!({ "genre": "commune" }), false, d.lignes());
    m["confirmerFusion"] = json!(true);
    let v = d.b.ok(&d.admin, "migration_apercu", m.clone());
    assert_eq!((&v["ajout"]["ajoutes"], &v["chemins"]["sansCorrespondance"]), (&json!(6), &json!(1)), "{v}");
    // Interrompue, reprise après un redémarrage.
    let verrou = d.verrou_long().unwrap();
    let id = lancer(&d.b, &d.admin, m.clone());
    assert_ne!(finie(&d.b, &d.admin)["etape"], "terminee");
    drop(verrou);
    let Decor { b, cr, .. } = d;
    let b = b.relancer();
    drop(lea);
    let (admin, lea) = (Banc::cookie(&b.connexion("alice", MDP)), Banc::cookie(&b.connexion("lea", MDP)));
    d = Decor { b, cr, admin };
    let b = &d.b;
    b.ok(&d.admin, "migration_reprendre", json!({ "id": id }));
    let e = finie(b, &d.admin);
    assert_eq!((&e["etape"], &e["bilan"]["ajoutes"]), (&json!("terminee"), &json!(6)), "sans bascule : {e}");
    assert_eq!(e["bilan"]["sansCorrespondance"], json!(1), "{e}");
    let l = b.ok(&d.admin, "base_lire", json!({}));
    assert_eq!(l["correspondances"].as_array().unwrap().len(), 1, "table gardée : {l}");
    attendre_que("livres ajoutés", || ids(b, &d.admin, None).len() == 6 && ids(b, &lea, None).contains(&A.into()));
    for (c, livre) in [(&d.admin, A), (&d.admin, B), (&d.admin, DEMONTE), (&lea, A)] {
        let r = b.cmd(c, "ouvrir_livre", json!({ "id": livre }));
        assert_eq!(r.statut, 200, "{livre} : {}", r.texte());
    }
    // Forme de la base là où sa table le permet : l'application Windows lit aussi ces livres.
    let sql = format!("SELECT file FROM {}.comicrust_books WHERE id = ?", d.cr.neuve());
    let fichier: Option<String> = d.cr.conn.exec_first(sql, (A,)).unwrap();
    assert_eq!(fichier.unwrap(), r"\\serveur\Partage\serie\A.cbz");
    let b = &d.b;
    b.ok(&d.admin, "migration_oublier", json!({ "id": id }));
    lancer(b, &d.admin, m);
    let e = finie(b, &d.admin);
    assert_eq!((&e["bilan"]["ajoutes"], &e["bilan"]["conserves"]), (&json!(0), &json!(6)), "{e}");
}
