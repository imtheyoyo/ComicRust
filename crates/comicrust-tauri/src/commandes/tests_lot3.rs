//! Tests de la famille « listes » portée dans le registre (lot 3) : pour chaque sous-groupe,
//! l'appel par le registre (arguments JSON camelCase) donne le même résultat que la fonction
//! neutre appelée directement ; les écritures sont vérifiées par leur effet sur l'arbre.

use crate::biblio::{Biblio, ChoixPremierDemarrage, RequeteLivres};
use crate::commandes::emetteur::Emetteur;
use crate::commandes::listes;
use crate::commandes::registre::{chercher, ModeChemin};
use crate::commandes::services::Services;
use crate::listes::{DemandeCreation, PlaceDepot};
use crate::reglages::Mode;
use comicrust_core::library::LibraryBook;
use comicrust_core::store::{Store, StoreConfig};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

/// Identifiant du livre `n` (1 à 3) de la série `k` (0 à 2).
fn id_livre(k: usize, n: usize) -> String {
    format!("{k}{n}000000-0000-4000-8000-000000000000")
}

/// Services avec une bibliothèque autonome (SQLite) de 9 livres : 3 séries de 3 tomes.
fn services_avec_biblio(emetteur: &Emetteur) -> (tempfile::TempDir, Services) {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let s = Services::assembler(data.clone(), tmp.path().join("app"), emetteur);
    let b: &Biblio = &s.biblio;
    b.configurer(&ChoixPremierDemarrage { mode: Mode::Autonome, chemin_ini: None }).unwrap();
    let mut store = Store::open_existing(&StoreConfig::Sqlite(data.join("comicrust.db"))).unwrap();
    let mut livres = Vec::new();
    for (k, serie) in ["Thalor", "Warrick", "Silver Sailor"].iter().enumerate() {
        for n in 1..=3 {
            livres.push(LibraryBook {
                id: id_livre(k, n),
                series: Some((*serie).into()),
                number: Some(n.to_string()),
                file: Some(format!("/BD/{serie}/{serie} {n}.cbz")),
                page_count: Some(40),
                last_page_read: Some(0),
                year: Some(1990 + k as i32),
                ..Default::default()
            });
        }
    }
    store.upsert(&livres).unwrap();
    b.ouvrir().unwrap();
    (tmp, s)
}

fn services() -> (tempfile::TempDir, Services) {
    services_avec_biblio(&Emetteur::muet())
}

fn appeler(s: &Services, nom: &str, args: Value) -> Result<Value, String> {
    chercher(nom).unwrap_or_else(|| panic!("{nom} absente du registre")).appeler(s, &Emetteur::muet(), args)
}

fn json_de<T: serde::Serialize>(r: Result<T, String>) -> Value {
    serde_json::to_value(r.unwrap()).unwrap()
}

fn requete(extra: Value) -> Value {
    let mut r = json!({ "tri": "serie", "sensTri": "asc", "groupe": null, "debut": 0, "nombre": 0 });
    for (k, v) in extra.as_object().unwrap() {
        r[k] = v.clone();
    }
    r
}

fn requete_typee(v: &Value) -> RequeteLivres {
    serde_json::from_value(v.clone()).unwrap()
}

/// Crée une liste de lecture par le registre et rend son identifiant.
fn creer_lecture(s: &Services, nom: &str, livres: Vec<String>) -> String {
    let r =
        appeler(s, "creer_liste", json!({ "demande": { "type": "lecture", "nom": nom, "livres": livres } })).unwrap();
    r["creee"].as_str().expect("liste créée").to_string()
}

fn noms_de_l_arbre(s: &Services) -> Vec<String> {
    let a = json_de(listes::arbre_listes::executer(&s.biblio));
    a["listes"].as_array().unwrap().iter().map(|n| n["nom"].as_str().unwrap().to_string()).collect()
}

#[test]
fn listes_lecture_identiques_via_le_registre() {
    let (_tmp, s) = services();
    let id = creer_lecture(&s, "Lecture A", vec![id_livre(0, 1), id_livre(1, 2)]);
    let direct = serde_json::to_value(listes::etat_listes::executer(&s.biblio).unwrap()).unwrap();
    assert_eq!(appeler(&s, "etat_listes", Value::Null).unwrap(), direct);
    assert_eq!(appeler(&s, "arbre_listes", json!({})).unwrap(), json_de(listes::arbre_listes::executer(&s.biblio)));
    assert_eq!(
        appeler(&s, "bilan_listes", Value::Null).unwrap(),
        json!(listes::bilan_listes::executer(&s.biblio).unwrap())
    );
    assert_eq!(
        appeler(&s, "infos_suppression", json!({ "id": id })).unwrap(),
        json_de(listes::infos_suppression::executer(&s.biblio, id.clone()))
    );
    assert_eq!(
        appeler(&s, "destinations_liste", json!({ "id": id })).unwrap(),
        json_de(listes::destinations_liste::executer(&s.biblio, id.clone()))
    );
    // Liste de lecture : pas convertible, l'erreur est la même qu'en direct.
    let direct = listes::infos_conversion::executer(&s.biblio, id.clone()).map(|v| serde_json::to_value(v).unwrap());
    assert!(direct.is_err());
    assert_eq!(appeler(&s, "infos_conversion", json!({ "id": id })), direct);
    assert_eq!(
        appeler(&s, "depot_livres_possible", json!({ "id": id, "listeAffichee": null })).unwrap(),
        json_de(listes::depot_livres_possible::executer(&s.biblio, id.clone(), None))
    );
    // Booléen : `Ok(bool)` sérialisé tel quel.
    let direct = listes::place_depot_liste::executer(&s.biblio, id.clone(), id.clone(), PlaceDepot::Avant).unwrap();
    assert_eq!(
        appeler(&s, "place_depot_liste", json!({ "glissee": id, "cible": id, "place": "avant" })).unwrap(),
        json!(direct)
    );
    // Identifiant inconnu : même erreur que l'appel direct.
    let e = listes::infos_suppression::executer(&s.biblio, "inconnue".into()).unwrap_err();
    assert_eq!(appeler(&s, "infos_suppression", json!({ "id": "inconnue" })).unwrap_err(), e);
    // Argument manquant : erreur de texte nommant la commande.
    assert!(appeler(&s, "renommer_liste", json!({ "id": id })).unwrap_err().contains("renommer_liste"));
}

#[test]
fn listes_ecriture_via_le_registre() {
    let (_tmp, s) = services();
    // Dossier, puis liste de lecture dedans.
    let r = appeler(&s, "creer_liste", json!({ "demande": { "type": "dossier" } })).unwrap();
    let dossier = r["creee"].as_str().unwrap().to_string();
    let r = appeler(
        &s,
        "creer_liste",
        json!({ "demande": { "type": "lecture", "nom": "Lecture", "parent": dossier, "livres": [id_livre(0, 1)] } }),
    )
    .unwrap();
    let id = r["creee"].as_str().unwrap().to_string();
    // `creer_liste` direct : même forme de demande que le JSON.
    let demande: DemandeCreation = serde_json::from_value(json!({ "type": "lecture", "nom": "Directe" })).unwrap();
    assert!(listes::creer_liste::executer(&s.biblio, demande).unwrap().creee.is_some());

    appeler(&s, "renommer_liste", json!({ "id": id, "nom": "Renommée" })).unwrap();
    appeler(&s, "modifier_liste", json!({ "id": id, "description": "essai" })).unwrap();
    let r = appeler(&s, "dupliquer_liste", json!({ "id": id })).unwrap();
    assert!(r["creee"].is_string());
    let r = appeler(&s, "decaler_liste", json!({ "id": id, "haut": false })).unwrap();
    assert!(r["arbre"].is_object());
    appeler(&s, "deplacer_liste", json!({ "id": id, "parent": null, "position": 0 })).unwrap();
    let r = appeler(&s, "deposer_liste", json!({ "glissee": id, "cible": dossier, "place": "dans" })).unwrap();
    assert!(r["arbre"].is_object());
    // Livres : ajouter, décaler, déplacer (vue de la liste), retirer.
    appeler(
        &s,
        "ajouter_livres_liste",
        json!({ "id": id, "livres": [id_livre(1, 1), id_livre(2, 1)], "position": null }),
    )
    .unwrap();
    appeler(&s, "decaler_livres_liste", json!({ "id": id, "livres": [id_livre(2, 1)], "haut": true })).unwrap();
    let req = requete(json!({ "liste": id, "tri": "liste" }));
    appeler(
        &s,
        "deplacer_livres_liste",
        json!({ "id": id, "livres": [id_livre(1, 1)], "requete": req, "insertion": 0 }),
    )
    .unwrap();
    appeler(&s, "retirer_livres_liste", json!({ "id": id, "livres": [id_livre(0, 1)] })).unwrap();
    // Conversion (liste de lecture déjà : l'erreur éventuelle est identique à l'appel direct).
    let direct = listes::convertir_en_lecture::executer(&s.biblio, id.clone()).map(|_| ());
    assert_eq!(appeler(&s, "convertir_en_lecture", json!({ "id": id })).map(|_| ()), direct);
    // Suppression : la liste disparaît de l'arbre.
    let r = appeler(&s, "supprimer_liste", json!({ "id": id, "listeAffichee": null })).unwrap();
    assert!(r["arbre"].is_object());
    let existe = |s: &Services| serde_json::to_string(&json_de(listes::arbre_listes::executer(&s.biblio))).unwrap();
    assert!(!existe(&s).contains(&id), "liste supprimée encore présente");
    assert!(noms_de_l_arbre(&s).len() >= 2);
    // Liste inconnue : même erreur qu'en direct.
    assert_eq!(
        appeler(&s, "supprimer_liste", json!({ "id": "inconnue" })).unwrap_err(),
        listes::supprimer_liste::executer(&s.biblio, "inconnue".into(), None).unwrap_err()
    );
}

#[test]
fn groupes_piles_identiques_via_le_registre() {
    let (_tmp, s) = services();
    let id = creer_lecture(&s, "Piles", (1..=3).flat_map(|n| (0..3).map(move |k| id_livre(k, n))).collect());
    let req = requete(json!({ "liste": id, "tri": "liste", "groupe": "serie" }));
    // Lecture : groupes de la vue.
    let direct = json_de(listes::groupes_vue::executer(&s.biblio, requete_typee(&req)));
    assert_eq!(appeler(&s, "groupes_vue", json!({ "requete": req })).unwrap(), direct);
    assert!(direct.as_array().is_some_and(|g| !g.is_empty()), "{direct}");
    // Écritures : mêmes erreurs/succès que l'appel direct sur deux états identiques.
    let (_t2, s2) = services();
    let id2 = creer_lecture(&s2, "Piles", (1..=3).flat_map(|n| (0..3).map(move |k| id_livre(k, n))).collect());
    let req2 = requete(json!({ "liste": id2, "tri": "liste", "groupe": "serie" }));
    let via = appeler(&s, "decaler_pile_liste", json!({ "id": id, "requete": req, "serie": "Warrick", "haut": true }));
    let direct =
        listes::decaler_pile_liste::executer(&s2.biblio, id2.clone(), requete_typee(&req2), "Warrick".into(), true);
    assert_eq!(via.is_ok(), direct.is_ok(), "{via:?} / {direct:?}");
    let via = appeler(
        &s,
        "deplacer_piles_liste",
        json!({ "id": id, "requete": req, "series": ["Silver Sailor"], "insertion": 0 }),
    );
    let direct = listes::deplacer_piles_liste::executer(
        &s2.biblio,
        id2.clone(),
        requete_typee(&req2),
        vec!["Silver Sailor".into()],
        0,
    );
    assert_eq!(via.is_ok(), direct.is_ok(), "{via:?} / {direct:?}");
    let a1 = json_de(listes::arbre_listes::executer(&s.biblio));
    let a2 = json_de(listes::arbre_listes::executer(&s2.biblio));
    assert_eq!(a1["listes"].as_array().map(Vec::len), a2["listes"].as_array().map(Vec::len));
    // Groupes : arguments camelCase, résultat de même forme (succès ou erreur identique).
    let via =
        appeler(&s, "decaler_groupe_liste", json!({ "id": id, "requete": req, "groupe": "Thalor", "haut": false }));
    let direct =
        listes::decaler_groupe_liste::executer(&s2.biblio, id2.clone(), requete_typee(&req2), "Thalor".into(), false);
    assert_eq!(via.is_ok(), direct.is_ok(), "{via:?} / {direct:?}");
    let via = appeler(
        &s,
        "deplacer_groupes_liste",
        json!({ "id": id, "requete": req, "groupes": ["Thalor"], "insertion": 1 }),
    );
    let direct =
        listes::deplacer_groupes_liste::executer(&s2.biblio, id2, requete_typee(&req2), vec!["Thalor".into()], 1);
    assert_eq!(via.is_ok(), direct.is_ok(), "{via:?} / {direct:?}");
}

#[test]
fn historique_via_le_registre_et_evenement() {
    let recus: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
    let r = recus.clone();
    let emetteur = Emetteur::nouveau(move |nom, charge| r.lock().unwrap().push((nom.to_string(), charge)));
    let (_tmp, s) = services_avec_biblio(&emetteur);
    let direct = serde_json::to_value(listes::etat_historique::executer(&s.biblio).unwrap()).unwrap();
    assert_eq!(appeler(&s, "etat_historique", Value::Null).unwrap(), direct);
    // Une création de liste est annulable : l'annulation passe par le registre et émet l'événement
    // `historique-change` (service) ; `bibliotheque-modifiee` n'est émis que si des fiches changent.
    let id = creer_lecture(&s, "À annuler", vec![id_livre(0, 1)]);
    assert!(appeler(&s, "etat_historique", Value::Null).unwrap()["taille"].as_u64().unwrap() >= 1);
    let r = chercher("annuler_derniere_action").unwrap().appeler(&s, &emetteur, Value::Null).unwrap();
    assert!(r.get("ok").is_some(), "{r}");
    let arbre = serde_json::to_string(&json_de(listes::arbre_listes::executer(&s.biblio))).unwrap();
    if r["ok"] == true {
        assert!(!arbre.contains(&id), "la création n'a pas été annulée : {r}");
    }
    assert!(recus.lock().unwrap().iter().any(|(nom, _)| nom == "historique-change"));
    // Sans action à annuler : même résultat que l'appel direct.
    let direct = json_de(listes::annuler_derniere_action::executer(&emetteur, &s.biblio));
    assert_eq!(chercher("annuler_derniere_action").unwrap().appeler(&s, &emetteur, json!({})).unwrap(), direct);
}

#[test]
fn criteres_identiques_via_le_registre() {
    let (_tmp, s) = services();
    let direct = json_de(listes::catalogue_criteres::executer());
    assert_eq!(appeler(&s, "catalogue_criteres", Value::Null).unwrap(), direct);
    let type_critere = direct["criteres"][0]["type"]
        .as_str()
        .or_else(|| direct["types"][0]["id"].as_str())
        .unwrap_or("Series")
        .to_string();
    let via = appeler(&s, "nouveau_critere", json!({ "typeCritere": type_critere, "ancien": null }));
    let dir = listes::nouveau_critere::executer(type_critere.clone(), None);
    assert_eq!(via.clone().map(|_| ()), dir.clone().map(|_| ()));
    assert_eq!(via.map(Some), dir.map(|c| Some(serde_json::to_value(c).unwrap())));
    // Erreur : type inconnu.
    assert_eq!(
        appeler(&s, "nouveau_critere", json!({ "typeCritere": "nexistepas" })).unwrap_err(),
        listes::nouveau_critere::executer("nexistepas".into(), None).unwrap_err()
    );
    // Éditeur d'une nouvelle liste, aperçu, enregistrement.
    let editeur = appeler(&s, "lire_criteres", json!({ "id": null })).unwrap();
    assert_eq!(editeur, json_de(listes::lire_criteres::executer(&s.biblio, None)));
    let mut criteres = editeur["criteres"].clone();
    criteres["nom"] = json!("Intelligente");
    let apercu = appeler(&s, "apercu_criteres", json!({ "id": null, "criteres": criteres })).unwrap();
    let c_typee = serde_json::from_value(criteres.clone()).unwrap();
    assert_eq!(apercu, json_de(listes::apercu_criteres::executer(&s.biblio, None, c_typee)));
    let r = appeler(&s, "enregistrer_criteres", json!({ "id": null, "criteres": criteres })).unwrap();
    let id = r["creee"].as_str().expect("liste créée").to_string();
    assert_eq!(
        appeler(&s, "lire_criteres", json!({ "id": id })).unwrap(),
        json_de(listes::lire_criteres::executer(&s.biblio, Some(id)))
    );
}

#[test]
fn cbl_via_le_registre() {
    let (tmp, s) = services();
    let id = creer_lecture(&s, "Pour export", vec![id_livre(0, 1), id_livre(1, 2)]);
    let chemin = tmp.path().join("export.cbl").to_string_lossy().to_string();
    let r = appeler(&s, "exporter_cbl", json!({ "id": id, "chemin": chemin })).unwrap();
    assert!(std::path::Path::new(&chemin).is_file(), "fichier .cbl non écrit : {r}");
    let direct = json_de(listes::analyser_cbl::executer(&s.biblio, chemin.clone()));
    assert_eq!(appeler(&s, "analyser_cbl", json!({ "chemin": chemin })).unwrap(), direct);
    let r = appeler(&s, "importer_cbl", json!({ "chemin": chemin, "nom": "Importée" })).unwrap();
    assert!(r.is_object());
    assert!(noms_de_l_arbre(&s).iter().any(|n| n == "Importée"), "{:?}", noms_de_l_arbre(&s));
    // Fichier absent : même erreur que l'appel direct.
    let absent = tmp.path().join("absent.cbl").to_string_lossy().to_string();
    assert_eq!(
        appeler(&s, "analyser_cbl", json!({ "chemin": absent })).unwrap_err(),
        listes::analyser_cbl::executer(&s.biblio, absent.clone()).unwrap_err()
    );
}

#[test]
fn metadonnees_de_la_famille_listes() {
    let d = |nom: &str| chercher(nom).unwrap_or_else(|| panic!("{nom} absente"));
    let famille: Vec<_> = crate::commandes::registre::registre().iter().filter(|d| d.famille == "listes").collect();
    assert_eq!(famille.len(), 36);
    for d in &famille {
        assert!(d.asynchrone && !d.local, "{} : toutes async et non locales", d.nom);
    }
    for nom in [
        "annuler_derniere_action",
        "creer_liste",
        "renommer_liste",
        "modifier_liste",
        "dupliquer_liste",
        "supprimer_liste",
        "deplacer_liste",
        "decaler_liste",
        "deposer_liste",
        "convertir_en_lecture",
        "ajouter_livres_liste",
        "retirer_livres_liste",
        "decaler_livres_liste",
        "deplacer_livres_liste",
        "deplacer_groupes_liste",
        "decaler_groupe_liste",
        "deplacer_piles_liste",
        "decaler_pile_liste",
        "enregistrer_criteres",
        "importer_cbl",
        "exporter_cbl",
    ] {
        assert!(d(nom).ecrit, "{nom} modifie : ecrit attendu");
    }
    for nom in [
        "etat_historique",
        "etat_listes",
        "arbre_listes",
        "bilan_listes",
        "infos_suppression",
        "destinations_liste",
        "place_depot_liste",
        "infos_conversion",
        "depot_livres_possible",
        "groupes_vue",
        "catalogue_criteres",
        "nouveau_critere",
        "lire_criteres",
        "apercu_criteres",
        "analyser_cbl",
    ] {
        assert!(!d(nom).ecrit, "{nom} en lecture : ecrit faux attendu");
    }
    // Chemins de fichiers : arguments `chemin` des .cbl, avec leur mode.
    let mode = |nom: &str| d(nom).chemins.iter().map(|c| (c.nom, c.mode)).collect::<Vec<_>>();
    assert_eq!(mode("analyser_cbl"), [("chemin", ModeChemin::Lecture)]);
    assert_eq!(mode("importer_cbl"), [("chemin", ModeChemin::Lecture)]);
    assert_eq!(mode("exporter_cbl"), [("chemin", ModeChemin::Ecriture)]);
    assert!(famille.iter().filter(|d| !d.chemins.is_empty()).count() == 3);
    assert_eq!(d("supprimer_liste").arguments, ["id", "liste_affichee"]);
    assert_eq!(d("catalogue_criteres").arguments.len(), 0);
}
