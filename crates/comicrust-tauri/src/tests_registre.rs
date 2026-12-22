//! Registre des commandes neutres (`commandes/`) : conformité avec `commandes.txt` et
//! `generate_handler!`, et appel d'une commande **sans Tauri ni fenêtre**, avec des `Services` de
//! test (même résultat JSON que l'appel direct de la fonction neutre).
//!
//! Chaque commande de `commandes.txt` est soit dans le registre, soit dans `commandes/tauri_seul.txt`
//! (liste explicite et documentée, une raison par commande : rien n'est oublié en silence). Recette de portage :
//! `commandes/mod.rs`.

use crate::biblio::Biblio;
use crate::commandes::emetteur::Emetteur;
use crate::commandes::registre::{chercher, registre, ModeChemin};
use crate::commandes::services::Services;
use crate::commandes::{jauges_vue, themes};
use crate::reglages::Mode;
use crate::tests_permissions::{chemins_du_gestionnaire, commandes_declarees, racine};
use comicrust_core::db::ComicDatabase;
use comicrust_core::library::LibraryBook;
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// Lignes `nom : raison` de `commandes/tauri_seul.txt` (commentaires `#` et lignes vides ignorés).
fn lignes_tauri_seul() -> Vec<(String, String)> {
    let texte =
        std::fs::read_to_string(racine().join("src/commandes/tauri_seul.txt")).expect("tauri_seul.txt illisible");
    texte
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| match l.split_once(':') {
            Some((nom, raison)) => (nom.trim().to_string(), raison.trim().to_string()),
            None => (l.to_string(), String::new()),
        })
        .collect()
}

/// Commandes « Tauri seul » (sans leur raison).
fn tauri_seul() -> Vec<String> {
    lignes_tauri_seul().into_iter().map(|(n, _)| n).collect()
}

fn noms_du_registre() -> Vec<String> {
    registre().iter().map(|d| d.nom.to_string()).collect()
}

fn sans_doublon(nom: &str, liste: &[String]) {
    let ensemble: BTreeSet<_> = liste.iter().collect();
    assert_eq!(ensemble.len(), liste.len(), "{nom} : doublon");
}

fn snake_vers_camel(s: &str) -> String {
    let mut sortie = String::new();
    let mut majuscule = false;
    for c in s.chars() {
        if c == '_' {
            majuscule = true;
        } else if majuscule {
            sortie.extend(c.to_uppercase());
            majuscule = false;
        } else {
            sortie.push(c);
        }
    }
    sortie
}

#[test]
fn registre_sans_doublon_et_dans_commandes_txt() {
    let noms = noms_du_registre();
    sans_doublon("registre", &noms);
    let declarees: BTreeSet<String> = commandes_declarees().into_iter().collect();
    let inconnues: Vec<_> = noms.iter().filter(|n| !declarees.contains(*n)).collect();
    assert!(inconnues.is_empty(), "commandes du registre absentes de commandes.txt : {inconnues:?}");
}

#[test]
fn chaque_commande_est_dans_le_registre_ou_tauri_seul() {
    let declarees = commandes_declarees();
    let portees = noms_du_registre();
    let restantes = tauri_seul();
    sans_doublon("tauri_seul.txt", &restantes);
    let d: BTreeSet<_> = declarees.iter().cloned().collect();
    let p: BTreeSet<_> = portees.iter().cloned().collect();
    let r: BTreeSet<_> = restantes.iter().cloned().collect();
    let both: Vec<_> = p.intersection(&r).collect();
    assert!(both.is_empty(), "commandes portées mais encore dans tauri_seul.txt (à retirer) : {both:?}");
    let union: BTreeSet<_> = p.union(&r).cloned().collect();
    let oubliees: Vec<_> = d.difference(&union).collect();
    let inconnues: Vec<_> = union.difference(&d).collect();
    assert!(
        oubliees.is_empty(),
        "commandes ni dans le registre ni dans tauri_seul.txt (oubli silencieux) : {oubliees:?}"
    );
    assert!(inconnues.is_empty(), "noms absents de commandes.txt (registre ou tauri_seul.txt) : {inconnues:?}");
}

/// Liste « Tauri seul » documentée : chaque ligne a sa raison, et les entrées de `generate_handler!`
/// qui ne viennent pas du registre sont exactement celles de la liste (ni une de plus, ni une de moins).
#[test]
fn commandes_tauri_seul_documentees_et_exactes() {
    for (nom, raison) in lignes_tauri_seul() {
        assert!(raison.len() >= 10, "{nom} : raison « Tauri seul » manquante dans tauri_seul.txt");
    }
    let source = std::fs::read_to_string(racine().join("src/app.rs")).unwrap();
    let hors_registre: BTreeSet<String> = chemins_du_gestionnaire(&source)
        .iter()
        .filter(|c| !c.starts_with("crate::commandes::"))
        .map(|c| c.rsplit("::").next().unwrap().to_string())
        .collect();
    let attendu: BTreeSet<String> = tauri_seul().into_iter().collect();
    assert_eq!(hors_registre, attendu, "generate_handler! (hors registre) et tauri_seul.txt diffèrent");
}

/// Une commande portée a son enveloppe `crate::commandes::<famille>::<nom>` dans `generate_handler!`
/// et réciproquement : aucune enveloppe orpheline, aucune commande du registre oubliée du gestionnaire.
#[test]
fn registre_et_gestionnaire_concordent() {
    let source = std::fs::read_to_string(racine().join("src/app.rs")).unwrap();
    let chemins = chemins_du_gestionnaire(&source);
    let du_registre: Vec<(String, String)> = chemins
        .iter()
        .filter_map(|c| c.strip_prefix("crate::commandes::"))
        .map(|c| {
            let (famille, nom) = c.split_once("::").expect("chemin crate::commandes::<famille>::<nom>");
            (famille.to_string(), nom.to_string())
        })
        .collect();
    let noms: Vec<String> = du_registre.iter().map(|(_, n)| n.clone()).collect();
    sans_doublon("generate_handler! (commandes portées)", &noms);
    let attendu: BTreeSet<_> = noms_du_registre().into_iter().collect();
    let present: BTreeSet<_> = noms.iter().cloned().collect();
    assert_eq!(present, attendu, "generate_handler! (chemins crate::commandes::…) et registre diffèrent");
    for (famille, nom) in &du_registre {
        let d = chercher(nom).unwrap();
        assert_eq!(d.famille, famille, "{nom} : famille du registre et module de l'enveloppe diffèrent");
    }
}

#[test]
fn metadonnees_coherentes() {
    assert!(registre().len() >= 9, "registre trop petit : {}", registre().len());
    for d in registre() {
        assert!(!d.famille.is_empty(), "{} : famille vide", d.nom);
        let arguments: BTreeSet<String> = d.arguments.iter().map(|a| snake_vers_camel(a)).collect();
        for c in d.chemins {
            assert!(
                arguments.contains(c.nom),
                "{} : chemin « {} » n'est pas un argument ({arguments:?})",
                d.nom,
                c.nom
            );
            assert!(matches!(c.mode, ModeChemin::Lecture | ModeChemin::Ecriture));
        }
    }
    assert_eq!(snake_vers_camel("type_critere"), "typeCritere");
    let d = chercher("importer_theme").unwrap();
    assert!(d.ecrit && !d.local && d.asynchrone && d.arguments == ["nom", "css"]);
    assert!(chercher("reveler_dossier_themes").unwrap().local);
    assert!(!chercher("charger_theme").unwrap().ecrit);
}

/// Services de test : dossier de données temporaire, émetteur qui range les événements.
fn services() -> (tempfile::TempDir, Services) {
    let tmp = tempfile::tempdir().unwrap();
    let s = Services::assembler(tmp.path().join("data"), tmp.path().join("app"), &Emetteur::muet());
    (tmp, s)
}

fn appeler(s: &Services, nom: &str, args: Value) -> Result<Value, String> {
    chercher(nom).unwrap_or_else(|| panic!("{nom} absente du registre")).appeler(s, &Emetteur::muet(), args)
}

#[test]
fn themes_identiques_via_le_registre() {
    let (_tmp, s) = services();
    let direct = serde_json::to_value(themes::lister_themes::executer(&s.data).unwrap()).unwrap();
    assert_eq!(appeler(&s, "lister_themes", Value::Null).unwrap(), direct, "lister_themes");
    assert_eq!(appeler(&s, "lister_themes", json!({})).unwrap(), direct, "arguments {{}}");
    let id = direct[0]["id"].as_str().expect("au moins un thème livré").to_string();
    // Arguments en camelCase comme `invoke` (un seul mot ici) ; résultat structuré.
    let direct = serde_json::to_value(themes::charger_theme::executer(&s.data, id.clone()).unwrap()).unwrap();
    assert_eq!(appeler(&s, "charger_theme", json!({ "id": id })).unwrap(), direct);
    assert!(direct["css"].as_str().is_some_and(|c| !c.is_empty()));
    let direct = themes::exporter_theme::executer(&s.data, id.clone()).unwrap();
    assert_eq!(appeler(&s, "exporter_theme", json!({ "id": id })).unwrap(), json!(direct));
    // Erreur : même texte français que l'appel direct ; thème livré non supprimable.
    let erreur = themes::supprimer_theme::executer(&s.data, id.clone()).unwrap_err();
    assert_eq!(appeler(&s, "supprimer_theme", json!({ "id": id })).unwrap_err(), erreur);
    assert_eq!(
        appeler(&s, "charger_theme", json!({ "id": "../x" })).unwrap_err(),
        themes::charger_theme::executer(&s.data, "../x".into()).unwrap_err()
    );
    // Écritures : importer par le registre, retrouver dans la liste, supprimer, réinitialiser.
    let css = "/* @nom: Essai registre */\n:root { --cr-fond: #101010; }\n";
    let info = appeler(&s, "importer_theme", json!({ "nom": "essai", "css": css })).unwrap();
    let nouvel_id = info["id"].as_str().unwrap().to_string();
    let liste = appeler(&s, "lister_themes", Value::Null).unwrap();
    assert!(liste.as_array().unwrap().iter().any(|t| t["id"] == nouvel_id.as_str()));
    assert_eq!(appeler(&s, "supprimer_theme", json!({ "id": nouvel_id })).unwrap(), Value::Null);
    assert_eq!(
        appeler(&s, "reinitialiser_themes_livres", json!({})).unwrap(),
        serde_json::to_value(themes::reinitialiser_themes_livres::executer(&s.data).unwrap()).unwrap()
    );
    // Arguments manquants ou mal typés : erreur de texte, pas de panique.
    assert!(appeler(&s, "charger_theme", json!({})).unwrap_err().contains("charger_theme"));
    assert!(appeler(&s, "charger_theme", json!({ "id": 3 })).is_err());
}

fn biblio_de_test(b: &Biblio, n: usize) {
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
    b.installer(Mode::Autonome, ComicDatabase::from_books(livres), None);
}

#[test]
fn jauges_et_rangs_identiques_via_le_registre() {
    let (_tmp, s) = services();
    biblio_de_test(&s.biblio, 12);
    let direct = serde_json::to_value(jauges_vue::jauges_listes::executer(&s.biblio).unwrap()).unwrap();
    let via = appeler(&s, "jauges_listes", Value::Null).unwrap();
    assert_eq!(via, direct);
    assert_eq!(via["racine"]["total"], 12, "{via}");

    // Arguments camelCase (`sensTri`), `requete` structuré, `ids` liste ; les champs facultatifs
    // absents valent `None`, comme avec `invoke`.
    let requete = json!({ "tri": "serie", "sensTri": "asc", "groupe": "serie", "debut": 0, "nombre": 0 });
    let args = json!({ "requete": requete, "ids": ["id-5", "id-0", "inconnu"] });
    let via = appeler(&s, "rangs_vue", args.clone()).unwrap();
    let req: crate::biblio::RequeteLivres = serde_json::from_value(requete).unwrap();
    let direct =
        jauges_vue::rangs_vue::executer(&s.biblio, req, vec!["id-5".into(), "id-0".into(), "inconnu".into()]).unwrap();
    assert_eq!(via, serde_json::to_value(&direct).unwrap());
    assert_eq!(direct[2], None);
    assert!(direct[0].is_some() && direct[1].is_some());
    // Erreur du service remontée telle quelle (trop d'identifiants).
    let trop: Vec<String> = (0..=crate::cmd_vue::MAX_IDS_RANGS).map(|i| i.to_string()).collect();
    let e = appeler(&s, "rangs_vue", json!({ "requete": args["requete"], "ids": trop })).unwrap_err();
    assert!(e.starts_with("trop d'identifiants"), "{e}");
}

/// Sans bibliothèque ouverte, l'erreur du service (texte français) traverse le registre.
#[test]
fn erreur_du_service_sans_bibliotheque() {
    let (_tmp, s) = services();
    let direct = jauges_vue::jauges_listes::executer(&s.biblio);
    let via = appeler(&s, "jauges_listes", json!({}));
    assert_eq!(via.map(|_| ()), direct.map(|_| ()));
}

/// `assembler` branche l'historique des actions sur l'émetteur (`historique-change`).
#[test]
fn emetteur_branche_sur_les_services() {
    use std::sync::{Arc, Mutex};
    let recus: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
    let r = recus.clone();
    let emetteur = Emetteur::nouveau(move |nom, charge| r.lock().unwrap().push((nom.to_string(), charge)));
    let tmp = tempfile::tempdir().unwrap();
    let s = Services::assembler(tmp.path().join("data"), tmp.path().join("app"), &emetteur);
    s.historique.empiler("A", "cle", crate::historique::Inverse::Listes(Default::default()));
    s.historique.vider();
    let recus = recus.lock().unwrap();
    assert!(
        recus.iter().any(|(nom, charge)| nom == "historique-change" && charge["taille"] == 0),
        "événements reçus : {recus:?}"
    );
}
