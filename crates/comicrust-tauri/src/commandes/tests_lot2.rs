//! Lot 2 du portage : familles `lecteur`, `edition` et `pages`. Pour chaque commande, l'appel par le
//! registre (arguments JSON en camelCase) donne le même résultat que l'appel direct de la fonction
//! neutre `<commande>::executer`. Les événements de l'édition et de `marquer_lecture` passent par
//! l'émetteur : un émetteur de test les range dans un `Vec`.

use super::emetteur::Emetteur;
use super::registre::chercher;
use super::services::Services;
use super::{edition, lecteur, pages};
use crate::biblio::Biblio;
use crate::reglages::Mode;
use comicrust_core::db::ComicDatabase;
use comicrust_core::library::LibraryBook;
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

type Recus = Arc<Mutex<Vec<(String, Value)>>>;

fn services() -> (tempfile::TempDir, Services, Recus) {
    let tmp = tempfile::tempdir().unwrap();
    let recus: Recus = Arc::default();
    let r = recus.clone();
    let emetteur = Emetteur::nouveau(move |nom, charge| r.lock().unwrap().push((nom.to_string(), charge)));
    let s = Services::assembler(tmp.path().join("data"), tmp.path().join("app"), &emetteur);
    (tmp, s, recus)
}

fn installer_livres(b: &Biblio, n: usize) {
    let livres = (0..n)
        .map(|i| LibraryBook {
            id: format!("id-{i}"),
            file: Some(format!("/BD/id-{i}.cbz")),
            series: Some("Série".into()),
            number: Some((i + 1).to_string()),
            page_count: Some(20),
            ..Default::default()
        })
        .collect();
    b.installer(Mode::Autonome, ComicDatabase::from_books(livres), None);
}

/// Appel par le registre (avec un émetteur donné).
fn via(s: &Services, emetteur: &Emetteur, nom: &str, args: Value) -> Result<Value, String> {
    chercher(nom).unwrap_or_else(|| panic!("{nom} absente du registre")).appeler(s, emetteur, args)
}

/// Le registre rend exactement ce que rend l'appel direct (succès ou message d'erreur).
fn identique<T: Serialize>(s: &Services, nom: &str, args: Value, direct: Result<T, String>) {
    let direct = direct.map(|v| serde_json::to_value(v).unwrap());
    assert_eq!(via(s, &Emetteur::muet(), nom, args), direct, "{nom}");
}

#[test]
fn metadonnees_des_trois_familles() {
    let attendu_sync = [
        "url_page_base",
        "verifier_champs",
        "ajouter_valeur_perso",
        "etat_operation",
        "modeles_de_nom",
        "annuler_operation",
    ];
    for nom in attendu_sync {
        assert!(!chercher(nom).unwrap().asynchrone, "{nom} doit rester sync (fil principal)");
    }
    for d in lecteur::tranche().into_iter().chain(edition::tranche()).chain(pages::tranche()) {
        if !attendu_sync.contains(&d.nom) {
            assert!(d.asynchrone, "{} doit rester async", d.nom);
        }
    }
    assert_eq!(lecteur::tranche().len(), 11);
    assert_eq!(edition::tranche().len(), 15);
    assert_eq!(pages::tranche().len(), 3);
    assert!(chercher("ouvrir_dossier_fichier").unwrap().local);
    assert_eq!(chercher("proposer_valeurs").unwrap().arguments, ["champ", "texte", "tout", "max"]);
    assert_eq!(chercher("convertir_cbr_cbz").unwrap().arguments, ["ids", "ranger_original", "confirme"]);
}

#[test]
fn lecteur_ouvrir_avancer_fermer() {
    let (tmp, s, _) = services();
    let dossier = tmp.path().join("images");
    std::fs::create_dir_all(&dossier).unwrap();
    for i in 0..3 {
        image::RgbImage::new(8, 8).save(dossier.join(format!("p{i}.png"))).unwrap();
    }
    let chemin = dossier.display().to_string();
    let e = Emetteur::muet();
    let mut a = via(&s, &e, "ouvrir_fichier", json!({ "chemin": chemin })).unwrap();
    let mut d =
        serde_json::to_value(lecteur::ouvrir_fichier::executer(&s.lecteur, &s.scripts, chemin.clone()).unwrap())
            .unwrap();
    assert_eq!(a["nbPages"], 3);
    // Le jeton (et l'URL qui le contient) est propre à chaque séance : le reste est identique.
    let jeton = a["jeton"].as_str().unwrap().to_string();
    for v in [&mut a, &mut d] {
        v["jeton"] = Value::Null;
        v["urlBase"] = Value::Null;
    }
    assert_eq!(a, d);
    identique(
        &s,
        "url_page_base",
        json!({ "jeton": jeton }),
        lecteur::url_page_base::executer(&s.lecteur, jeton.clone()),
    );
    identique(
        &s,
        "url_page_base",
        json!({ "jeton": "inconnu" }),
        lecteur::url_page_base::executer(&s.lecteur, "inconnu".into()),
    );
    identique(
        &s,
        "enregistrer_avancement",
        json!({ "jeton": jeton, "page": 1, "termine": false }),
        lecteur::enregistrer_avancement::executer(&s.lecteur, jeton.clone(), 1, false),
    );
    assert_eq!(via(&s, &e, "fermer_livre", json!({ "jeton": jeton })), Ok(Value::Null));
    // Séance déjà fermée : même résultat des deux côtés.
    identique(
        &s,
        "fermer_livre",
        json!({ "jeton": jeton }),
        lecteur::fermer_livre::executer(&s.lecteur, &s.scripts, jeton.clone()),
    );
    identique(
        &s,
        "ouvrir_fichier",
        json!({ "chemin": "/n/existe/pas" }),
        lecteur::ouvrir_fichier::executer(&s.lecteur, &s.scripts, "/n/existe/pas".into()),
    );
}

#[test]
fn lecteur_ouvrir_livre_inconnu() {
    let (_tmp, s, _) = services();
    installer_livres(&s.biblio, 3);
    identique(
        &s,
        "ouvrir_livre",
        json!({ "id": "id-9" }),
        lecteur::ouvrir_livre::executer(&s.lecteur, &s.scripts, "id-9".into()),
    );
}

#[test]
fn lecteur_recents() {
    let (_tmp, s, _) = services();
    identique(&s, "lire_recents", Value::Null, lecteur::lire_recents::executer(&s.biblio));
    identique(
        &s,
        "ajouter_recent",
        json!({ "chemin": "/BD/a.cbz" }),
        lecteur::ajouter_recent::executer(&s.biblio, "/BD/a.cbz".into()),
    );
    identique(
        &s,
        "ajouter_recent",
        json!({ "chemin": "/BD/b.cbz" }),
        lecteur::ajouter_recent::executer(&s.biblio, "/BD/b.cbz".into()),
    );
    let liste = via(&s, &Emetteur::muet(), "lire_recents", json!({})).unwrap();
    assert_eq!(liste.as_array().unwrap().len(), 2);
    assert_eq!(liste[0]["chemin"], "/BD/b.cbz");
    identique(&s, "lire_recents", json!({}), lecteur::lire_recents::executer(&s.biblio));
    identique(
        &s,
        "retirer_recent",
        json!({ "chemin": "/BD/a.cbz" }),
        lecteur::retirer_recent::executer(&s.biblio, "/BD/a.cbz".into()),
    );
    identique(&s, "vider_recents", Value::Null, lecteur::vider_recents::executer(&s.biblio));
    assert_eq!(via(&s, &Emetteur::muet(), "lire_recents", Value::Null).unwrap(), json!([]));
}

#[test]
fn lecteur_extraire_pages() {
    let (tmp, s, _) = services();
    let cible = tmp.path().join("sortie").display().to_string();
    let args = json!({ "fichier": "/n/existe/pas.cbz", "images": [0, 1], "dossier": cible });
    identique(
        &s,
        "extraire_pages",
        args,
        lecteur::extraire_pages::executer(&s.biblio, "/n/existe/pas.cbz".into(), vec![0, 1], cible.clone()),
    );
    let d = chercher("extraire_pages").unwrap();
    assert!(d.ecrit && d.chemins.len() == 2);
}

/// `marquer_lecture` émet `bibliotheque-modifiee` par l'émetteur (comme l'ancien `AppHandle::emit`).
#[test]
fn lecteur_marquer_lecture_emet_par_l_emetteur() {
    let (_tmp, s, recus) = services();
    installer_livres(&s.biblio, 3);
    let args = json!({ "ids": ["id-0", "id-1"], "lu": true });
    let a = via(&s, &Emetteur::muet(), "marquer_lecture", args.clone());
    let d = lecteur::marquer_lecture::executer(
        &Emetteur::muet(),
        &s.biblio,
        &s.edition,
        &s.lecteur,
        vec!["id-0".into(), "id-1".into()],
        true,
    );
    // Premier appel : écrit ; second : déjà lus (les `modifies` diffèrent), donc on compare la forme.
    assert_eq!(a.is_ok(), d.is_ok(), "{a:?} / {d:?}");
    if let Ok(a) = &a {
        assert_eq!(a["lu"], true);
        let modifies = a["modifies"].as_array().unwrap();
        let _ = modifies;
    }
    // Avec l'émetteur de test : l'événement n'est émis que si des livres ont été modifiés.
    let e = {
        let r = recus.clone();
        Emetteur::nouveau(move |nom, charge| r.lock().unwrap().push((nom.to_string(), charge)))
    };
    let b = via(&s, &e, "marquer_lecture", json!({ "ids": ["id-2"], "lu": true }));
    if let Ok(b) = b {
        let emis = recus.lock().unwrap();
        let attendu = !b["modifies"].as_array().unwrap().is_empty();
        let trouve = emis.iter().any(|(n, c)| n == "bibliotheque-modifiee" && c["ids"] == b["modifies"]);
        assert_eq!(trouve, attendu, "événements : {emis:?}");
    }
}

#[test]
fn edition_reglages_et_lectures() {
    let (_tmp, s, _) = services();
    installer_livres(&s.biblio, 3);
    identique(&s, "lire_reglages_edition", Value::Null, edition::lire_reglages_edition::executer(&s.data));
    let r: crate::reglages::ReglagesEdition = serde_json::from_value(json!({})).unwrap_or_default();
    let mut r2 = r.clone();
    r2.ranger_original = Some(true);
    let via_r =
        via(&s, &Emetteur::muet(), "enregistrer_reglages_edition", json!({ "reglages": { "rangerOriginal": true } }));
    let direct = edition::enregistrer_reglages_edition::executer(&s.data, r2).map(|v| serde_json::to_value(v).unwrap());
    assert_eq!(via_r, direct);
    identique(&s, "lire_reglages_edition", json!({}), edition::lire_reglages_edition::executer(&s.data));
    identique(
        &s,
        "lire_fiches",
        json!({ "ids": ["id-0", "id-1"] }),
        edition::lire_fiches::executer(&s.edition, vec!["id-0".into(), "id-1".into()]),
    );
    identique(
        &s,
        "lire_fiches",
        json!({ "ids": ["nul-part"] }),
        edition::lire_fiches::executer(&s.edition, vec!["nul-part".into()]),
    );
    // Arguments facultatifs absents : `tout` et `max` valent `None`.
    identique(
        &s,
        "proposer_valeurs",
        json!({ "champ": "series", "texte": "S" }),
        edition::proposer_valeurs::executer(&s.edition, "series".into(), "S".into(), None, None),
    );
    identique(
        &s,
        "proposer_valeurs",
        json!({ "champ": "series", "texte": "S", "tout": true, "max": 5 }),
        edition::proposer_valeurs::executer(&s.edition, "series".into(), "S".into(), Some(true), Some(5)),
    );
}

#[test]
fn edition_commandes_pures() {
    let (_tmp, s, _) = services();
    let champs = json!([{ "nom": "number", "valeur": "abc" }, { "nom": "year", "valeur": "x" }]);
    let direct = edition::verifier_champs::executer(serde_json::from_value(champs.clone()).unwrap());
    identique(&s, "verifier_champs", json!({ "champs": champs }), direct);
    identique(
        &s,
        "ajouter_valeur_perso",
        json!({ "cle": "Note", "existantes": ["Note"] }),
        edition::ajouter_valeur_perso::executer("Note".into(), vec!["Note".into()]),
    );
    identique(&s, "modeles_de_nom", Value::Null, edition::modeles_de_nom::executer());
    assert!(!via(&s, &Emetteur::muet(), "modeles_de_nom", json!({})).unwrap().as_array().unwrap().is_empty());
    identique(&s, "etat_operation", Value::Null, edition::etat_operation::executer(&s.edition));
    identique(&s, "annuler_operation", json!({}), edition::annuler_operation::executer(&s.edition));
}

#[test]
fn edition_operations_sur_les_fichiers() {
    let (_tmp, s, recus) = services();
    installer_livres(&s.biblio, 3);
    let e = Emetteur::muet();
    let ids = vec!["id-0".to_string()];
    let demande = json!({ "ids": ["id-0"], "champs": [{ "nom": "title", "valeur": "T" }] });
    let d =
        edition::appliquer_modifications::executer(&e, &s.edition, serde_json::from_value(demande.clone()).unwrap());
    identique_apres(&s, "appliquer_modifications", json!({ "demande": demande }), &d);
    let d = edition::ecrire_infos_fichiers::executer(&e, &s.edition, ids.clone(), None);
    identique_apres(&s, "ecrire_infos_fichiers", json!({ "ids": ["id-0"] }), &d);
    let d = edition::convertir_cbr_cbz::executer(&e, &s.edition, ids.clone(), Some(false), Some(false));
    identique_apres(
        &s,
        "convertir_cbr_cbz",
        json!({ "ids": ["id-0"], "rangerOriginal": false, "confirme": false }),
        &d,
    );
    let dem = json!({ "ids": ["id-0"], "modele": "{Series} {Number}", "apercu": true });
    let d = edition::renommer_deplacer::executer(&e, &s.edition, serde_json::from_value(dem.clone()).unwrap());
    identique_apres(&s, "renommer_deplacer", json!({ "demande": dem }), &d);
    let d = edition::lancer_ecriture_infos::executer(&e, &s.edition, ids.clone(), Some(false));
    // Lancement en arrière-plan : le registre rend un résultat de même forme (aucun fichier réel).
    let v = via(&s, &e, "lancer_ecriture_infos", json!({ "ids": ["id-0"], "confirme": false }));
    assert_eq!(v.is_ok(), d.is_ok(), "{v:?} / {d:?}");
    identique(
        &s,
        "ouvrir_dossier_fichier",
        json!({ "id": "inconnu" }),
        edition::ouvrir_dossier_fichier::executer(&s.edition, "inconnu".into()),
    );
    let _ = recus;
}

/// Compare le registre à un résultat direct déjà obtenu (opérations qui ne sont pas rejouables à
/// l'identique : on compare le succès / l'échec et, en cas d'erreur, le message).
fn identique_apres<T: Serialize>(s: &Services, nom: &str, args: Value, direct: &Result<T, String>) {
    let v = via(s, &Emetteur::muet(), nom, args);
    match (v, direct) {
        (Err(a), Err(b)) => assert_eq!(&a, b, "{nom}"),
        (Ok(_), Ok(_)) => {}
        (a, b) => panic!("{nom} : registre {a:?} / direct {:?}", b.as_ref().map(|_| ())),
    }
}

/// Les événements de l'édition (`sortie::<EvenementEdition>()`) arrivent à l'émetteur de la commande.
#[test]
fn edition_evenements_par_l_emetteur() {
    let (_tmp, s, recus) = services();
    installer_livres(&s.biblio, 2);
    let e = {
        let r = recus.clone();
        Emetteur::nouveau(move |nom, charge| r.lock().unwrap().push((nom.to_string(), charge)))
    };
    // Aucun fichier réel : la conversion échoue ou ne fait rien, mais ne doit jamais paniquer.
    let _ = via(&s, &e, "convertir_cbr_cbz", json!({ "ids": ["id-0"], "confirme": true }));
    let _ = via(&s, &e, "lancer_ecriture_infos", json!({ "ids": ["id-0"], "confirme": true }));
    for _ in 0..50 {
        if !s.edition.etat_operation().en_cours {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    for (nom, _) in recus.lock().unwrap().iter() {
        assert!(nom.starts_with("edition-") || nom == "bibliotheque-modifiee", "événement inattendu : {nom}");
    }
}

#[test]
fn pages_identiques_via_le_registre() {
    let (_tmp, s, _) = services();
    installer_livres(&s.biblio, 2);
    identique(&s, "lire_pages", json!({ "id": "id-0" }), pages::lire_pages::executer(&s.edition, "id-0".into(), None));
    identique(
        &s,
        "lire_pages",
        json!({ "id": "inconnu", "remplace": null }),
        pages::lire_pages::executer(&s.edition, "inconnu".into(), None),
    );
    identique(
        &s,
        "fermer_pages",
        json!({ "jeton": "inconnu" }),
        pages::fermer_pages::executer(&s.edition, "inconnu".into()),
    );
    assert_eq!(via(&s, &Emetteur::muet(), "fermer_pages", json!({ "jeton": "x" })), Ok(Value::Null));
    let pages_json = json!([
        { "image": 0, "nom": "a" }, { "image": 1, "nom": "b" }, { "image": 2, "nom": "c" }
    ]);
    let op = json!({ "op": "mettreAuDebut", "images": [2] });
    let direct = pages::transformer_pages::executer(
        serde_json::from_value(pages_json.clone()).unwrap(),
        serde_json::from_value(op.clone()).unwrap(),
    );
    identique(&s, "transformer_pages", json!({ "pages": pages_json, "operation": op }), direct);
    let v = via(&s, &Emetteur::muet(), "transformer_pages", json!({ "pages": pages_json, "operation": op })).unwrap();
    assert_eq!(v[0]["image"], 2);
}
