//! Migrations (`docs/docker/API.md`, section 11.7).

use super::autonome::{analyser, changer_serie, finissant};
use super::*;

/// Bibliothèque personnelle de l'administrateur : dossier, trois livres, une liste, un avancement.
fn personnelle(d: &Decor) -> (String, String) {
    let (b, c) = (&d.b, d.admin.as_str());
    b.ok(c, "configurer_premier_demarrage", json!({ "choix": { "mode": "autonome" } }));
    b.ok(c, "ajouter_dossier", json!({ "chemin": b.chemin("bd") }));
    analyser(b, c);
    let (a, prive) = (finissant(b, c, "Serie/a.cbz"), finissant(b, c, "Prive/b.cbz"));
    assert_eq!(changer_serie(b, c, &a, "À moi"), 200);
    b.ok(c, "creer_liste", json!({ "demande": { "type": "lecture", "nom": "Ma liste", "livres": [prive, a] } }));
    lire_jusqu_a(b, c, &a, 1);
    (a, prive)
}

pub fn demande(source: Value, cible: Value, moi: bool, lignes: Value) -> Value {
    json!({ "source": source, "cible": cible, "correspondances": lignes,
            "options": { "listes": true, "dossiers": true, "avancement": if moi { "moi" } else { "aucun" } } })
}

pub fn etat(b: &Banc, c: &str) -> Value {
    b.ok(c, "migration_etat", json!({}))
}

pub fn finie(b: &Banc, c: &str) -> Value {
    attendre_que("fin de la copie", || {
        !["lecture", "copie", "verification"].contains(&etat(b, c)["etape"].as_str().unwrap())
    });
    etat(b, c)
}

pub fn lancer(b: &Banc, c: &str, demande: Value) -> String {
    b.ok(c, "migration_lancer", demande)["id"].as_str().unwrap().to_string()
}

fn sans_secret(b: &Banc) {
    let f = std::fs::read_to_string(b.chemin("data/serveur/migration.json")).unwrap();
    assert!(!f.contains(SECRET.as_str()));
    let droits = std::fs::metadata(b.chemin("data/serveur/migration.json")).unwrap().permissions().mode();
    assert_eq!(droits & 0o777, 0o600);
}

#[test]
fn personnelle_vers_mysql_et_retour() {
    let Some(mut d) = decor_neuf() else { return };
    let comicrack = d.comicrack();
    let (a, prive) = personnelle(&d);
    let bob = d.bob();
    let lea = d.b.compte_partage(&d.admin, "lea", &["bd/Serie"]);
    let mysql = json!({ "genre": "mysql", "connexion": d.cr.connexion_neuve() });
    let moi = json!({ "genre": "personnelle" });
    {
        let (b, c) = (&d.b, d.admin.as_str());
        for (s, cible) in [(&moi, &moi), (&moi, &json!({ "genre": "commune" })), (&json!({ "genre": "x" }), &mysql)] {
            assert_eq!(b.statut(c, "migration_apercu", demande(s.clone(), cible.clone(), true, json!([]))), 400);
        }
        let commune = json!({ "genre": "commune" });
        assert_eq!(b.statut(c, "migration_apercu", demande(commune, moi.clone(), true, json!([]))), 409);
        let vers = demande(moi.clone(), mysql.clone(), true, json!([]));
        assert_eq!(b.statut(&bob, "migration_apercu", vers.clone()), 400, "bob n'a pas de base personnelle");
        let v = b.ok(c, "migration_apercu", vers.clone());
        assert_eq!(
            (&v["source"]["livres"], &v["source"]["listes"], &v["source"]["dossiers"]),
            (&json!(3), &json!(1), &json!(1))
        );
        assert_eq!((&v["nature"], &v["bloque"], &v["cible"]["vide"]), (&json!("copie"), &json!(null), &json!(true)));
        assert_eq!((&v["source"]["description"], &v["chemins"]), (&json!("Bibliothèque personnelle"), &json!(null)));
        assert!(!v.to_string().contains(SECRET.as_str()));

        let mut flux = b.flux(&bob);
        let id = lancer(b, c, vers.clone());
        attendre(&mut flux, "event: migration-progression");
        let e = finie(b, c);
        assert_eq!((&e["etape"], &e["cibleGenre"], &e["id"]), (&json!("verifiee"), &json!("mysql"), &json!(id)), "{e}");
        assert_eq!((&e["bilan"]["livres"]["cible"], &e["bilan"]["lectures"]), (&json!(3), &json!(1)), "{e}");
        assert_eq!(e["peut"], json!(["basculer", "reprendre", "oublier"]));
        assert_eq!(etat(b, &bob), e, "vue par tous les administrateurs");
        sans_secret(b);
        assert_eq!(b.statut(c, "migration_lancer", vers), 409, "une à la fois");
        assert_eq!(b.statut(c, "migration_annuler", json!({ "id": id, "effacer": false })), 409);
        assert_eq!(b.statut(c, "migration_basculer", json!({ "id": "autre" })), 409);
        // La base en attente de bascule ne se règle pas à la main.
        assert_eq!(b.statut(c, "base_definir", d.demande_autonome(0)), 409);
        // Source changée depuis : reprendre d'abord.
        assert_eq!(changer_serie(b, c, &a, "Changée"), 200);
        lire_jusqu_a(b, c, &a, 0);
        let r = b.cmd(c, "migration_basculer", json!({ "id": id }));
        assert_eq!(r.statut, 409, "{}", r.texte());
        assert_eq!(etat(b, c)["etape"], "verifiee");
        b.ok(&bob, "migration_reprendre", json!({ "id": id }));
        assert_eq!(finie(b, c)["etape"], "verifiee");
        b.ok(c, "migration_basculer", json!({ "id": id, "ouverteAuxComptes": true }));
        assert_eq!(etat(b, c)["etape"], "terminee");
        let l = b.ok(c, "base_lire", json!({}));
        assert_eq!(
            (&l["cible"], &l["revision"], &l["ouverteAuxComptes"]),
            (&json!("autonome"), &json!(1), &json!(true))
        );
        assert_eq!(b.ok(c, "capacites", json!({}))["base"]["source"], "personnelle", "choix du compte gardé");
        d.choisir(c, "commune", "aucun");
        d.choisir(&bob, "commune", "aucun");
        d.choisir(&lea, "commune", "aucun");
        let f = livre(b, c, &a);
        assert_eq!((&f["serie"], &f["pageLue"]), (&json!("Changée"), &json!(2)), "{f}");
        assert_eq!(livre(b, &bob, &a)["pageLue"], json!(null));
        assert_eq!(ids(b, &lea, None), std::slice::from_ref(&a));
        assert!(b.ok(c, "arbre_listes", json!({})).to_string().contains("Ma liste"));
        assert_eq!(b.ok(c, "lister_dossiers", json!({})), json!([b.chemin("bd")]));
        b.ok(c, "migration_oublier", json!({ "id": id }));
        assert_eq!(etat(b, c), json!(null));
        assert_eq!(livres(b, c, None).len(), 3, "oublier une migration terminée n'efface rien");

        // Retour vers la base personnelle, avec l'avancement et les changements faits en commun.
        assert_eq!(changer_serie(b, &bob, &prive, "En commun"), 200);
        lire_jusqu_a(b, c, &prive, 2);
        let retour = demande(json!({ "genre": "commune" }), moi.clone(), true, json!([]));
        let v = b.ok(c, "migration_apercu", retour.clone());
        assert!(v["avertissements"][0].as_str().unwrap().contains("remplacée"), "{v}");
        let id = lancer(b, c, retour);
        let e = finie(b, c);
        assert_eq!((&e["etape"], &e["cibleGenre"]), (&json!("verifiee"), &json!("personnelle")), "{e}");
        assert_eq!(b.statut(&bob, "migration_basculer", json!({ "id": id })), 403, "base d'un autre compte");
        b.ok(c, "migration_basculer", json!({ "id": id }));
        assert_eq!(b.ok(c, "ouvrir_bibliotheque", json!({}))["nbLivres"], 3);
        assert_eq!(b.ok(c, "capacites", json!({}))["base"]["source"], "personnelle");
        let (x, y) = (livre(b, c, &a), livre(b, c, &prive));
        assert_eq!((&x["pageLue"], &y["pageLue"], &y["serie"]), (&json!(2), &json!(3), &json!("En commun")));
        let garde = std::fs::read_dir(b.profil("alice")).unwrap().flatten().map(|e| e.file_name());
        assert!(garde.into_iter().any(|n| n.to_string_lossy().starts_with("comicrust.avant-")), "ancien fichier gardé");
        assert_eq!(livres(b, &bob, None).len(), 3, "la commune reste en service");
    }
    assert_eq!(d.lus_en_base(), 0, "aucun avancement dans la base commune");
    assert_eq!(d.comicrack(), comicrack);
}

/// Import de la base ComicRack en service : chacun garde l'avancement qu'il voyait, chemins du conteneur.
#[test]
fn base_comicrack_vers_base_de_comicrust() {
    let Some(mut d) = Decor::commun("comicrack").filter(|d| d.cr.neuve.is_some()) else { return };
    let comicrack = d.comicrack();
    let bob = d.bob();
    d.choisir(&bob, "commune", "aucun");
    let lea = d.lea();
    lire_jusqu_a(&d.b, &lea, A, 2);
    let mysql = json!({ "genre": "mysql", "connexion": d.cr.connexion_neuve() });
    let vers = demande(json!({ "genre": "commune" }), mysql, true, d.lignes());
    let b = &d.b;
    // Lancée par bob, qui ne suit pas ComicRack.
    let v = b.ok(&bob, "migration_apercu", vers.clone());
    assert_eq!((&v["nature"], &v["chemins"]["sansCorrespondance"]), (&json!("import"), &json!(1)), "{v}");
    let id = lancer(b, &bob, vers);
    let e = finie(b, &bob);
    assert_eq!(e["etape"], "verifiee", "{e}");
    assert_eq!((&e["bilan"]["sansCorrespondance"], &e["bilan"]["lectures"]), (&json!(1), &json!(0)), "{e}");
    b.ok(&bob, "migration_basculer", json!({ "id": id }));
    let l = b.ok(&d.admin, "base_lire", json!({}));
    assert_eq!((&l["cible"], &l["correspondances"]), (&json!("autonome"), &json!([])));
    assert_eq!(l["ouverteAuxComptes"], json!(true), "ouverture gardée");
    for c in [&d.admin, &bob, &lea] {
        b.ok(c, "ouvrir_bibliotheque", json!({}));
    }
    let vus = [&d.admin, &bob, &lea].map(|c| livre(b, c, A)["pageLue"].clone());
    assert_eq!(vus, [json!(2), json!(null), json!(3)]);
    let fichier = livre(b, &d.admin, A)["fichier"].clone();
    assert!(fichier.as_str().unwrap().eq_ignore_ascii_case(&b.chemin("bd/Serie/a.cbz")), "{fichier}");
    assert_eq!(ids(b, &lea, None), [A, ABSENT]);
    assert_eq!(ids(b, &lea, Some("L-MIXTE")), [A], "listes de ComicDb.xml reprises");
    b.ok(&lea, "ouvrir_livre", json!({ "id": A }));
    assert_eq!(d.comicrack(), comicrack);
    assert_eq!(d.lus_en_base(), 0);

    // ComicRack a un livre de plus : fusion dans la base commune.
    let neuf = "aaaaaaaa-0000-0000-0000-000000000009";
    let lu = "<PageCount>3</PageCount><CurrentPage>1</CurrentPage><LastPageRead>1</LastPageRead><Opened>2026-12-02T10:00:00+01:00</Opened>";
    d.cr.ecrire(neuf, &fiche(neuf, r"\\SERVEUR\partage\Serie\neuf.cbz", lu));
    cbz(Path::new(&d.b.chemin("bd/Serie/neuf.cbz")));
    let b = &d.b;
    let source = json!({ "genre": "comicrack", "connexion": d.cr.connexion(), "comicdb": null });
    let mut fusion = demande(source, json!({ "genre": "commune" }), true, d.lignes());
    assert_eq!(b.statut(&bob, "migration_lancer", fusion.clone()), 400, "à confirmer");
    fusion["confirmerFusion"] = json!(true);
    lancer(b, &bob, fusion);
    let e = finie(b, &bob);
    assert_eq!((&e["etape"], &e["cibleGenre"]), (&json!("terminee"), &json!("commune")), "{e}");
    assert_eq!(e["bilan"]["ajoutes"], json!(1), "{e}");
    attendre_que("livre ajouté chez lea", || ids(b, &lea, None).contains(&neuf.to_string()));
    assert_eq!(livre(b, &bob, neuf)["pageLue"], json!(2), "avancement pris par bob");
    assert_eq!(livre(b, &lea, neuf)["pageLue"], json!(null));
    assert_eq!(d.lus_en_base(), 0);
}

/// Import de ComicRack dans une bibliothèque personnelle déjà remplie.
#[test]
fn comicrack_vers_personnelle() {
    let Some(mut d) = decor_neuf() else { return };
    let comicrack = d.comicrack();
    let (a, _) = personnelle(&d);
    let b = &d.b;
    let c = d.admin.as_str();
    let source = json!({ "genre": "comicrack", "connexion": d.cr.connexion(),
                         "comicdb": b.chemin("bd/comicrack/ComicDb.xml") });
    let vers = demande(source, json!({ "genre": "personnelle" }), true, d.lignes());
    let id = lancer(b, c, vers);
    let e = finie(b, c);
    assert_eq!((&e["etape"], &e["nature"]), (&json!("verifiee"), &json!("import")), "{e}");
    assert_eq!(livres(b, c, None).len(), 3, "rien ne change avant la bascule");
    b.ok(c, "migration_basculer", json!({ "id": id }));
    b.ok(c, "ouvrir_bibliotheque", json!({}));
    let tous = ids(b, c, None);
    assert!(tous.contains(&ABSENT.to_string()) && tous.len() == 7, "deux fichiers déjà connus : {tous:?}");
    let noms = b.ok(c, "arbre_listes", json!({})).to_string();
    assert!(noms.contains("Ma liste") && noms.contains("Mixte"));
    let lu = [&a, A].iter().any(|id| b.cmd(c, "detail_livre", json!({ "id": id })).texte().contains("\"pageLue\":2"));
    assert!(lu);
    assert_eq!(d.comicrack(), comicrack);
}

/// Annulation, panne de MySQL et redémarrage du serveur pendant la copie.
#[test]
fn copie_arretee_puis_reprise() {
    let Some(mut d) = decor_neuf() else { return };
    let mut lot = Vec::new();
    for i in 0..6000 {
        let id = format!("bbbbbbbb-0000-0000-0000-{i:012}");
        let xml = fiche(&id, &format!(r"\\SERVEUR\partage\Lot\{i}.cbz"), "<PageCount>3</PageCount>");
        lot.push((id, xml));
    }
    d.cr.conn.query_drop("START TRANSACTION").unwrap();
    d.cr.conn.exec_batch("INSERT INTO comics VALUES (?, 1, ?)", lot).unwrap();
    d.cr.conn.query_drop("COMMIT").unwrap();
    let comicrack = d.comicrack();
    let source = json!({ "genre": "comicrack", "connexion": d.cr.connexion(), "comicdb": null });
    let cible = json!({ "genre": "mysql", "connexion": d.cr.connexion_neuve() });
    let vers = demande(source, cible, false, d.lignes());
    let en_copie = |b: &Banc, c: &str| {
        attendre_que("copie commencée", || {
            let e = etat(b, c);
            e["etape"] == "copie" && e["fait"].as_u64().unwrap() > 200 || e["etape"] == "verifiee"
        });
        assert_eq!(etat(b, c)["etape"], "copie", "copie trop rapide pour ce test");
    };

    // Annulée, copie gardée, puis effacée par « oublier ».
    let id = lancer(&d.b, &d.admin, vers.clone());
    en_copie(&d.b, &d.admin);
    assert_eq!(d.b.statut(&d.admin, "base_definir", d.demande(0)), 409, "réglage pendant une copie");
    assert_eq!(d.b.statut(&d.admin, "migration_oublier", json!({ "id": id })), 409);
    d.b.ok(&d.admin, "migration_annuler", json!({ "id": id, "effacer": false }));
    let e = finie(&d.b, &d.admin);
    assert_eq!((&e["etape"], &e["peut"]), (&json!("annulee"), &json!(["reprendre", "oublier"])), "{e}");
    let n = |d: &mut Decor| -> u64 {
        d.cr.conn.query_first(format!("SELECT COUNT(*) FROM {}.comicrust_books", d.cr.neuve())).unwrap().unwrap()
    };
    assert!(n(&mut d) > 0);
    d.b.ok(&d.admin, "migration_oublier", json!({ "id": id }));
    assert_eq!(n(&mut d), 0);
    // Annulée et effacée d'un coup.
    let id = lancer(&d.b, &d.admin, vers.clone());
    en_copie(&d.b, &d.admin);
    d.b.ok(&d.admin, "migration_annuler", json!({ "id": id, "effacer": true }));
    assert_eq!(finie(&d.b, &d.admin)["etape"], "annulee");
    assert_eq!(n(&mut d), 0);
    d.b.ok(&d.admin, "migration_oublier", json!({ "id": id }));

    // MySQL coupé.
    let id = lancer(&d.b, &d.admin, vers);
    en_copie(&d.b, &d.admin);
    d.cr.relais.couper();
    let e = finie(&d.b, &d.admin);
    assert_eq!(e["etape"], "interrompue", "{e}");
    assert!(e["message"].is_string() && !e.to_string().contains(SECRET.as_str()), "{e}");
    let r = d.b.cmd(&d.admin, "migration_oublier", json!({ "id": id }));
    assert_eq!(r.statut, 503, "la copie ne peut pas être effacée : {}", r.texte());
    assert_eq!(etat(&d.b, &d.admin)["etape"], "interrompue");
    d.cr.relais.retablir();
    d.b.ok(&d.admin, "migration_reprendre", json!({ "id": id }));
    // Serveur redémarré pendant la reprise.
    attendre_que("reprise", || etat(&d.b, &d.admin)["etape"] != "lecture");
    let Decor { b, cr, .. } = d;
    let b = b.relancer();
    let admin = Banc::cookie(&b.connexion("alice", MDP));
    d = Decor { b, cr, admin };
    let e = etat(&d.b, &d.admin);
    assert_eq!((&e["etape"], &e["id"]), (&json!("interrompue"), &json!(id)), "jamais reprise d'office : {e}");
    sans_secret(&d.b);
    d.b.ok(&d.admin, "migration_reprendre", json!({ "id": id }));
    let e = finie(&d.b, &d.admin);
    assert_eq!((&e["etape"], &e["bilan"]["livres"]["cible"]), (&json!("verifiee"), &json!(6006)), "{e}");
    d.b.ok(&d.admin, "migration_basculer", json!({ "id": id }));
    d.choisir(&d.admin, "commune", "aucun");
    assert_eq!(d.b.ok(&d.admin, "ouvrir_bibliotheque", json!({}))["nbLivres"], 6006);
    assert_eq!(livre(&d.b, &d.admin, A)["pageLue"], json!(null), "avancement non demandé");
    assert_eq!(d.comicrack(), comicrack);
}

/// Base personnelle pendant sa copie : lisible, pas modifiable. L'analyse en cours empêche la migration.
#[test]
fn base_personnelle_pendant_sa_copie() {
    let Some(d) = decor_neuf() else { return };
    let (a, _) = personnelle(&d);
    let (b, c) = (&d.b, d.admin.as_str());
    let vers = demande(
        json!({ "genre": "personnelle" }),
        json!({ "genre": "mysql", "connexion": d.cr.connexion_neuve() }),
        true,
        json!([]),
    );
    // Le verrou de la base cible est pris par un autre serveur : la copie s'arrête, reprenable.
    let verrou = d.verrou_long().unwrap();
    let id = lancer(b, c, vers);
    let e = finie(b, c);
    assert!(["echec", "interrompue"].contains(&e["etape"].as_str().unwrap()), "{e}");
    drop(verrou);
    assert_eq!(changer_serie(b, c, &a, "Libre"), 200, "pas de copie en cours");
    std::thread::scope(|s| {
        let fil = s.spawn(|| {
            // Refusée pendant la copie, permise après : jamais perdue en silence.
            let mut vus = Vec::new();
            while etat(b, c)["etape"] != "verifiee" {
                vus.push((changer_serie(b, c, &a, "Pendant"), b.statut(c, "detail_livre", json!({ "id": a }))));
            }
            vus
        });
        b.ok(c, "migration_reprendre", json!({ "id": id }));
        for (ecriture, lecture) in fil.join().unwrap() {
            assert!([200, 409].contains(&ecriture) && lecture == 200);
        }
    });
    let serie = livre(b, c, &a)["serie"].clone();
    if b.statut(c, "migration_basculer", json!({ "id": id })) == 409 {
        b.ok(c, "migration_reprendre", json!({ "id": id }));
        assert_eq!(finie(b, c)["etape"], "verifiee");
        b.ok(c, "migration_basculer", json!({ "id": id }));
    }
    d.choisir(c, "commune", "aucun");
    assert_eq!(livre(b, c, &a)["serie"], serie);
}
