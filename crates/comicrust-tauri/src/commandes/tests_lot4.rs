//! Tests des familles « scripts » et « maj » portées dans le registre (lot 4) : l'appel par le
//! registre (arguments JSON camelCase) donne le même résultat que la fonction neutre appelée
//! directement. Aucune requête réseau : `maj_verifier` et `scripts_maj_*` (GitHub) ne sont
//! vérifiées que par leurs métadonnées ; les fausses clés ou chemins n'existent pas ici.

use crate::commandes::emetteur::Emetteur;
use crate::commandes::registre::{chercher, registre};
use crate::commandes::services::Services;
use crate::commandes::{maj, scripts};
use serde_json::{json, Value};

fn services() -> (tempfile::TempDir, Services) {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let s = Services::assembler(data, tmp.path().join("app"), &Emetteur::muet());
    (tmp, s)
}

fn appeler(s: &Services, nom: &str, args: Value) -> Result<Value, String> {
    chercher(nom).unwrap_or_else(|| panic!("{nom} absente du registre")).appeler(s, &Emetteur::muet(), args)
}

fn json_de<T: serde::Serialize>(r: Result<T, String>) -> Value {
    serde_json::to_value(r.unwrap()).unwrap()
}

#[test]
fn les_22_commandes_moins_les_deux_laissees_en_tauri_sont_au_registre() {
    let noms: Vec<&str> = registre().iter().map(|d| d.nom).collect();
    for n in [
        "scripts_lister",
        "scripts_recharger",
        "scripts_activer",
        "scripts_auto",
        "script_lancer",
        "script_repondre",
        "script_vignettes_voulues",
        "script_arreter",
        "script_apercu",
        "script_appliquer",
        "script_dossiers_vides",
        "script_hook_editeur",
        "script_reglages_lire",
        "script_reglages_ecrire",
        "maj_etat",
        "maj_verifier",
        "maj_installer",
        "maj_ouvrir_page",
        "scripts_maj_verifier",
        "scripts_maj_installer",
    ] {
        assert!(noms.contains(&n), "{n} absente du registre");
    }
    // Restent en Tauri seul : requête brute et sortie de l'application.
    assert!(!noms.contains(&"maj_regler") && !noms.contains(&"maj_redemarrer"));
}

#[test]
fn metadonnees_des_familles() {
    for n in ["scripts_lister", "script_apercu", "script_reglages_lire", "maj_etat"] {
        assert!(!chercher(n).unwrap().ecrit, "{n} ne devrait pas écrire");
    }
    for n in [
        "scripts_activer",
        "scripts_auto",
        "script_appliquer",
        "script_reglages_ecrire",
        "maj_installer",
        "scripts_maj_installer",
    ] {
        assert!(chercher(n).unwrap().ecrit, "{n} devrait écrire");
    }
    assert!(chercher("maj_ouvrir_page").unwrap().local);
    assert_eq!(chercher("maj_etat").unwrap().famille, "maj");
    assert_eq!(chercher("scripts_maj_installer").unwrap().famille, "maj");
    assert_eq!(chercher("script_lancer").unwrap().famille, "scripts");
    assert_eq!(chercher("script_lancer").unwrap().arguments, &["id", "hook", "ids"]);
    assert_eq!(chercher("script_repondre").unwrap().arguments, &["run_id", "req_id", "valeur"]);
}

#[test]
fn etat_des_scripts_identique_via_le_registre() {
    let (_t, s) = services();
    assert_eq!(
        appeler(&s, "scripts_lister", json!({})).unwrap(),
        json_de(scripts::scripts_lister::executer(&s.scripts))
    );
    assert_eq!(
        appeler(&s, "scripts_recharger", json!({})).unwrap(),
        json_de(scripts::scripts_recharger::executer(&s.scripts))
    );
}

#[test]
fn automatismes_et_activation() {
    let (_t, s) = services();
    let r = appeler(&s, "scripts_auto", json!({ "actif": true })).unwrap();
    assert_eq!(r, json_de(scripts::scripts_auto::executer(&s.scripts, true)));
    let r = appeler(&s, "scripts_auto", json!({ "actif": false })).unwrap();
    assert_eq!(r, json_de(scripts::scripts_auto::executer(&s.scripts, false)));
    // Script inconnu : même erreur par les deux voies.
    let direct = scripts::scripts_activer::executer(&s.scripts, "inconnu".into(), true).map(|_| ());
    let via = appeler(&s, "scripts_activer", json!({ "id": "inconnu", "actif": true })).map(|_| ());
    assert_eq!(direct, via);
}

#[test]
fn executions_inconnues_memes_erreurs() {
    let (_t, s) = services();
    assert_eq!(
        scripts::script_arreter::executer(&s.scripts, "x".into()).map(|_| ()),
        appeler(&s, "script_arreter", json!({ "runId": "x" })).map(|_| ())
    );
    assert_eq!(
        scripts::script_apercu::executer(&s.scripts, "x".into()).map(|_| ()),
        appeler(&s, "script_apercu", json!({ "runId": "x" })).map(|_| ())
    );
    assert_eq!(
        scripts::script_repondre::executer(&s.scripts, "x".into(), 1, None),
        appeler(&s, "script_repondre", json!({ "runId": "x", "reqId": 1 })).map(|_| ())
    );
    assert_eq!(
        scripts::script_vignettes_voulues::executer(&s.scripts, "x".into(), 1, vec![0, 2]),
        appeler(&s, "script_vignettes_voulues", json!({ "runId": "x", "reqId": 1, "rangs": [0, 2] })).map(|_| ())
    );
    assert_eq!(
        scripts::script_appliquer::executer(&s.scripts, "x".into(), vec![]).map(|_| ()),
        appeler(&s, "script_appliquer", json!({ "runId": "x", "cles": [] })).map(|_| ())
    );
    assert_eq!(
        scripts::script_dossiers_vides::executer(&s.scripts, "x".into(), false).map(|_| ()),
        appeler(&s, "script_dossiers_vides", json!({ "runId": "x", "confirmer": false })).map(|_| ())
    );
    assert_eq!(
        scripts::script_lancer::executer(&s.scripts, "inconnu".into(), "Books".into(), None).map(|_| ()),
        appeler(&s, "script_lancer", json!({ "id": "inconnu", "hook": "Books" })).map(|_| ())
    );
    assert_eq!(
        scripts::script_hook_editeur::executer(&s.scripts, "inconnu".into(), "l".into(), None).map(|_| ()),
        appeler(&s, "script_hook_editeur", json!({ "id": "inconnu", "livreId": "l" })).map(|_| ())
    );
}

#[test]
fn reglages_de_script_identiques() {
    let (_t, s) = services();
    assert_eq!(
        scripts::script_reglages_lire::executer(&s.scripts, "inconnu".into()).map(|_| ()),
        appeler(&s, "script_reglages_lire", json!({ "id": "inconnu" })).map(|_| ())
    );
    let valeurs = json!({ "cle_api": "FAUSSE-CLE-DE-TEST" });
    let map = valeurs.as_object().unwrap().clone();
    assert_eq!(
        scripts::script_reglages_ecrire::executer(&s.scripts, "inconnu".into(), map).map(|_| ()),
        appeler(&s, "script_reglages_ecrire", json!({ "id": "inconnu", "valeurs": valeurs })).map(|_| ())
    );
}

#[test]
fn arguments_invalides_refuses() {
    let (_t, s) = services();
    let e = appeler(&s, "script_arreter", json!({})).unwrap_err();
    assert!(e.contains("arguments invalides"), "{e}");
    let e = appeler(&s, "scripts_auto", json!({ "actif": "oui" })).unwrap_err();
    assert!(e.contains("arguments invalides"), "{e}");
}

#[test]
fn etat_maj_identique_via_le_registre() {
    let (_t, s) = services();
    assert_eq!(appeler(&s, "maj_etat", json!({})).unwrap(), json_de(maj::maj_etat::executer(&s.maj)));
}

#[test]
fn installation_maj_refusee_hors_windows_livre() {
    let (_t, s) = services();
    let direct = maj::maj_installer::executer(&s.maj, "tauri-v0.0.0".into());
    let via = appeler(&s, "maj_installer", json!({ "tag": "tauri-v0.0.0" })).map(|_| ());
    assert!(direct.is_err());
    assert_eq!(direct, via);
}

#[test]
fn ouvrir_page_refuse_une_adresse_etrangere() {
    let (_t, s) = services();
    let direct = maj::maj_ouvrir_page::executer("https://exemple.invalid/".into());
    let via = appeler(&s, "maj_ouvrir_page", json!({ "url": "https://exemple.invalid/" })).map(|_| ());
    assert!(direct.is_err());
    assert_eq!(direct, via);
}
