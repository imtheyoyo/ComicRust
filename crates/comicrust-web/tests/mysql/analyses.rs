//! Analyse périodique de la bibliothèque commune (`docs/docker/API.md`, section 13).

use super::autonome::finissant;
use super::horloge::*;
use super::*;

/// Base de ComicRust en service, `bd` surveillé, « toutes les heures » réglé par alice ; bob, autre administrateur ; lea
/// limitée à `bd/Serie`.
fn commune() -> Option<(Decor, String, String, Horloge)> {
    let d = decor_neuf()?;
    d.b.ok(&d.admin, "base_definir", d.demande_autonome(0));
    d.choisir(&d.admin, "commune", "aucun");
    d.b.ok(&d.admin, "ajouter_dossier", json!({ "chemin": d.b.chemin("bd") }));
    let (lea, bob) = (d.lea(), d.bob());
    d.choisir(&bob, "commune", "aucun");
    let h = Horloge::poser(&d.b, MIDI);
    let v = definir(&d.b, &d.admin, "commune", "1h");
    assert_eq!((&v["disponible"], &v["etat"]), (&json!(true), &json!("planifiee")), "{v}");
    h.avancer(HEURE);
    Some((d, lea, bob, h))
}

#[test]
fn commune_analysee_une_fois_pour_tous() {
    let Some((mut d, lea, bob, h)) = commune() else { return };
    let mut flux = d.b.flux(&lea);
    // Verrou tenu par une analyse d'un autre serveur : remise, sans échec.
    let verrou = d.verrou_long().expect("libre");
    assert_eq!(tour(&d.b), 1);
    let v = etat(&d.b, &bob, "commune");
    assert_eq!((&v["etat"], &v["dernier"]), (&json!("attente"), &Value::Null), "{v}");
    drop(verrou);
    h.avancer(600);
    assert_eq!((tour(&d.b), tour(&d.b)), (1, 0), "un passage, pas un par administrateur");
    let v = etat(&d.b, &bob, "commune");
    assert_eq!((&v["dernier"]["ajoutes"], &v["modifiable"]), (&json!(3), &json!(true)), "{v}");
    // Chacun voit les livres de ses dossiers, sans rien relancer.
    for (c, n) in [(&d.admin, 3), (&bob, 3), (&lea, 1)] {
        attendre_que("livres ajoutés", || ids(&d.b, c, None).len() == n);
    }
    assert_eq!(attendre(&mut flux, "event: analyse-auto-etat"), ());

    // Compte ordinaire : ni nombre, ni dossier, ni message.
    std::fs::rename(d.b.chemin("bd/Prive"), d.b.chemin("ailleurs")).unwrap();
    std::fs::rename(d.b.chemin("bd/Serie"), d.b.chemin("ailleurs2")).unwrap();
    std::fs::remove_file(d.b.chemin("bd/Album 01.cbz")).unwrap();
    h.avancer(HEURE);
    assert_eq!(tour(&d.b), 1);
    let v = etat(&d.b, &d.admin, "commune");
    assert_eq!(v["dernier"]["dossiersSautes"][0]["raison"], "vide", "{v}");
    let v = etat(&d.b, &lea, "commune");
    let champs: Vec<&String> = v["dernier"].as_object().unwrap().keys().collect();
    assert_eq!(champs, ["debut", "dureeSecondes", "fin"], "{v}");
    assert_eq!((&v["modifiable"], &v["detaillee"]), (&json!(false), &json!(false)));
    let sql = format!("SELECT COUNT(*) FROM {}.comicrust_books WHERE missing = 1", d.cr.neuve());
    assert_eq!(d.cr.conn.query_first::<u64, _>(&sql).unwrap(), Some(0));
    let args = json!({ "bibliotheque": "commune", "planification": { "frequence": "jamais" } });
    assert_eq!(d.b.statut(&lea, "analyse_auto_definir", args), 403);
    // Sa bibliothèque personnelle est suspendue.
    let p = etat(&d.b, &lea, "personnelle");
    assert_eq!((&p["disponible"], &p["etat"]), (&json!(false), &json!("inactive")), "{p}");

    // Remise des fichiers : retrouvés à leur place, rien n'est perdu.
    std::fs::rename(d.b.chemin("ailleurs2"), d.b.chemin("bd/Serie")).unwrap();
    assert_eq!(livre(&d.b, &lea, &finissant(&d.b, &lea, "Serie/a.cbz"))["manquant"], json!(false));

    // Base retirée, puis autre base : le réglage ne la suit pas.
    let revision = |d: &Decor| d.b.ok(&d.admin, "base_lire", json!({}))["revision"].as_u64().unwrap();
    let r = revision(&d);
    d.b.ok(&d.admin, "base_retirer", json!({ "revision": r }));
    assert_eq!(d.b.ok(&d.admin, "analyse_auto_lire", json!({}))["commune"], Value::Null);
    h.avancer(HEURE);
    assert_eq!(tour(&d.b), 0);
    let r = revision(&d);
    d.b.ok(&d.admin, "base_definir", d.demande(r));
    let v = etat(&d.b, &d.admin, "commune");
    assert_eq!((&v["disponible"], &v["planification"]["frequence"]), (&json!(false), &json!("jamais")), "{v}");
    assert!(v["motif"].as_str().unwrap().contains("ComicRack"), "{v}");
    let args = json!({ "bibliotheque": "commune", "planification": { "frequence": "1h" } });
    assert_eq!(d.b.statut(&d.admin, "analyse_auto_definir", args), 409);
    assert_eq!(tour(&d.b), 0);
}

/// Livre retiré par un administrateur : personne ne le ramène d'office. Base partagée en chemins Windows, liste dans une table
/// que les versions précédentes ignorent.
#[test]
fn livre_retire_de_la_commune() {
    let Some(mut d) = decor_neuf() else { return };
    let mut demande = d.demande_autonome(0);
    demande["correspondances"] = d.lignes();
    d.b.ok(&d.admin, "base_definir", demande);
    d.choisir(&d.admin, "commune", "aucun");
    d.b.ok(&d.admin, "ajouter_dossier", json!({ "chemin": d.b.chemin("bd") }));
    let bob = d.bob();
    d.choisir(&bob, "commune", "aucun");
    let h = Horloge::poser(&d.b, MIDI);
    definir(&d.b, &d.admin, "commune", "1h");
    h.avancer(HEURE);
    assert_eq!(tour(&d.b), 1);
    attendre_que("livres ajoutés", || ids(&d.b, &d.admin, None).len() == 3);
    let a = finissant(&d.b, &d.admin, "Serie/a.cbz");
    assert_eq!(d.b.ok(&d.admin, "retirer_livres", json!({ "ids": [a], "confirme": true }))["nb"], 1);
    let sql = format!("SELECT path FROM {}.comicrust_removed", d.cr.neuve());
    let l: Vec<String> = d.cr.conn.query(&sql).unwrap();
    assert!(l.len() == 1 && l[0].starts_with(r"\\") && l[0].ends_with(r"\Serie\a.cbz"), "{l:?}");
    h.avancer(HEURE);
    assert_eq!(tour(&d.b), 1);
    let v = etat(&d.b, &bob, "commune");
    assert_eq!((&v["dernier"]["ajoutes"], &v["dernier"]["ignores"]), (&json!(0), &json!(1)), "{v}");
    // Analyse demandée par l'autre administrateur.
    super::autonome::analyser(&d.b, &bob);
    attendre_que("livre revenu", || ids(&d.b, &d.admin, None).len() == 3);
    assert_eq!(d.cr.conn.query::<String, _>(&sql).unwrap(), Vec::<String>::new());
}

/// MySQL arrêté : échec propre, rien d'écrit, nouvel essai, reprise. Le mot de passe n'est nulle part.
#[test]
fn commune_injoignable_puis_revenue() {
    let Some((d, lea, _, h)) = commune() else { return };
    d.cr.relais.couper();
    assert_eq!(tour(&d.b), 1);
    let v = etat(&d.b, &d.admin, "commune");
    assert_eq!((&v["dernier"]["resultat"], &v["etat"]), (&json!("echec"), &json!("attente")), "{v}");
    assert!(!v.to_string().contains(SECRET.as_str()));
    assert!(!etat(&d.b, &lea, "commune").to_string().contains("127.0.0.1"));
    assert!(!std::fs::read_to_string(d.b.chemin("data/serveur/analyses.json")).unwrap().contains(SECRET.as_str()));
    d.cr.relais.retablir();
    assert_eq!(tour(&d.b), 0, "pas avant dix minutes");
    h.avancer(600);
    assert_eq!(tour(&d.b), 1);
    assert_eq!(etat(&d.b, &d.admin, "commune")["dernier"]["ajoutes"], 3);
}
