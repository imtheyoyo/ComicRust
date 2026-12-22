//! Tests des familles « manquants », « transfert » et « diagnostic » portées dans le registre
//! (lot 5) : l'appel par le registre (arguments JSON camelCase) donne le même résultat que la
//! fonction neutre appelée directement.

use crate::biblio::{Biblio, ChoixPremierDemarrage, RequeteLivres};
use crate::commandes::emetteur::Emetteur;
use crate::commandes::registre::{chercher, ModeChemin};
use crate::commandes::services::Services;
use crate::commandes::{diagnostic, manquants, transfert};
use crate::manquants::DemandeRelocalisation;
use crate::reglages::Mode;
use crate::transfert::DemandeTransfert;
use comicrust_core::library::LibraryBook;
use comicrust_core::store::{Store, StoreConfig};
use serde_json::{json, Value};

/// Services avec une bibliothèque autonome (SQLite) de 3 livres dont les fichiers n'existent pas.
fn services() -> (tempfile::TempDir, Services) {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let s = Services::assembler(data.clone(), tmp.path().join("app"), &Emetteur::muet());
    s.biblio.configurer(&ChoixPremierDemarrage { mode: Mode::Autonome, chemin_ini: None }).unwrap();
    let mut store = Store::open_existing(&StoreConfig::Sqlite(data.join("comicrust.db"))).unwrap();
    let livres: Vec<LibraryBook> = (1..=3)
        .map(|n| LibraryBook {
            id: format!("{n}0000000-0000-4000-8000-000000000000"),
            series: Some("Thalor".into()),
            number: Some(n.to_string()),
            file: Some(format!("/BD/inexistant/Thalor {n}.cbz")),
            page_count: Some(40),
            ..Default::default()
        })
        .collect();
    store.upsert(&livres).unwrap();
    s.biblio.ouvrir().unwrap();
    (tmp, s)
}

fn appeler(s: &Services, nom: &str, args: Value) -> Result<Value, String> {
    chercher(nom).unwrap_or_else(|| panic!("{nom} absente du registre")).appeler(s, &Emetteur::muet(), args)
}

fn json_de<T: serde::Serialize>(r: Result<T, String>) -> Value {
    serde_json::to_value(r.unwrap()).unwrap()
}

fn id(n: usize) -> String {
    format!("{n}0000000-0000-4000-8000-000000000000")
}

#[test]
fn metadonnees_du_lot5() {
    for nom in ["proposer_fichier", "chercher_manquants"] {
        assert_eq!(chercher(nom).unwrap().chemins.len(), 1, "{nom}");
        assert!(matches!(chercher(nom).unwrap().chemins[0].mode, ModeChemin::Lecture));
    }
    assert!(chercher("proposer_fichier").unwrap().chemins[0].nom == "chemin");
    assert!(chercher("chercher_manquants").unwrap().chemins[0].nom == "dossier");
    for nom in ["verifier_manquants", "sonder_livre", "appliquer_relocalisations", "retirer_livres", "lancer_transfert"]
    {
        assert!(chercher(nom).unwrap().ecrit, "{nom} écrit");
    }
    assert!(!chercher("arreter_manquants").unwrap().asynchrone);
    assert!(!chercher("annuler_transfert").unwrap().asynchrone);
    for nom in [
        "infos_diagnostic",
        "texte_diagnostic",
        "configuration_biblio",
        "relire_bibliotheque",
        "rapport_livres",
        "diagnostic_memoire",
    ] {
        let d = chercher(nom).unwrap();
        assert!(!d.local && d.famille == "diagnostic", "{nom}");
    }
}

#[test]
fn manquants_identiques_via_le_registre() {
    let (_tmp, s) = services();
    let m = &s.manquants;
    assert_eq!(appeler(&s, "etat_manquants", Value::Null).unwrap(), json_de(manquants::etat_manquants::executer(m)));
    assert_eq!(appeler(&s, "arreter_manquants", json!({})).unwrap(), Value::Null);
    // Vérification : les fichiers n'existent pas, les trois livres deviennent manquants.
    let via = appeler(&s, "verifier_manquants", Value::Null).unwrap();
    assert_eq!(via, json_de(manquants::verifier_manquants::executer(m)));
    assert_eq!(appeler(&s, "etat_manquants", Value::Null).unwrap(), json_de(manquants::etat_manquants::executer(m)));
    assert_eq!(
        appeler(&s, "sonder_livre", json!({ "id": id(1) })).unwrap(),
        json_de(manquants::sonder_livre::executer(m, id(1)))
    );
    let e = manquants::sonder_livre::executer(m, "inconnu".into()).map(|_| ());
    assert_eq!(appeler(&s, "sonder_livre", json!({ "id": "inconnu" })).map(|_| ()), e);
    assert_eq!(
        appeler(&s, "proposer_fichier", json!({ "id": id(1), "chemin": "/nulle/part.cbz" })),
        manquants::proposer_fichier::executer(m, id(1), "/nulle/part.cbz".into())
            .map(|v| serde_json::to_value(v).unwrap())
    );
    let vide = tempfile::tempdir().unwrap();
    let dossier = vide.path().display().to_string();
    assert_eq!(
        appeler(&s, "chercher_manquants", json!({ "ids": [id(1), id(2)], "dossier": dossier })),
        manquants::chercher_manquants::executer(m, vec![id(1), id(2)], dossier.clone())
            .map(|v| serde_json::to_value(v).unwrap())
    );
    assert_eq!(
        appeler(&s, "preparer_retrait", json!({ "ids": [id(1), id(2)] })).unwrap(),
        json_de(manquants::preparer_retrait::executer(m, vec![id(1), id(2)]))
    );
    // Relocalisation vers un fichier absent : même résultat (bilan ou erreur) qu'en direct.
    let demande = DemandeRelocalisation {
        id: id(3),
        ancien: "/BD/inexistant/Thalor 3.cbz".into(),
        nouveau: "/nulle/part.cbz".into(),
    };
    let direct =
        manquants::appliquer_relocalisations::executer(m, vec![demande]).map(|v| serde_json::to_value(v).unwrap());
    let args =
        json!({ "demandes": [{ "id": id(3), "ancien": "/BD/inexistant/Thalor 3.cbz", "nouveau": "/nulle/part.cbz" }] });
    assert_eq!(appeler(&s, "appliquer_relocalisations", args), direct);
    // Retrait sans confirmation : même réponse ; avec confirmation : les fiches disparaissent.
    assert_eq!(
        appeler(&s, "retirer_livres", json!({ "ids": [id(1)], "confirme": false })),
        manquants::retirer_livres::executer(m, vec![id(1)], false).map(|v| serde_json::to_value(v).unwrap())
    );
    let avant = s.biblio.base().unwrap().len();
    appeler(&s, "retirer_livres", json!({ "ids": [id(1)], "confirme": true })).unwrap();
    assert_eq!(s.biblio.base().unwrap().len(), avant - 1);
    // Argument manquant : erreur de texte nommant la commande.
    assert!(appeler(&s, "retirer_livres", json!({ "ids": [] })).unwrap_err().contains("retirer_livres"));
}

#[test]
fn transfert_identique_via_le_registre() {
    let (_tmp, s) = services();
    let t = &s.transfert;
    assert_eq!(
        appeler(&s, "apercu_transfert", Value::Null).unwrap(),
        json_de(transfert::apercu_transfert::executer(t))
    );
    assert_eq!(appeler(&s, "annuler_transfert", json!({})).unwrap(), Value::Null);
    // Source ComicDb.xml absente : même erreur qu'en direct, la bibliothèque reste intacte.
    let demande: DemandeTransfert =
        serde_json::from_value(json!({ "source": "comicdb", "comicdb": "/nulle/part/ComicDb.xml" })).unwrap();
    let emetteur = Emetteur::muet();
    let direct = transfert::lancer_transfert::executer(&emetteur, t, demande).map(|v| serde_json::to_value(v).unwrap());
    let via = appeler(
        &s,
        "lancer_transfert",
        json!({ "demande": { "source": "comicdb", "comicdb": "/nulle/part/ComicDb.xml" } }),
    );
    assert_eq!(via, direct);
    assert_eq!(s.biblio.base().unwrap().len(), 3);
}

#[test]
fn diagnostic_identique_via_le_registre() {
    let (_tmp, s) = services();
    let b: &Biblio = &s.biblio;
    let direct = json_de(diagnostic::infos_diagnostic::executer(b));
    assert_eq!(appeler(&s, "infos_diagnostic", Value::Null).unwrap(), direct);
    assert_eq!(
        appeler(&s, "texte_diagnostic", json!({})).unwrap(),
        json!(diagnostic::texte_diagnostic::executer(b).unwrap())
    );
    assert_eq!(
        appeler(&s, "configuration_biblio", Value::Null).unwrap(),
        json_de(diagnostic::configuration_biblio::executer(b))
    );
    let requete = json!({ "tri": "serie", "sensTri": "asc", "groupe": null, "debut": 0, "nombre": 0 });
    let typee: RequeteLivres = serde_json::from_value(requete.clone()).unwrap();
    let rapport = diagnostic::rapport_livres::executer(b, typee, "Titre".into()).unwrap();
    assert_eq!(appeler(&s, "rapport_livres", json!({ "requete": requete, "titre": "Titre" })).unwrap(), json!(rapport));
    assert!(rapport.contains("Thalor"));
    // Relire : même état qu'en direct, le nombre de livres ne change pas.
    let via = appeler(&s, "relire_bibliotheque", Value::Null).unwrap();
    assert_eq!(via, json_de(diagnostic::relire_bibliotheque::executer(b)));
    assert_eq!(b.base().unwrap().len(), 3);
    // Mémoire : horodatage et mesures varient ; la forme et le nombre de livres sont ceux de l'appel direct.
    let via = appeler(&s, "diagnostic_memoire", Value::Null).unwrap();
    let direct = json_de(diagnostic::diagnostic_memoire::executer(b, &s.lecteur));
    assert_eq!(via["mesureDisponible"], direct["mesureDisponible"]);
    assert_eq!(via["nbLivres"], direct["nbLivres"]);
    assert_eq!(via["systeme"], direct["systeme"]);
}
