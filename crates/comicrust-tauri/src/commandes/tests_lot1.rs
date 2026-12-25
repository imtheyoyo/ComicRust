//! Lot 1 du portage : familles `application`, `bibliotheque`, `scan` et `traduction`. Pour chaque
//! commande portable : appel du registre (arguments JSON en camelCase) == appel direct de la
//! fonction neutre. Modèle : `themes_identiques_via_le_registre` dans `tests_registre.rs`.

use super::emetteur::Emetteur;
use super::registre::chercher;
use super::services::Services;
use super::{application, bibliotheque, scan, traduction};
use crate::biblio::{ChoixPremierDemarrage, RequeteLivres};
use crate::reglages::{Mode, PreferencesVue, ReglagesAnalyse};
use comicrust_core::db::ComicDatabase;
use comicrust_core::library::LibraryBook;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Recus = Arc<Mutex<Vec<(String, Value)>>>;

/// Services de test dont les événements sont rangés dans le `Vec` rendu.
fn services_avec_evenements() -> (tempfile::TempDir, Services, Recus, Emetteur) {
    let tmp = tempfile::tempdir().unwrap();
    let recus: Recus = Arc::default();
    let r = recus.clone();
    let emetteur = Emetteur::nouveau(move |nom, charge| r.lock().unwrap().push((nom.to_string(), charge)));
    let s = Services::assembler(tmp.path().join("data"), tmp.path().join("app"), &emetteur);
    (tmp, s, recus, emetteur)
}

fn services() -> (tempfile::TempDir, Services) {
    let (tmp, s, _, _) = services_avec_evenements();
    (tmp, s)
}

fn appeler_avec(s: &Services, e: &Emetteur, nom: &str, args: Value) -> Result<Value, String> {
    chercher(nom).unwrap_or_else(|| panic!("{nom} absente du registre")).appeler(s, e, args)
}

fn appeler(s: &Services, nom: &str, args: Value) -> Result<Value, String> {
    appeler_avec(s, &Emetteur::muet(), nom, args)
}

fn json_de<T: serde::Serialize>(r: Result<T, String>) -> Result<Value, String> {
    r.map(|v| serde_json::to_value(v).unwrap())
}

fn biblio_de_test(s: &Services, n: usize) {
    let livres = (0..n)
        .map(|i| LibraryBook {
            id: format!("id-{i}"),
            file: Some(format!("/BD/id-{i}.cbz")),
            series: Some(format!("Série {}", i % 3)),
            number: Some((i / 3 + 1).to_string()),
            page_count: Some(20),
            ..Default::default()
        })
        .collect();
    s.biblio.installer(Mode::Autonome, ComicDatabase::from_books(livres), None);
}

fn requete() -> Value {
    json!({ "tri": "serie", "sensTri": "asc", "groupe": "serie", "debut": 0, "nombre": 50 })
}

#[test]
fn application_identique_via_le_registre() {
    let (_tmp, s) = services();
    let direct = serde_json::to_value(application::infos::executer(&s.data).unwrap()).unwrap();
    assert_eq!(appeler(&s, "infos", Value::Null).unwrap(), direct);
    assert_eq!(direct["version"], env!("CARGO_PKG_VERSION"));
    assert!(!chercher("infos").unwrap().asynchrone, "infos reste sync (fil principal)");

    let direct = json_de(application::lire_preferences_vue::executer(&s.data));
    assert_eq!(appeler(&s, "lire_preferences_vue", json!({})), direct);

    // Écriture par le registre (camelCase), relue par l'appel direct.
    let via =
        appeler(&s, "enregistrer_preferences_vue", json!({ "preferences": { "tri": "serie", "sensTri": "desc" } }))
            .unwrap();
    let relu = serde_json::to_value(application::lire_preferences_vue::executer(&s.data).unwrap()).unwrap();
    assert_eq!(via, relu);
    assert_eq!(via["sensTri"], "desc");
    let direct = json_de(application::enregistrer_preferences_vue::executer(&s.data, PreferencesVue::default()));
    assert_eq!(appeler(&s, "enregistrer_preferences_vue", json!({ "preferences": {} })), direct);
    assert!(appeler(&s, "enregistrer_preferences_vue", json!({})).unwrap_err().contains("enregistrer_preferences_vue"));
}

#[test]
fn bibliotheque_lecture_identique_via_le_registre() {
    let (_tmp, s) = services();
    biblio_de_test(&s, 12);
    let req: RequeteLivres = serde_json::from_value(requete()).unwrap();
    let direct = json_de(bibliotheque::lister_livres::executer(&s.biblio, req));
    assert_eq!(appeler(&s, "lister_livres", json!({ "requete": requete() })), direct);
    assert_eq!(direct.as_ref().unwrap()["total"], 12);

    let req: RequeteLivres = serde_json::from_value(requete()).unwrap();
    let direct = json_de(bibliotheque::lister_piles::executer(&s.biblio, req));
    assert_eq!(appeler(&s, "lister_piles", json!({ "requete": requete() })), direct);
    assert!(direct.is_ok());

    let direct = json_de(bibliotheque::detail_livre::executer(&s.biblio, &s.lecteur, "id-1".into()));
    assert_eq!(appeler(&s, "detail_livre", json!({ "id": "id-1" })), direct);
    assert_eq!(direct.unwrap()["id"], "id-1");
    let erreur = bibliotheque::detail_livre::executer(&s.biblio, &s.lecteur, "inconnu".into()).unwrap_err();
    assert_eq!(appeler(&s, "detail_livre", json!({ "id": "inconnu" })).unwrap_err(), erreur);

    let direct = json_de(bibliotheque::etat_base::executer(&s.biblio));
    assert_eq!(appeler(&s, "etat_base", Value::Null), direct);
    let direct = json_de(bibliotheque::reessayer_base::executer(&s.surveillance));
    assert_eq!(appeler(&s, "reessayer_base", json!({})), direct);

    let direct = json_de(bibliotheque::lire_connexions_mysql::executer(&s.data));
    assert_eq!(appeler(&s, "lire_connexions_mysql", Value::Null), direct);
    assert!(direct.is_ok());

    // Arguments manquants : erreur de texte, pas de panique.
    assert!(appeler(&s, "lister_livres", json!({})).unwrap_err().contains("lister_livres"));
}

#[test]
fn bibliotheque_ouverture_et_dossiers_via_le_registre() {
    let (tmp, s) = services();
    // Sans choix enregistré : premier démarrage, même état que l'appel direct.
    let direct = json_de(bibliotheque::ouvrir_bibliotheque::executer(&s.biblio, &s.scripts));
    assert_eq!(appeler(&s, "ouvrir_bibliotheque", Value::Null), direct);
    assert_eq!(direct.unwrap()["premierDemarrage"], true);

    // Premier démarrage autonome (SQLite) par le registre, puis dossiers surveillés.
    let etat = appeler(&s, "configurer_premier_demarrage", json!({ "choix": { "mode": "autonome" } })).unwrap();
    assert_eq!(etat["premierDemarrage"], false, "{etat}");
    let choix: ChoixPremierDemarrage = serde_json::from_value(json!({ "mode": "autonome" })).unwrap();
    let direct = json_de(bibliotheque::configurer_premier_demarrage::executer(&s.biblio, &s.scripts, choix));
    assert_eq!(direct.unwrap()["mode"], etat["mode"]);

    let bd = tmp.path().join("bd");
    std::fs::create_dir_all(&bd).unwrap();
    let chemin = bd.display().to_string();
    assert_eq!(appeler(&s, "lister_dossiers", Value::Null).unwrap(), json!([]));
    let via = appeler(&s, "ajouter_dossier", json!({ "chemin": chemin })).unwrap();
    assert_eq!(via.as_array().unwrap().len(), 1);
    assert_eq!(json_de(bibliotheque::lister_dossiers::executer(&s.biblio)).unwrap(), via);
    let erreur = bibliotheque::ajouter_dossier::executer(&s.biblio, "/introuvable/xyz".into()).unwrap_err();
    assert_eq!(appeler(&s, "ajouter_dossier", json!({ "chemin": "/introuvable/xyz" })).unwrap_err(), erreur);
    assert_eq!(appeler(&s, "retirer_dossier", json!({ "chemin": chemin })).unwrap(), json!([]));
    assert_eq!(json_de(bibliotheque::retirer_dossier::executer(&s.biblio, chemin)).unwrap(), json!([]));

    // Mode autonome refuse un dossier vide ; les chemins sont déclarés pour le futur bac à sable.
    assert!(appeler(&s, "ajouter_dossier", json!({ "chemin": "" })).is_err());
    assert_eq!(chercher("ajouter_dossier").unwrap().chemins.len(), 1);
}

#[test]
fn bibliotheque_mysql_via_le_registre() {
    let (_tmp, s) = services();
    // Paramètres incomplets : même erreur d'arguments par le registre, sans connexion.
    assert!(appeler(&s, "test_connexion_mysql", json!({ "cible": "autonome" })).unwrap_err().contains("arguments"));
    // Mode ComicRack sans `mysql` : erreur du service, identique à l'appel direct.
    let choix: crate::connexion::ChoixMysql = serde_json::from_value(json!({ "mode": "comicrack" })).unwrap();
    let direct = json_de(bibliotheque::configurer_mysql::executer(&s.biblio, &s.scripts, choix));
    let via = appeler(&s, "configurer_mysql", json!({ "choix": { "mode": "comicrack" } }));
    assert_eq!(via, direct);
    assert!(via.is_err());
    // Connexion réelle seulement si le serveur de test est configuré (variable COMICRUST_TEST_MYSQL).
    if std::env::var("COMICRUST_TEST_MYSQL").is_ok() {
        let args = json!({ "cible": "comicrack", "parametres": {
            "serveur": "127.0.0.1", "port": 1, "utilisateur": "x", "motDePasse": "x", "base": "x" } });
        let parametres = serde_json::from_value(args["parametres"].clone()).unwrap();
        let direct = json_de(bibliotheque::test_connexion_mysql::executer(
            &s.data,
            crate::connexion::CibleTest::Comicrack,
            parametres,
        ));
        assert_eq!(appeler(&s, "test_connexion_mysql", args), direct);
        assert!(direct.is_err());
    }
}

/// Attend un événement de `recus` ; panique après 20 s.
fn attendre(recus: &Recus, nom: &str) {
    let debut = Instant::now();
    while !recus.lock().unwrap().iter().any(|(n, _)| n == nom) {
        assert!(debut.elapsed() < Duration::from_secs(20), "événement {nom} non reçu : {:?}", recus.lock().unwrap());
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn scan_identique_via_le_registre() {
    let (tmp, s, recus, emetteur) = services_avec_evenements();
    // Réglages « Analyse et suivi ».
    let direct = json_de(scan::lire_reglages_analyse::executer(&s.biblio));
    assert_eq!(appeler(&s, "lire_reglages_analyse", Value::Null), direct);
    let via = appeler(&s, "enregistrer_reglages_analyse", json!({ "reglages": {} })).unwrap();
    let direct = json_de(scan::enregistrer_reglages_analyse::executer(&s.biblio, ReglagesAnalyse::default()));
    assert_eq!(Ok(via), direct);

    // Sans bibliothèque : mêmes erreurs / valeurs que l'appel direct.
    assert_eq!(appeler(&s, "arreter_scan", Value::Null).unwrap(), json!(false));
    assert_eq!(scan::arreter_scan::executer(&s.biblio), Ok(false));
    assert_eq!(
        appeler(&s, "lancer_scan", Value::Null).unwrap_err(),
        scan::lancer_scan::executer(&s.biblio, &s.scripts, &emetteur).unwrap_err()
    );
    assert_eq!(
        appeler(&s, "lancer_scan_auto", Value::Null),
        json_de(scan::lancer_scan_auto::executer(&s.biblio, &s.scripts, &emetteur))
    );

    // Bibliothèque autonome + un dossier : l'analyse émet `scan-termine` par l'émetteur.
    appeler(&s, "configurer_premier_demarrage", json!({ "choix": { "mode": "autonome" } })).unwrap();
    let bd = tmp.path().join("bd");
    std::fs::create_dir_all(&bd).unwrap();
    appeler(&s, "ajouter_dossier", json!({ "chemin": bd.display().to_string() })).unwrap();
    recus.lock().unwrap().clear();
    assert_eq!(appeler_avec(&s, &emetteur, "lancer_scan", json!({})).unwrap(), Value::Null);
    attendre(&recus, "scan-termine");
    assert!(recus.lock().unwrap().iter().all(|(n, _)| n.starts_with("scan-")), "{:?}", recus.lock().unwrap());
    // Laisser le fil d'analyse se terminer avant de relancer.
    let debut = Instant::now();
    while appeler(&s, "lancer_scan", Value::Null).is_err() && debut.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(20));
    }
    attendre(&recus, "scan-termine");
    assert_eq!(appeler_avec(&s, &emetteur, "arreter_scan", json!({})).map(|_| ()), Ok(()));
    // L'analyse automatique n'est refusée que tant qu'une analyse tourne encore.
    let debut = Instant::now();
    while appeler_avec(&s, &emetteur, "lancer_scan_auto", json!({})).is_err() {
        assert!(debut.elapsed() < Duration::from_secs(20), "analyse automatique toujours refusée");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(chercher("lancer_scan").unwrap().asynchrone && !chercher("arreter_scan").unwrap().asynchrone);
}

#[test]
fn traduction_identique_via_le_registre() {
    let (_tmp, s) = services();
    biblio_de_test(&s, 1);
    let direct = json_de(traduction::lire_reglages_traduction::executer(&s.scripts));
    assert_eq!(appeler(&s, "lire_reglages_traduction", Value::Null), direct);
    assert!(direct.is_ok());

    // Écriture : clés en camelCase (`cleDeepl`), jamais renvoyées.
    let via = appeler(
        &s,
        "enregistrer_reglages_traduction",
        json!({ "reglages": { "actif": true, "service": "deepl" }, "cleDeepl": "secret-essai", "cleGoogle": null }),
    )
    .unwrap();
    assert!(!via.to_string().contains("secret-essai"), "la clé ne doit jamais ressortir : {via}");
    // Hors Windows, aucun coffre : la clé n'est pas relue (`deeplDefinie`), le reste l'est.
    let relu = json_de(traduction::lire_reglages_traduction::executer(&s.scripts)).unwrap();
    assert_eq!((&via["actif"], &via["service"]), (&relu["actif"], &relu["service"]));
    assert_eq!(relu["actif"], true);
    let direct = json_de(traduction::enregistrer_reglages_traduction::executer(
        &s.scripts,
        traduction::EntreeTraduction::default(),
        None,
        None,
    ));
    assert_eq!(appeler(&s, "enregistrer_reglages_traduction", json!({ "reglages": {} })), direct);

    // Sans clé enregistrée : même erreur (texte français) que l'appel direct, sans réseau.
    let (_t2, s2) = services();
    biblio_de_test(&s2, 1);
    let direct = json_de(traduction::tester_traduction::executer(&s2.scripts));
    assert!(direct.is_err(), "sans clé, le test échoue : {direct:?}");
    assert_eq!(appeler(&s2, "tester_traduction", Value::Null), direct);
}
