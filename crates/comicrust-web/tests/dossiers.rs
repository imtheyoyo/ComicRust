//! Dossiers partagés par compte (`docs/docker/API.md`, section 10) : frontière entre comptes, vérifiée à
//! travers le vrai serveur.

#![cfg(unix)]

mod commun;

use comicrust_web::commandes::{autorisee, AUTORISEES};
use commun::*;
use serde_json::{json, Value};
use std::os::unix::fs::symlink;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Ce qui ne doit apparaître dans aucune réponse d'un compte limité à `bd/A`.
const INTERDITS: [&str; 3] = ["secretissime", "interdit", "abusif"];

/// `bd/A` (Alpha 01 à 03, `sous/Sigma 01`), `bd/AB` (préfixe trompeur), `bd/Interdit`.
fn banc() -> (Banc, String) {
    let b = Banc::nouveau();
    for d in ["bd/A/sous", "bd/AB", "bd/Interdit"] {
        std::fs::create_dir_all(b.chemin(d)).unwrap();
    }
    for f in [
        "A/Alpha 01",
        "A/Alpha 02",
        "A/Alpha 03",
        "A/sous/Sigma 01",
        "AB/Abusif 01",
        "Interdit/Secretissime 01",
        "Interdit/Secretissime 02",
    ] {
        cbz(Path::new(&b.chemin(&format!("bd/{f}.cbz"))));
    }
    let admin = b.admin();
    (b, admin)
}

fn requete(liste: Option<&str>) -> Value {
    let tri = if liste.is_some() { "ordre" } else { "fichier" };
    json!({ "tri": tri, "sensTri": "asc", "debut": 0, "nombre": 5000, "liste": liste })
}

/// (nom du fichier sans extension, identifiant) des livres affichés, dans l'ordre.
fn livres(b: &Banc, c: &str, liste: Option<&str>) -> Vec<(String, String)> {
    let page = b.ok(c, "lister_livres", json!({ "requete": requete(liste) }));
    let l = page["livres"].as_array().unwrap();
    assert_eq!(page["total"], json!(l.len()));
    l.iter()
        .map(|x| {
            let nom = Path::new(x["fichier"].as_str().unwrap()).file_stem().unwrap().to_str().unwrap().to_string();
            (nom, x["id"].as_str().unwrap().to_string())
        })
        .collect()
}

fn noms(b: &Banc, c: &str, liste: Option<&str>) -> Vec<String> {
    livres(b, c, liste).into_iter().map(|l| l.0).collect()
}

fn id(b: &Banc, c: &str, nom: &str) -> String {
    livres(b, c, None).into_iter().find(|l| l.0 == nom).unwrap_or_else(|| panic!("{nom} absent")).1
}

/// Ouvre la bibliothèque du compte et analyse ses dossiers, sans en ajouter aucun.
fn analyser(b: &Banc, c: &str) {
    if b.ok(c, "ouvrir_bibliotheque", json!({}))["premierDemarrage"] == json!(true) {
        b.ok(c, "configurer_premier_demarrage", json!({ "choix": { "mode": "autonome" } }));
    }
    let mut flux = b.flux(c);
    b.ok(c, "lancer_scan", json!({}));
    attendre(&mut flux, "event: scan-termine");
}

fn partager(b: &Banc, admin: &str, compte: &str, dossiers: &[&str]) {
    let dossiers: Vec<String> = dossiers.iter().map(|d| b.chemin(d)).collect();
    b.ok(admin, "compte_definir_dossiers", json!({ "identifiant": compte, "dossiers": dossiers }));
}

fn creer_liste(b: &Banc, c: &str, nom: &str, livres: &[&String]) -> String {
    let r = b.ok(c, "creer_liste", json!({ "demande": { "type": "lecture", "nom": nom, "livres": livres } }));
    r["creee"].as_str().unwrap().to_string()
}

fn dossiers_de(b: &Banc, admin: &str, compte: &str) -> Value {
    let l = b.ok(admin, "comptes_lister", json!({}));
    let c = l.as_array().unwrap().iter().find(|c| c["identifiant"] == json!(compte)).unwrap().clone();
    json!([c["dossiers"], c["dossiersAbsents"]])
}

fn sans_fuite(quoi: &str, texte: &str, ids: &[String]) {
    let t = texte.to_lowercase();
    for m in INTERDITS.iter().map(|m| m.to_string()).chain(ids.iter().map(|i| i.to_lowercase())) {
        assert!(!t.contains(&m), "{quoi} révèle « {m} » : {texte}");
    }
}

#[test]
fn deux_comptes_disjoints_et_imbriques() {
    let (b, admin) = banc();
    let lea = b.compte_partage(&admin, "lea", &["bd/A"]);
    let tom = b.compte_partage(&admin, "tom", &["bd/A/sous", "bd/Interdit"]);
    // Surveillés d'office dès la première ouverture : rien à ajouter.
    analyser(&b, &lea);
    analyser(&b, &tom);
    assert_eq!(noms(&b, &lea, None), ["Alpha 01", "Alpha 02", "Alpha 03", "Sigma 01"]);
    assert_eq!(noms(&b, &tom, None), ["Sigma 01", "Secretissime 01", "Secretissime 02"]);
    assert_eq!(b.ok(&lea, "lister_dossiers", json!({})), json!([b.chemin("bd/A")]));

    // Racines : les dossiers partagés, sans parent au-dessus, puis l'extraction du compte seul.
    let cap = b.ok(&lea, "capacites", json!({}));
    let racines: Vec<_> = cap["racines"].as_array().unwrap().iter().map(|r| (&r["chemin"], &r["genre"])).collect();
    let attendues = [
        (&json!(b.chemin("bd/A")), &json!("bibliotheque")),
        (&json!(b.chemin("extraction/lea")), &json!("extraction")),
    ];
    assert_eq!(racines, attendues);
    let r = b.ok(&lea, "lister_repertoire", json!({ "chemin": b.chemin("bd/A") }));
    assert_eq!(r["parent"], json!(null));
    let r = b.ok(&lea, "lister_repertoire", json!({ "chemin": b.chemin("bd/A/sous") }));
    assert_eq!(r["parent"], json!(b.chemin("bd/A")));

    // Le livre et la page d'un compte ne sont pas ceux de l'autre, même pour un dossier commun.
    let (s_lea, s_tom) = (id(&b, &lea, "Sigma 01"), id(&b, &tom, "Sigma 01"));
    assert_eq!(b.couverture(&lea, &s_lea).statut, 200);
    assert_eq!(b.couverture(&lea, &s_tom).statut, 404);
    // Un administrateur voit tout, sans restriction.
    assert_eq!(dossiers_de(&b, &admin, "alice"), json!([null, null]));
    assert_eq!(b.ok(&admin, "capacites", json!({}))["racines"][0]["chemin"], json!(b.chemin("bd")));
}

#[test]
fn administration_des_dossiers() {
    let (b, admin) = banc();
    symlink(b.chemin("bd/Interdit"), b.chemin("bd/A/lien")).unwrap();
    let creer = |dossiers: Value, est_admin: bool| {
        let args = json!({ "identifiant": "lea", "motDePasse": MDP, "admin": est_admin, "dossiers": dossiers });
        b.statut(&admin, "compte_creer", args)
    };
    assert_eq!(creer(json!(null), false), 400);
    assert_eq!(creer(json!([]), false), 400);
    assert_eq!(creer(json!("bd"), false), 400);
    assert_eq!(creer(json!([3]), false), 400);
    assert_eq!(creer(json!([b.chemin("bd/A")]), true), 400);
    let traversee = format!("{}/../dehors", b.chemin("bd"));
    for non in ["dehors", "data", "extraction", "bd/absent", "bd/A/Alpha 01.cbz"].map(|d| b.chemin(d)) {
        assert_eq!(creer(json!([non]), false), 403, "{non}");
    }
    assert_eq!(creer(json!([b.chemin("bd/A"), traversee]), false), 403);
    // Le parent suffit, et le chemin enregistré est le vrai.
    let args = [b.chemin("bd/A/sous"), b.chemin("bd/A"), b.chemin("bd/AB"), b.chemin("bd/A/lien")];
    assert_eq!(creer(json!(args), false), 200);
    let attendus = json!([b.chemin("bd/A"), b.chemin("bd/AB"), b.chemin("bd/Interdit")]);
    assert_eq!(dossiers_de(&b, &admin, "lea"), json!([attendus, []]));

    let lea = Banc::cookie(&b.connexion("lea", MDP));
    let definir = |c: &str, qui: &str, d: Value| {
        b.statut(c, "compte_definir_dossiers", json!({ "identifiant": qui, "dossiers": d }))
    };
    assert_eq!(definir(&lea, "lea", json!([b.chemin("bd")])), 403);
    assert_eq!(definir(&admin, "alice", json!([])), 400);
    assert_eq!(definir(&admin, "inconnu", json!([])), 400);
    assert_eq!(definir(&admin, "lea", json!(null)), 400);
    assert_eq!(definir(&admin, "lea", json!([b.chemin("dehors")])), 403);
    assert_eq!(dossiers_de(&b, &admin, "lea")[0], attendus, "un refus ne change rien");

    // Disque absent : un dossier déjà partagé est gardé tel quel, et signalé.
    std::fs::rename(b.chemin("bd/AB"), b.chemin("bd/parti")).unwrap();
    assert_eq!(dossiers_de(&b, &admin, "lea"), json!([attendus, [b.chemin("bd/AB")]]));
    assert_eq!(definir(&admin, "lea", json!([b.chemin("bd/AB"), b.chemin("bd/A")])), 200);
    assert_eq!(dossiers_de(&b, &admin, "lea")[0], json!([b.chemin("bd/A"), b.chemin("bd/AB")]));
    // Le nom repris par un lien vers un dossier interdit n'ouvre rien.
    symlink(b.chemin("bd/Interdit"), b.chemin("bd/AB")).unwrap();
    assert_eq!(dossiers_de(&b, &admin, "lea")[1], json!([b.chemin("bd/AB")]));
    assert_eq!(b.statut(&lea, "lister_repertoire", json!({ "chemin": b.chemin("bd/AB") })), 403);
    // Pas encore partagé et absent : refusé.
    assert_eq!(definir(&admin, "lea", json!([b.chemin("bd/B-absent")])), 403);

    // Liste vide : plus aucun accès, extraction comprise.
    assert_eq!(definir(&admin, "lea", json!([])), 200);
    assert_eq!(b.ok(&lea, "capacites", json!({}))["racines"], json!([]));
    assert_eq!(b.statut(&lea, "lister_repertoire", json!({ "chemin": b.chemin("extraction/lea") })), 403);
}

/// Compte qui connaissait toute la bibliothèque, puis limité à `bd/A`.
struct Decor {
    b: Banc,
    admin: String,
    lea: String,
    /// Livres devenus masqués.
    masques: Vec<String>,
    /// Liste de lecture : Secretissime 01, Alpha 01, Secretissime 02, Alpha 02, Alpha 03.
    liste: String,
}

fn decor() -> Decor {
    let (b, admin) = banc();
    let lea = b.compte(&admin, "lea");
    analyser(&b, &lea);
    let i = |n: &str| id(&b, &lea, n);
    let (s1, s2, ab) = (i("Secretissime 01"), i("Secretissime 02"), i("Abusif 01"));
    let ordre = [&s1, &i("Alpha 01"), &s2, &i("Alpha 02"), &i("Alpha 03")];
    let liste = creer_liste(&b, &lea, "Mixte", &ordre);
    // Lecture commencée dans un livre qui sera masqué.
    let ouvert = b.ok(&lea, "ouvrir_livre", json!({ "id": s1 }));
    b.ok(&lea, "enregistrer_avancement", json!({ "jeton": ouvert["jeton"], "page": 1, "termine": false }));
    b.ok(&lea, "fermer_livre", json!({ "jeton": ouvert["jeton"] }));
    for f in ["bd/Interdit/Secretissime 01.cbz", "bd/A/Alpha 01.cbz"] {
        b.ok(&lea, "ajouter_recent", json!({ "chemin": b.chemin(f) }));
    }
    let champs = json!([{ "nom": "Writer", "valeur": "Auteur Secretissime" }]);
    b.ok(&lea, "appliquer_modifications", json!({ "demande": { "ids": [s1, s2], "champs": champs } }));
    let masques = vec![s1.clone(), s2.clone(), ab];
    partager(&b, &admin, "lea", &["bd/A"]);
    Decor { b, admin, lea, masques, liste }
}

/// Arguments valables pour chaque nom d'argument du registre. Un nom inconnu fait échouer le test : une
/// commande nouvelle doit être balayée elle aussi.
fn argument(d: &Decor, commande: &str, nom: &str, liste: &str, livre: &str) -> Value {
    let livre_attendu = ["detail_livre", "ouvrir_livre", "lire_pages", "sonder_livre", "proposer_fichier"];
    match nom {
        "id" if livre_attendu.contains(&commande) => json!(livre),
        "id" if commande.ends_with("_theme") => json!("classique"),
        "id" | "glissee" => json!(liste),
        "cible" => json!(d.liste),
        "ids" | "livres" => json!([livre]),
        "chemin" => match commande {
            "ajouter_dossier" | "retirer_dossier" => json!(d.b.chemin("bd/A")),
            "analyser_cbl" | "importer_cbl" => json!(d.b.chemin("bd/A/tout.cbl")),
            "exporter_cbl" => json!(d.b.chemin("extraction/lea/export.cbl")),
            _ => json!(d.b.chemin("bd/A/Alpha 01.cbz")),
        },
        "fichier" => json!(d.b.chemin("bd/A/Alpha 01.cbz")),
        "dossier" if commande == "extraire_pages" => json!(d.b.chemin("extraction/lea")),
        "dossier" => json!(d.b.chemin("bd/A")),
        "requete" => requete(Some(liste)),
        "choix" => json!({ "mode": "autonome" }),
        "champ" => json!("Writer"),
        "texte" | "cle" => json!("a"),
        "images" => json!([0]),
        "demande" if commande == "creer_liste" => json!({ "type": "lecture", "nom": "Neuve", "livres": [livre] }),
        "demande" => json!({ "ids": [livre], "champs": [{ "nom": "Notes", "valeur": "vu" }] }),
        "demandes" | "champs" | "existantes" | "pages" => json!([]),
        "groupes" | "series" => json!(["Alpha"]),
        "groupe" | "serie" => json!("Alpha"),
        "nom" | "titre" => json!("Essai"),
        "css" => json!(":root { --cr-fond: #fff; }"),
        "erreur" => json!({ "message": "essai" }),
        "reglages" | "preferences" => json!({}),
        "confirme" | "lu" | "tout" | "haut" | "termine" => json!(true),
        "insertion" | "page" | "position" => json!(0),
        "max" => json!(100),
        "place" => json!("apres"),
        "operation" => json!({ "op": "x" }),
        "type_critere" => json!("ComicBookSeriesMatcher"),
        "jeton" => json!("inconnu"),
        "criteres" | "ancien" | "apres_liste" | "parent" | "liste_affichee" | "remplace" | "combinaison"
        | "description" => json!(null),
        autre => panic!("argument à classer dans ce test : {commande}.{autre}"),
    }
}

#[test]
fn aucune_commande_ne_franchit_la_limite() {
    let d = decor();
    let (b, lea) = (&d.b, d.lea.as_str());
    symlink(b.chemin("bd/Interdit"), b.chemin("bd/A/lien")).unwrap();
    symlink(b.chemin("bd/A"), b.chemin("bd/Interdit/retour")).unwrap();
    let mauvais = [
        "bd/Interdit/Secretissime 01.cbz",
        "bd/Interdit",
        "bd/AB/Abusif 01.cbz",
        "bd/AB",
        "bd",
        "bd/A/lien",
        "bd/A/lien/Secretissime 01.cbz",
        "bd/A/../Interdit/Secretissime 01.cbz",
        "bd/Interdit/retour/Alpha 01.cbz",
        "bd/Interdit/absent.cbz",
        "extraction",
        "extraction/tom",
        "data/comptes.json",
    ];
    let chemins: Vec<String> = mauvais.iter().map(|m| b.chemin(m)).collect();
    let visible = id(b, lea, "Alpha 01");
    let camel = |a: &str| {
        let mut mots = a.split('_');
        let debut = mots.next().unwrap().to_string();
        mots.fold(debut, |s, m| s + &m[..1].to_uppercase() + &m[1..])
    };
    let interdit = &d.masques[0];
    let (mut chemins_essayes, mut ids_essayes) = (0, 0);
    for nom in AUTORISEES {
        let valables = |liste: &str| -> serde_json::Map<String, Value> {
            let a = autorisee(nom).unwrap().arguments.iter();
            a.map(|a| (camel(a), argument(&d, nom, a, liste, &visible))).collect()
        };
        for a in autorisee(nom).unwrap().arguments {
            // Livre masqué, dans n'importe quel argument et sous n'importe quelle forme.
            let maj = interdit.to_uppercase();
            for v in [json!(interdit), json!([visible, maj]), json!({ "ids": [interdit] }), json!([{ "id": interdit }])]
            {
                let mut args = valables(&d.liste);
                args.insert(camel(a), v);
                assert_eq!(b.statut(lea, nom, Value::Object(args)), 403, "{nom}.{a}");
                ids_essayes += 1;
            }
            // Simple comparaison de texte avec ce que le compte voit : sans effet, mais pas un refus.
            let compare = ["retirer_dossier", "retirer_recent"].contains(nom);
            if ["chemin", "dossier", "fichier"].contains(a) {
                for m in &chemins {
                    let mut args = valables(&d.liste);
                    args.insert(camel(a), json!(m));
                    let r = b.cmd(lea, nom, Value::Object(args));
                    assert_eq!(r.statut, if compare { 200 } else { 403 }, "{nom}.{a} {m} : {}", r.texte());
                    if !compare {
                        assert!(r.texte().starts_with("Chemin refusé"), "{nom} : {}", r.texte());
                    }
                    chemins_essayes += 1;
                }
            }
        }
    }
    assert!(chemins_essayes > 100 && ids_essayes > 300, "{chemins_essayes} {ids_essayes}");
    for m in &chemins {
        assert_eq!(b.statut(lea, "lister_repertoire", json!({ "chemin": m })), 403, "{m}");
        let demande = json!([{ "id": visible, "ancien": b.chemin("bd/A/Alpha 01.cbz"), "nouveau": m }]);
        assert_eq!(b.statut(lea, "appliquer_relocalisations", json!({ "demandes": demande })), 403, "{m}");
    }
    for m in &d.masques {
        assert_eq!(b.couverture(lea, m).statut, 403);
    }
}

#[test]
fn aucune_reponse_ne_mentionne_un_livre_masque() {
    let d = decor();
    let (b, lea) = (&d.b, d.lea.as_str());
    let visible = id(b, lea, "Alpha 01");
    let cbl = "<ReadingList><Name>Tout</Name><Books><Book Series=\"Alpha\" Number=\"1\"/></Books></ReadingList>";
    std::fs::write(b.chemin("bd/A/tout.cbl"), cbl).unwrap();
    let mut flux = b.flux(lea);
    let mut echecs = Vec::new();
    for nom in AUTORISEES {
        // Une copie par commande : certaines la suppriment ou la convertissent.
        let copie = b.ok(lea, "dupliquer_liste", json!({ "id": d.liste }))["creee"].as_str().unwrap().to_string();
        let args: serde_json::Map<String, Value> = autorisee(nom)
            .unwrap()
            .arguments
            .iter()
            .map(|a| {
                let mut mots = a.split('_');
                let debut = mots.next().unwrap().to_string();
                let cle = mots.fold(debut, |s, m| s + &m[..1].to_uppercase() + &m[1..]);
                (cle, argument(&d, nom, a, &copie, &visible))
            })
            .collect();
        // Ferait disparaître le livre dont les autres commandes ont besoin ; essayée par ailleurs.
        if *nom == "retirer_livres" {
            continue;
        }
        let r = b.cmd(lea, nom, Value::Object(args));
        sans_fuite(nom, &r.texte(), &d.masques);
        if r.statut != 200 {
            echecs.push(*nom);
        }
        if *nom == "retirer_dossier" {
            b.ok(lea, "ajouter_dossier", json!({ "chemin": b.chemin("bd/A") }));
        }
        while b.serveur.profil(&b.serveur.magasin.utilisateur("lea").unwrap()).unwrap().services.biblio.est_occupee() {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    // Commandes que ces arguments ne font pas aboutir ; toutes les autres ont vraiment répondu.
    let attendus = [
        "supprimer_theme", // thème livré
        "url_page_base",   // jeton inconnu
        "enregistrer_avancement",
        "transformer_pages",
        "infos_conversion", // pas une liste intelligente
        "convertir_en_lecture",
        "deplacer_groupes_liste", // vue non groupée
        "decaler_groupe_liste",
        "nouveau_critere",
        "lire_criteres",
        "apercu_criteres",
        "enregistrer_criteres",
    ];
    for e in &echecs {
        assert!(attendus.contains(e), "{e} devrait répondre");
    }
    let export = std::fs::read_to_string(b.chemin("extraction/lea/export.cbl")).unwrap();
    assert!(export.contains("Alpha"));
    sans_fuite("export .cbl", &export, &d.masques);

    // Totaux et propositions.
    assert_eq!(b.ok(lea, "infos_diagnostic", json!({}))["nbLivres"], json!(4));
    let arbre = b.ok(lea, "arbre_listes", json!({}));
    let l = arbre["listes"].as_array().unwrap().iter().find(|l| l["id"] == json!(d.liste)).unwrap();
    assert_eq!(l["nbLivres"], json!(3));
    assert_eq!(b.ok(lea, "jauges_listes", json!({}))["listes"][&d.liste]["total"], json!(3));
    let p = b.ok(lea, "proposer_valeurs", json!({ "champ": "Writer", "texte": "", "tout": true, "max": 100 }));
    assert_eq!(p, json!([]));

    // Événements : rien non plus, bilan d'analyse compris.
    b.ok(lea, "lancer_scan", json!({}));
    let mut recu = String::new();
    while !recu.contains("event: scan-termine") || !recu.contains("event: scan-bilan") {
        let mut ligne = String::new();
        assert!(std::io::BufRead::read_line(&mut flux, &mut ligne).unwrap() > 0);
        recu.push_str(&ligne);
    }
    sans_fuite("événements", &recu, &d.masques);
}

#[test]
fn retrait_puis_remise_rend_avancement_listes_et_recents() {
    let d = decor();
    let (b, lea) = (&d.b, d.lea.as_str());
    let i = |n: &str| id(b, lea, n);
    assert_eq!(noms(b, lea, Some(&d.liste)), ["Alpha 01", "Alpha 02", "Alpha 03"]);
    assert_eq!(b.ok(lea, "lire_recents", json!({})).as_array().unwrap().len(), 1);
    assert_eq!(b.ok(lea, "etat_historique", json!({}))["taille"], json!(0), "rien à annuler sur un livre masqué");

    // Tout ce qui écrit, pendant que les livres sont masqués.
    analyser(b, lea);
    b.ok(lea, "verifier_manquants", json!({}));
    b.ok(lea, "relire_bibliotheque", json!({}));
    b.ok(lea, "vider_recents", json!({}));
    b.ok(lea, "retirer_recent", json!({ "chemin": b.chemin("bd/Interdit/Secretissime 01.cbz") }));
    b.ok(lea, "retirer_dossier", json!({ "chemin": b.chemin("bd") }));
    b.ok(lea, "marquer_lecture", json!({ "ids": [i("Alpha 02")], "lu": true }));
    b.ok(lea, "renommer_liste", json!({ "id": d.liste, "nom": "Renommée" }));
    // Alpha 02 monte d'un cran (devant Alpha 01, sans compter le livre masqué entre les deux) ;
    // Sigma est inséré au rang 2 de ce que le compte voit ; Alpha 03 est retiré.
    b.ok(lea, "decaler_livres_liste", json!({ "id": d.liste, "livres": [i("Alpha 02")], "haut": true }));
    b.ok(lea, "ajouter_livres_liste", json!({ "id": d.liste, "livres": [i("Sigma 01")], "position": 1 }));
    b.ok(lea, "retirer_livres_liste", json!({ "id": d.liste, "livres": [i("Alpha 03")] }));
    assert_eq!(noms(b, lea, Some(&d.liste)), ["Alpha 02", "Sigma 01", "Alpha 01"]);
    b.ok(lea, "retirer_livres", json!({ "ids": [i("Alpha 03")], "confirme": true }));

    partager(b, &d.admin, "lea", &["bd"]);
    let tous = livres(b, lea, None);
    assert_eq!(tous.len(), 7, "8 livres moins celui retiré : {tous:?}");
    for m in &d.masques {
        assert!(tous.iter().any(|l| l.1 == *m), "même identifiant qu'avant");
    }
    assert_eq!(
        noms(b, lea, Some(&d.liste)),
        ["Secretissime 01", "Alpha 02", "Sigma 01", "Alpha 01", "Secretissime 02"]
    );
    let detail = b.ok(lea, "detail_livre", json!({ "id": d.masques[0] }));
    assert_eq!((&detail["pageCourante"], &detail["scenariste"]), (&json!(1), &json!("Auteur Secretissime")));
    assert_eq!(detail["manquant"], json!(false));
    assert_eq!(b.ok(lea, "ouvrir_livre", json!({ "id": d.masques[0] }))["pageReprise"], json!(1));
    let recents = b.ok(lea, "lire_recents", json!({})).to_string();
    assert!(recents.contains("Secretissime 01") && !recents.contains("Alpha"), "{recents}");
    // L'analyse les reconnaît : ni doublon ni livre manquant.
    analyser(b, lea);
    assert_eq!(livres(b, lea, None).len(), 8, "Alpha 03 est de nouveau trouvé");
    assert_eq!(b.ok(lea, "etat_manquants", json!({}))["nbManquants"], json!(0));
}

#[test]
fn changement_immediat_livre_ouvert_evenements_et_mcp() {
    let (b, admin) = banc();
    let lea = b.compte(&admin, "lea");
    analyser(&b, &lea);
    let (secret, alpha) = (id(&b, &lea, "Secretissime 01"), id(&b, &lea, "Alpha 01"));
    assert_eq!(b.couverture(&lea, &secret).statut, 200);
    let base =
        |livre: &str| b.ok(&lea, "ouvrir_livre", json!({ "id": livre }))["urlBase"].as_str().unwrap().to_string();
    let page = format!("{}/0", base(&secret));
    assert_eq!(b.get(&page, &lea).statut, 200);
    let jeton = b.ok(&lea, "jeton_creer", json!({ "libelle": "ia" }))["jeton"].as_str().unwrap().to_string();
    let mcp = |nom: &str, args: Value| {
        let params = json!({ "name": "executer_commande", "arguments": { "nom": nom, "arguments": args } });
        let corps = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params }).to_string();
        let porteur = format!("Bearer {jeton}");
        let entetes = [("Content-Type", "application/json"), ("Authorization", porteur.as_str())];
        b.requete("POST", "/mcp", &entetes, corps.as_bytes()).json()["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert!(mcp("detail_livre", json!({ "id": secret })).contains("Secretissime"));

    let ancien = b.serveur.profil(&b.serveur.magasin.utilisateur("lea").unwrap()).unwrap();
    let mut flux = b.flux(&lea);
    partager(&b, &admin, "lea", &["bd/A"]);
    attendre(&mut flux, "event: dossiers-partages-modifies");
    attendre(&mut flux, "data: {}");
    // La page était en cache : le livre est fermé, session et jeton inchangés.
    assert_eq!(b.get(&page, &lea).statut, 404);
    assert_eq!(b.couverture(&lea, &secret).statut, 403);
    assert_eq!(b.statut(&lea, "ouvrir_livre", json!({ "id": secret })), 403);
    assert_eq!(b.get(&format!("{}/0", base(&alpha)), &lea).statut, 200, "un livre permis se rouvre aussitôt");
    let fichier = b.chemin("bd/Interdit/Secretissime 01.cbz");
    for (nom, args) in [
        ("detail_livre", json!({ "id": secret })),
        ("ouvrir_fichier", json!({ "chemin": fichier })),
        ("lister_repertoire", json!({ "chemin": b.chemin("bd") })),
    ] {
        let texte = mcp(nom, args);
        assert!(texte.starts_with("403"), "{nom} : {texte}");
    }
    sans_fuite("MCP", &mcp("lister_livres", json!({ "requete": requete(None) })), std::slice::from_ref(&secret));

    // Un fil de l'ancien profil encore vivant ne lit plus rien et ne dit plus rien.
    assert!(ancien.est_revoque());
    assert!(ancien.services.biblio.couverture(&secret).is_err());
    assert!(ancien.services.lecteur.ouvrir_livre(&secret).is_err());
    ancien.emetteur.emettre("bibliotheque-modifiee", json!({ "ids": [secret] }));
    b.ok(&lea, "marquer_lecture", json!({ "ids": [id(&b, &lea, "Alpha 02")], "lu": true }));
    let mut ligne = String::new();
    while !ligne.starts_with("data: ") || ligne.contains("taille") {
        ligne.clear();
        std::io::BufRead::read_line(&mut flux, &mut ligne).unwrap();
        assert!(!ligne.contains(&secret), "{ligne}");
    }
}

#[test]
fn analyse_en_cours_arretee_par_un_changement() {
    let (b, admin) = banc();
    let lea = b.compte(&admin, "lea");
    analyser(&b, &lea);
    let profil = b.serveur.profil(&b.serveur.magasin.utilisateur("lea").unwrap()).unwrap();
    for i in 0..400 {
        std::fs::copy(b.chemin("bd/A/Alpha 01.cbz"), b.chemin(&format!("bd/Interdit/Secretissime {i:04}.cbz")))
            .unwrap();
    }
    let mut flux = b.flux(&lea);
    b.ok(&lea, "lancer_scan", json!({}));
    partager(&b, &admin, "lea", &["bd/A"]);
    assert!(!profil.services.biblio.est_occupee(), "travaux finis avant la réponse");
    attendre(&mut flux, "event: dossiers-partages-modifies");
    assert_eq!(livres(&b, &lea, None).len(), 4);
    // Une nouvelle analyse part aussitôt, limitée aux dossiers partagés, et ne marque rien manquant.
    analyser(&b, &lea);
    assert_eq!(livres(&b, &lea, None).len(), 4);
    partager(&b, &admin, "lea", &["bd"]);
    analyser(&b, &lea);
    assert_eq!(b.ok(&lea, "etat_manquants", json!({}))["nbManquants"], json!(0));
    let mut tous = noms(&b, &lea, None);
    tous.sort();
    let n = tous.len();
    tous.dedup();
    assert_eq!((n, tous.len()), (408, 408), "aucun doublon");
}

#[test]
fn aucune_reponse_tardive_apres_un_changement() {
    let d = decor();
    let (b, lea) = (&d.b, d.lea.as_str());
    let (restreint, fini) = (AtomicBool::new(true), AtomicBool::new(false));
    std::thread::scope(|s| {
        for nom in ["lister_livres", "lister_piles", "rapport_livres", "lire_recents"] {
            let (restreint, fini, d) = (&restreint, &fini, &d);
            s.spawn(move || {
                let mut vus = 0;
                while !fini.load(Ordering::SeqCst) {
                    // Restreint avant l'envoi et encore après la réponse : elle ne doit rien contenir.
                    let avant = restreint.load(Ordering::SeqCst);
                    let r = b.cmd(lea, nom, json!({ "requete": requete(None), "titre": "" }));
                    assert!([200, 409].contains(&r.statut), "{nom} : {}", r.texte());
                    if avant && restreint.load(Ordering::SeqCst) {
                        sans_fuite(nom, &r.texte(), &d.masques);
                        vus += 1;
                    }
                }
                assert!(vus > 0);
            });
        }
        for _ in 0..15 {
            restreint.store(false, Ordering::SeqCst);
            partager(b, &d.admin, "lea", &["bd"]);
            std::thread::sleep(Duration::from_millis(30));
            partager(b, &d.admin, "lea", &["bd/A"]);
            restreint.store(true, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(60));
        }
        fini.store(true, Ordering::SeqCst);
    });
}

#[test]
fn liens_vers_un_dossier_interdit() {
    let (b, admin) = banc();
    symlink(b.chemin("bd/Interdit/Secretissime 01.cbz"), b.chemin("bd/A/Lien 01.cbz")).unwrap();
    symlink(b.chemin("bd/Interdit"), b.chemin("bd/A/dossier")).unwrap();
    // Dossier d'images contenant un lien vers une image interdite.
    std::fs::create_dir(b.chemin("bd/A/images")).unwrap();
    std::fs::write(b.chemin("bd/A/images/1.png"), png(50)).unwrap();
    std::fs::write(b.chemin("bd/Interdit/p.png"), png(150)).unwrap();
    symlink(b.chemin("bd/Interdit/p.png"), b.chemin("bd/A/images/2.png")).unwrap();
    // L'administrateur, lui, voit le lien (sa cible est dans la bibliothèque).
    analyser_admin(&b, &admin);
    assert!(noms(&b, &admin, None).contains(&"Lien 01".to_string()));

    let lea = b.compte_partage(&admin, "lea", &["bd/A"]);
    analyser(&b, &lea);
    assert_eq!(noms(&b, &lea, None), ["Alpha 01", "Alpha 02", "Alpha 03", "Sigma 01"]);
    for f in ["bd/A/Lien 01.cbz", "bd/A/images", "bd/A/images/1.png", "bd/A/images/2.png", "bd/A/dossier"] {
        assert_eq!(b.statut(&lea, "ouvrir_fichier", json!({ "chemin": b.chemin(f) })), 403, "{f}");
    }
    let r = b.ok(&lea, "lister_repertoire", json!({ "chemin": b.chemin("bd/A") })).to_string();
    assert!(!r.contains("Lien 01") && !r.contains("\"dossier\"}") && r.contains("Alpha 01"), "{r}");

    // Livre connu remplacé par un lien : refusé tout de suite, masqué à la relecture.
    let alpha = id(&b, &lea, "Alpha 01");
    std::fs::remove_file(b.chemin("bd/A/Alpha 01.cbz")).unwrap();
    symlink(b.chemin("bd/Interdit/Secretissime 01.cbz"), b.chemin("bd/A/Alpha 01.cbz")).unwrap();
    assert_eq!(b.couverture(&lea, &alpha).statut, 403);
    assert_eq!(b.statut(&lea, "ouvrir_livre", json!({ "id": alpha })), 403);
    let profil = b.serveur.profil(&b.serveur.magasin.utilisateur("lea").unwrap()).unwrap();
    assert!(
        profil.services.biblio.couverture(&alpha).is_err() && profil.services.lecteur.ouvrir_livre(&alpha).is_err()
    );
    b.ok(&lea, "relire_bibliotheque", json!({}));
    assert_eq!(noms(&b, &lea, None), ["Alpha 02", "Alpha 03", "Sigma 01"]);
}

fn analyser_admin(b: &Banc, admin: &str) {
    b.bibliotheque(admin);
}

#[test]
fn surveillance_d_office_et_choix_du_compte() {
    let (b, admin) = banc();
    let lea = b.compte_partage(&admin, "lea", &["bd/A"]);
    let surveilles = |b: &Banc, c: &str| b.ok(c, "lister_dossiers", json!({}));
    b.ok(&lea, "configurer_premier_demarrage", json!({ "choix": { "mode": "autonome" } }));
    assert_eq!(surveilles(&b, &lea), json!([b.chemin("bd/A")]));
    // Ajout par l'administrateur : surveillé sans rien faire.
    partager(&b, &admin, "lea", &["bd/A", "bd/AB"]);
    assert_eq!(surveilles(&b, &lea), json!([b.chemin("bd/A"), b.chemin("bd/AB")]));
    // Retiré par le compte : le reste, même après un autre changement et un redémarrage.
    b.ok(&lea, "retirer_dossier", json!({ "chemin": b.chemin("bd/A") }));
    partager(&b, &admin, "lea", &["bd/A", "bd/AB", "bd/Interdit"]);
    let b = b.relancer();
    let lea = Banc::cookie(&b.connexion("lea", MDP));
    let admin = Banc::cookie(&b.connexion("alice", MDP));
    assert_eq!(surveilles(&b, &lea), json!([b.chemin("bd/AB"), b.chemin("bd/Interdit")]));
    // Le compte peut le remettre, ou un sous-dossier, mais rien d'autre (pas même son extraction).
    b.ok(&lea, "ajouter_dossier", json!({ "chemin": b.chemin("bd/A/sous") }));
    for non in ["bd", "extraction/lea"] {
        assert_eq!(b.statut(&lea, "ajouter_dossier", json!({ "chemin": b.chemin(non) })), 403, "{non}");
    }
    // Plus partagé, puis partagé de nouveau : surveillé d'office.
    partager(&b, &admin, "lea", &["bd/AB"]);
    assert_eq!(surveilles(&b, &lea), json!([b.chemin("bd/AB")]));
    partager(&b, &admin, "lea", &["bd/A", "bd/AB"]);
    assert_eq!(surveilles(&b, &lea), json!([b.chemin("bd/A"), b.chemin("bd/AB")]), "le parent suffit");
    // Réduit à un sous-dossier, puis élargi : le sous-dossier ne reste pas à côté de son parent.
    partager(&b, &admin, "lea", &["bd/A/sous", "bd/AB"]);
    assert_eq!(surveilles(&b, &lea), json!([b.chemin("bd/A/sous"), b.chemin("bd/AB")]));
    partager(&b, &admin, "lea", &["bd/A", "bd/AB"]);
    assert_eq!(surveilles(&b, &lea), json!([b.chemin("bd/A"), b.chemin("bd/AB")]));
    // Parent retiré par le compte : son choix d'un sous-dossier est gardé, le parent ne revient pas ; rien ne
    // revient non plus quand le partage se réduit à une partie de ce qu'il a retiré.
    b.ok(&lea, "retirer_dossier", json!({ "chemin": b.chemin("bd/A") }));
    b.ok(&lea, "ajouter_dossier", json!({ "chemin": b.chemin("bd/A/sous") }));
    partager(&b, &admin, "lea", &["bd/A"]);
    assert_eq!(surveilles(&b, &lea), json!([b.chemin("bd/A/sous")]));
    b.ok(&lea, "retirer_dossier", json!({ "chemin": b.chemin("bd/A/sous") }));
    partager(&b, &admin, "lea", &["bd/A/sous"]);
    assert_eq!(surveilles(&b, &lea), json!([]));
}

#[test]
fn extraction_rangee_par_livre() {
    let (b, admin) = banc();
    let lea = b.compte_partage(&admin, "lea", &["bd/A"]);
    b.ok(&lea, "capacites", json!({}));
    cbz(Path::new(&b.chemin("bd/A/lea.cbz")));
    let extraire = |c: &str, livre: &str, dossier: &str| {
        let args = json!({ "fichier": b.chemin(livre), "images": [0], "dossier": b.chemin(dossier) });
        b.cmd(c, "extraire_pages", args)
    };
    let range = |c: &str, livre: &str, dossier: &str, attendu: &str| {
        let r = extraire(c, livre, dossier);
        assert_eq!(r.statut, 200, "{}", r.texte());
        assert_eq!(r.json()["dossier"], json!(b.chemin(attendu)), "{livre} dans {dossier}");
        r.json()["fichiers"][0].as_str().unwrap().to_string()
    };
    assert_eq!(range(&lea, "bd/A/Alpha 01.cbz", "extraction/lea", "extraction/lea/Alpha 01"), "001_p1.png");
    assert_eq!(
        range(&lea, "bd/A/Alpha 01.cbz", "extraction/lea/Alpha 01", "extraction/lea/Alpha 01"),
        "001_p1 (2).png"
    );
    // Un livre au nom du compte ne se confond pas avec l'espace du compte.
    range(&lea, "bd/A/lea.cbz", "extraction/lea", "extraction/lea/lea");
    range(&admin, "bd/A/lea.cbz", "extraction", "extraction/lea (livre)");

    // Lien à la place du dossier du livre : refusé, rien n'est écrit au bout.
    symlink(b.chemin("dehors"), b.chemin("extraction/lea/Alpha 02")).unwrap();
    assert_eq!(extraire(&lea, "bd/A/Alpha 02.cbz", "extraction/lea").statut, 500);
    assert_eq!(extraire(&lea, "bd/A/Alpha 02.cbz", "extraction/lea/Alpha 02").statut, 403);
    assert_eq!(std::fs::read_dir(b.chemin("dehors")).unwrap().count(), 1);
    // Aucune page extraite : aucun dossier.
    let args =
        json!({ "fichier": b.chemin("bd/A/Alpha 03.cbz"), "images": [99], "dossier": b.chemin("extraction/lea/n") });
    assert_eq!(b.statut(&lea, "extraire_pages", args), 500);
    assert!(!Path::new(&b.chemin("extraction/lea/n")).exists());
    let mal = json!({ "fichier": b.chemin("bd/A/Alpha 03.cbz"), "images": "0", "dossier": b.chemin("extraction/lea") });
    assert_eq!(b.statut(&lea, "extraire_pages", mal), 400);
}

#[test]
fn compte_de_la_0_1_1_sans_liste() {
    let (b, admin) = banc();
    let lea = b.compte(&admin, "lea");
    analyser(&b, &lea);
    let liste = creer_liste(&b, &lea, "À lire", &[&id(&b, &lea, "Alpha 02")]);
    let jeton = b.ok(&lea, "jeton_creer", json!({ "libelle": "ia" }))["jeton"].as_str().unwrap().to_string();
    // comptes.json tel que l'écrit la 0.1.1 : sans les champs de la 0.2.0.
    let chemin = b.chemin("data/comptes.json");
    let mut v: Value = serde_json::from_slice(&std::fs::read(&chemin).unwrap()).unwrap();
    v.as_object_mut().unwrap().remove("extractions");
    for c in v["comptes"].as_array_mut().unwrap() {
        c.as_object_mut().unwrap().remove("dossiers");
        c.as_object_mut().unwrap().remove("extraction");
    }
    let avant = v.clone();
    std::fs::write(&chemin, v.to_string()).unwrap();

    let b = b.relancer();
    let admin = Banc::cookie(&b.connexion("alice", MDP));
    let lea = Banc::cookie(&b.connexion("lea", MDP));
    assert!(b.serveur.magasin.compte_du_jeton(&jeton).is_some());
    assert_eq!(dossiers_de(&b, &admin, "lea"), json!([[], []]));
    assert_eq!(noms(&b, &lea, None), Vec::<String>::new());
    assert_eq!(b.ok(&lea, "capacites", json!({}))["racines"], json!([]));
    assert_eq!(b.statut(&lea, "lancer_scan", json!({})), 500, "aucun dossier à analyser");
    assert_eq!(b.statut(&lea, "ouvrir_fichier", json!({ "chemin": b.chemin("bd/A/Alpha 01.cbz") })), 403);
    // Relu sans perte : rien n'a été réécrit.
    let apres: Value = serde_json::from_slice(&std::fs::read(&chemin).unwrap()).unwrap();
    assert_eq!(avant, apres);

    partager(&b, &admin, "lea", &["bd/A"]);
    assert_eq!(noms(&b, &lea, None).len(), 4);
    assert_eq!(noms(&b, &lea, Some(&liste)), ["Alpha 02"]);
}

#[test]
fn extraction_propre_au_compte_et_jamais_reprise() {
    let (b, admin) = banc();
    // Piège posé d'avance : un lien au nom du compte, vers l'extérieur.
    symlink(b.chemin("dehors"), b.chemin("extraction/lea")).unwrap();
    let racine = |c: &str| {
        let cap = b.ok(c, "capacites", json!({}));
        let r = cap["racines"].as_array().unwrap().iter().find(|r| r["genre"] == json!("extraction")).unwrap().clone();
        r["chemin"].as_str().unwrap().to_string()
    };
    let extraire = |c: &str, dossier: &str| {
        let args = json!({ "fichier": b.chemin("bd/A/Alpha 01.cbz"), "images": [0], "dossier": dossier });
        b.statut(c, "extraire_pages", args)
    };
    let lea = b.compte_partage(&admin, "lea", &["bd/A"]);
    assert_eq!(racine(&lea), b.chemin("extraction/lea-2"), "le lien n'est pas suivi");
    let tom = b.compte_partage(&admin, "tom", &["bd/A"]);
    assert_eq!(racine(&tom), b.chemin("extraction/tom"));
    assert_eq!(extraire(&lea, &b.chemin("extraction/lea-2/x")), 200);
    for non in ["extraction", "extraction/lea", "extraction/tom", "extraction/neuf", "bd/A"] {
        assert_eq!(extraire(&lea, &b.chemin(non)), 403, "{non}");
    }
    let extraite = b.chemin("extraction/lea-2/x/Alpha 01/001_p1.png");
    assert!(Path::new(&extraite).is_file());
    assert_eq!(b.statut(&lea, "ouvrir_fichier", json!({ "chemin": extraite })), 200);
    assert_eq!(b.statut(&tom, "ouvrir_fichier", json!({ "chemin": extraite })), 403);
    assert_eq!(b.statut(&admin, "ouvrir_fichier", json!({ "chemin": extraite })), 200, "un administrateur voit tout");

    // Compte supprimé, même dossier effacé : un homonyme n'hérite de rien.
    b.ok(&admin, "compte_supprimer", json!({ "identifiant": "lea" }));
    let lea = b.compte_partage(&admin, "lea", &["bd/A"]);
    assert_eq!(racine(&lea), b.chemin("extraction/lea-3"));
    assert_eq!(b.statut(&lea, "ouvrir_fichier", json!({ "chemin": extraite })), 403);
    b.ok(&admin, "compte_supprimer", json!({ "identifiant": "tom" }));
    std::fs::remove_dir(b.chemin("extraction/tom")).unwrap();
    let tom = b.compte_partage(&admin, "tom", &["bd/A"]);
    assert_eq!(racine(&tom), b.chemin("extraction/tom-2"));

    // Le nom attribué ne change plus ; remplacé par un lien, il n'ouvre rien ; effacé, il est recréé.
    std::fs::remove_dir(b.chemin("extraction/tom-2")).unwrap();
    symlink(b.chemin("dehors"), b.chemin("extraction/tom-2")).unwrap();
    assert_eq!(extraire(&tom, &b.chemin("extraction/tom-2")), 403);
    std::fs::remove_file(b.chemin("extraction/tom-2")).unwrap();
    let b = b.relancer();
    let tom = Banc::cookie(&b.connexion("tom", MDP));
    b.ok(&tom, "capacites", json!({}));
    assert!(Path::new(&b.chemin("extraction/tom-2")).is_dir());
    assert_eq!(std::fs::read_dir(b.chemin("dehors")).unwrap().count(), 1, "rien d'écrit à l'extérieur");
}

#[test]
fn livre_deplace_hors_des_dossiers_par_une_autre_ecriture() {
    use comicrust_core::store::{Store, StoreConfig};
    let (b, admin) = banc();
    let lea = b.compte_partage(&admin, "lea", &["bd/A"]);
    analyser(&b, &lea);
    let alpha = id(&b, &lea, "Alpha 01");
    let mut flux = b.flux(&lea);
    // Base modifiée de l'extérieur : la surveillance ne doit pas faire entrer de livre interdit.
    let mut st = Store::open_existing(&StoreConfig::Sqlite(b.profil("lea").join("comicrust.db"))).unwrap();
    let mut fiche = st.get(std::slice::from_ref(&alpha)).unwrap().remove(0);
    fiche.file = Some(b.chemin("bd/Interdit/Secretissime 01.cbz"));
    let mut autre = fiche.clone();
    autre.id = comicrust_core::store::new_book_id();
    st.upsert(&[fiche, autre.clone()]).unwrap();
    attendre(&mut flux, "event: bibliotheque-modifiee");
    let mut ligne = String::new();
    std::io::BufRead::read_line(&mut flux, &mut ligne).unwrap();
    sans_fuite("surveillance", &ligne, &[alpha.clone(), autre.id.clone()]);
    let debut = Instant::now();
    while noms(&b, &lea, None).len() != 3 {
        assert!(debut.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(100));
    }
    for x in [&alpha, &autre.id] {
        assert_eq!(b.couverture(&lea, x).statut, 403);
        assert_eq!(b.statut(&lea, "detail_livre", json!({ "id": x })), 403);
    }
}

// ───────────── Défauts trouvés par la revue de sécurité ─────────────

#[test]
fn un_compte_ne_prend_pas_la_place_des_autres() {
    let (b, admin) = banc();
    let lea = b.compte(&admin, "lea");
    analyser(&b, &lea);
    let jeton = b.ok(&lea, "jeton_creer", json!({ "libelle": "ia" }))["jeton"].as_str().unwrap().to_string();
    b.ok(&admin, "configurer_premier_demarrage", json!({ "choix": { "mode": "autonome" } }));
    // Chaque demande de Léa reste bloquée : une réservation empêche l'extraction de lire le livre.
    let alpha = b.chemin("bd/A/Alpha 01.cbz");
    let reservation = comicrust_tauri::liberation::reserver([Path::new(&alpha)]);
    let args = json!({ "fichier": alpha, "images": [0], "dossier": b.chemin("extraction/lea") });
    let porteur = format!("Bearer {jeton}");
    std::thread::scope(|s| {
        let mut envois = Vec::new();
        for i in 0..80 {
            let (b, lea, args, porteur) = (&b, &lea, &args, &porteur);
            envois.push(s.spawn(move || {
                if i % 2 == 0 {
                    return b.statut(lea, "extraire_pages", args.clone());
                }
                let params = json!({ "name": "executer_commande",
                                     "arguments": { "nom": "extraire_pages", "arguments": args } });
                let corps = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params }).to_string();
                let entetes = [("Content-Type", "application/json"), ("Authorization", porteur.as_str())];
                b.requete("POST", "/mcp", &entetes, corps.as_bytes()).statut
            }));
        }
        std::thread::sleep(Duration::from_millis(1500));
        let debut = Instant::now();
        b.ok(&admin, "lister_livres", json!({ "requete": requete(None) }));
        b.ok(&admin, "comptes_lister", json!({}));
        assert!(debut.elapsed() < Duration::from_secs(2), "administrateur ralenti : {:?}", debut.elapsed());
        // Au plus quatre à la fois, session et MCP confondus : les autres attendent leur tour.
        assert!(envois.iter().all(|e| !e.is_finished()));
        drop(reservation);
        let debut = Instant::now();
        partager(&b, &admin, "lea", &["bd/A"]);
        assert!(debut.elapsed() < Duration::from_secs(5), "retrait retardé : {:?}", debut.elapsed());
        for e in envois {
            assert!([200, 409, 429].contains(&e.join().unwrap()));
        }
    });
}

#[test]
fn bilan_d_analyse_sans_nom_de_lien_sortant() {
    let (b, admin) = banc();
    symlink(b.chemin("bd/Interdit/Secretissime 01.cbz"), b.chemin("bd/A/Renvoi 01.cbz")).unwrap();
    symlink(b.chemin("bd/absent.cbz"), b.chemin("bd/A/Renvoi 02.cbz")).unwrap();
    let lea = b.compte_partage(&admin, "lea", &["bd/A"]);
    b.ok(&lea, "configurer_premier_demarrage", json!({ "choix": { "mode": "autonome" } }));
    let mut flux = b.flux(&lea);
    b.ok(&lea, "lancer_scan", json!({}));
    attendre(&mut flux, "event: scan-bilan");
    let mut bilan = String::new();
    std::io::BufRead::read_line(&mut flux, &mut bilan).unwrap();
    assert!(bilan.contains("0 erreurs") && !bilan.contains("Renvoi"), "{bilan}");
}

#[test]
fn livre_masque_deplace_vers_un_dossier_partage_garde_sa_fiche() {
    let d = decor();
    let (b, lea) = (&d.b, d.lea.as_str());
    std::fs::rename(b.chemin("bd/Interdit/Secretissime 01.cbz"), b.chemin("bd/A/Secretissime 01.cbz")).unwrap();
    // Copié, l'original toujours là : c'est un autre livre.
    std::fs::copy(b.chemin("bd/Interdit/Secretissime 02.cbz"), b.chemin("bd/A/Secretissime 02.cbz")).unwrap();
    // Deux candidats du même nom : rien n'est conclu.
    std::fs::rename(b.chemin("bd/AB/Abusif 01.cbz"), b.chemin("bd/A/Abusif 01.cbz")).unwrap();
    std::fs::copy(b.chemin("bd/A/Abusif 01.cbz"), b.chemin("bd/A/sous/Abusif 01.cbz")).unwrap();
    analyser(b, lea);
    assert_eq!(id(b, lea, "Secretissime 01"), d.masques[0], "même fiche, déplacée");
    assert_eq!(b.ok(lea, "detail_livre", json!({ "id": d.masques[0] }))["pageCourante"], json!(1));
    assert_eq!(noms(b, lea, Some(&d.liste)), ["Secretissime 01", "Alpha 01", "Alpha 02", "Alpha 03"]);
    assert_ne!(id(b, lea, "Secretissime 02"), d.masques[1]);
    assert!(livres(b, lea, None).iter().all(|l| l.1 != d.masques[2]));

    // Dossier partagé de nouveau : une seule fiche pour le livre déplacé.
    partager(b, &d.admin, "lea", &["bd"]);
    analyser(b, lea);
    assert_eq!(noms(b, lea, None).iter().filter(|n| *n == "Secretissime 01").count(), 1);
}

#[test]
fn disque_debranche_n_est_pas_un_deplacement() {
    let d = decor();
    let (b, lea) = (&d.b, d.lea.as_str());
    // Point de montage vide, et une copie du livre dans le dossier partagé.
    std::fs::copy(b.chemin("bd/Interdit/Secretissime 01.cbz"), b.chemin("bd/A/Secretissime 01.cbz")).unwrap();
    for f in ["Secretissime 01.cbz", "Secretissime 02.cbz"] {
        std::fs::remove_file(b.chemin(&format!("bd/Interdit/{f}"))).unwrap();
    }
    analyser(b, lea);
    assert_ne!(id(b, lea, "Secretissime 01"), d.masques[0]);
}

#[test]
fn suppression_et_conversion_avertissent_des_livres_non_partages() {
    let d = decor();
    let (b, lea) = (&d.b, d.lea.as_str());
    let suppression = |id: &str| b.ok(lea, "infos_suppression", json!({ "id": id }));
    assert_eq!(suppression(&d.liste)["livresNonPartages"], json!(true));
    let nette = creer_liste(b, lea, "Nette", &[&id(b, lea, "Alpha 01")]);
    assert_eq!(suppression(&nette)["livresNonPartages"], json!(null), "champ absent");
    // Dossier de listes : la sous-liste compte.
    let r = b.ok(lea, "creer_liste", json!({ "demande": { "type": "dossier", "nom": "Rangement" } }));
    let dossier = r["creee"].as_str().unwrap().to_string();
    b.ok(lea, "deplacer_liste", json!({ "id": d.liste, "parent": dossier }));
    let infos = suppression(&dossier);
    assert_eq!(infos["livresNonPartages"], json!(true));
    sans_fuite("infos_suppression", &infos.to_string(), &d.masques);

    // Liste intelligente dont les critères retiennent aussi des livres masqués.
    let intelligente = |valeur: &str| {
        let mut critere =
            b.ok(lea, "nouveau_critere", json!({ "typeCritere": "ComicBookWriterMatcher", "ancien": null }));
        critere["valeur"] = json!(valeur);
        let mut criteres = b.ok(lea, "lire_criteres", json!({ "id": null }))["criteres"].clone();
        criteres["nom"] = json!("Auteur");
        criteres["noeuds"] = json!([critere]);
        let r = b.ok(lea, "enregistrer_criteres", json!({ "id": null, "criteres": criteres }));
        r["creee"].as_str().unwrap().to_string()
    };
    let conversion = |id: &str| b.ok(lea, "infos_conversion", json!({ "id": id }));
    let masquee = conversion(&intelligente("Auteur Secretissime"));
    assert_eq!((&masquee["nbLivres"], &masquee["livresNonPartages"]), (&json!(0), &json!(true)));
    assert_eq!(conversion(&intelligente("Personne"))["livresNonPartages"], json!(null));
}

#[test]
fn casse_des_chemins_unix() {
    let (b, admin) = banc();
    for (d, n) in [("Casse", 1), ("casse", 2)] {
        std::fs::create_dir(b.chemin(&format!("bd/{d}"))).unwrap();
        cbz(Path::new(&b.chemin(&format!("bd/{d}/Titre {n}.cbz"))));
        cbz(Path::new(&b.chemin(&format!("bd/{d}/meme.cbz"))));
    }
    let lea = b.compte(&admin, "lea");
    b.ok(&lea, "configurer_premier_demarrage", json!({ "choix": { "mode": "autonome" } }));
    let mut flux = b.flux(&lea);
    b.ok(&lea, "lancer_scan", json!({}));
    attendre(&mut flux, "event: scan-bilan");
    let mut bilan = String::new();
    std::io::BufRead::read_line(&mut flux, &mut bilan).unwrap();
    assert!(bilan.contains("12 fichiers : 12 ajoutés"), "{bilan}");
    let memes: Vec<_> = livres(&b, &lea, None).into_iter().filter(|l| l.0 == "meme").collect();
    assert_eq!(memes.len(), 2, "deux fichiers, deux fiches");
    // Chacun s'ouvre avec sa propre fiche.
    for d in ["Casse", "casse"] {
        let f = b.chemin(&format!("bd/{d}/meme.cbz"));
        let r = b.ok(&lea, "ouvrir_fichier", json!({ "chemin": f }));
        assert_eq!(b.ok(&lea, "detail_livre", json!({ "id": r["id"] }))["fichier"], json!(f));
    }

    // L'un est partagé, l'autre non.
    partager(&b, &admin, "lea", &["bd/casse"]);
    analyser(&b, &lea);
    let mut vus = noms(&b, &lea, None);
    vus.sort();
    assert_eq!(vus, ["Titre 2", "meme"]);
    assert_eq!(b.statut(&lea, "ouvrir_fichier", json!({ "chemin": b.chemin("bd/Casse/meme.cbz") })), 403);
}

#[test]
fn livre_deja_connu_non_compte_comme_ajoute() {
    let d = decor();
    let (b, lea) = (&d.b, d.lea.as_str());
    // Livre masqué parce qu'il était un lien vers l'extérieur ; remplacé par un vrai fichier, l'analyse le
    // trouve, mais il est déjà dans la base.
    let f = b.chemin("bd/A/Alpha 01.cbz");
    std::fs::rename(&f, b.chemin("bd/Interdit/garde.cbz")).unwrap();
    symlink(b.chemin("bd/Interdit/garde.cbz"), &f).unwrap();
    b.ok(lea, "relire_bibliotheque", json!({}));
    std::fs::remove_file(&f).unwrap();
    std::fs::rename(b.chemin("bd/Interdit/garde.cbz"), &f).unwrap();
    let mut flux = b.flux(lea);
    b.ok(lea, "lancer_scan", json!({}));
    attendre(&mut flux, "event: scan-termine");
    let mut ligne = String::new();
    std::io::BufRead::read_line(&mut flux, &mut ligne).unwrap();
    assert!(ligne.contains("\"ajoutes\":0"), "{ligne}");
    assert_eq!(noms(b, lea, None).len(), 4);
}

#[test]
fn images_d_un_compte_restreint_revalidees() {
    let (b, admin) = banc();
    let lea = b.compte_partage(&admin, "lea", &["bd/A"]);
    analyser(&b, &lea);
    let alpha = id(&b, &lea, "Alpha 01");
    let base = b.ok(&lea, "ouvrir_livre", json!({ "id": alpha }))["urlBase"].as_str().unwrap().to_string();
    let (couverture, page) = (format!("/api/couverture/{alpha}"), format!("{base}/0"));
    for adresse in [&couverture, &page] {
        let r = b.get(adresse, &lea);
        assert_eq!((r.statut, r.entete("cache-control")), (200, Some("private, no-cache")), "{adresse}");
        let etag = r.entete("etag").unwrap().to_string();
        let revoir = || b.requete("GET", adresse, &[("Cookie", &lea), ("If-None-Match", &etag)], b"");
        let r = revoir();
        assert_eq!((r.statut, r.corps.len(), r.entete("cache-control")), (304, 0, Some("private, no-cache")));
        let autre = b.requete("GET", adresse, &[("Cookie", &lea), ("If-None-Match", "\"autre\"")], b"");
        assert_eq!(autre.statut, 200);
    }
    let etag = b.get(&couverture, &lea).entete("etag").unwrap().to_string();
    partager(&b, &admin, "lea", &["bd/AB"]);
    for (adresse, statut) in [(&couverture, 403), (&page, 404)] {
        let r = b.requete("GET", adresse, &[("Cookie", &lea), ("If-None-Match", &etag)], b"");
        assert_eq!(r.statut, statut, "{adresse}");
    }
    // Administrateur : inchangé.
    let id_admin = b.bibliotheque(&admin);
    let r = b.couverture(&admin, &id_admin);
    assert!(r.entete("cache-control").unwrap().contains("max-age") && r.entete("etag").is_none());
}

#[test]
fn ni_taille_de_base_ni_verification_hors_perimetre() {
    let d = decor();
    let (b, lea) = (&d.b, d.lea.as_str());
    assert_eq!(b.ok(lea, "configuration_biblio", json!({}))["baseSqliteTaille"], json!(null));
    b.ok(&d.admin, "configurer_premier_demarrage", json!({ "choix": { "mode": "autonome" } }));
    assert!(b.ok(&d.admin, "configuration_biblio", json!({}))["baseSqliteTaille"].is_u64());
    // Livre devenu un lien vers un dossier interdit : la vérification ne dit pas si la cible existe.
    let (alpha, f) = (id(b, lea, "Alpha 01"), b.chemin("bd/A/Alpha 01.cbz"));
    for cible in ["bd/Interdit/Secretissime 01.cbz", "bd/Interdit/absent.cbz"] {
        std::fs::remove_file(&f).unwrap();
        symlink(b.chemin(cible), &f).unwrap();
        let r = b.ok(lea, "verifier_manquants", json!({}));
        assert_eq!((&r["presents"], &r["manquants"]), (&json!(3), &json!(0)), "{cible} : {r}");
        assert_eq!(b.statut(lea, "sonder_livre", json!({ "id": alpha })), 403);
        assert!(!b.ok(lea, "detail_livre", json!({ "id": alpha }))["fichierPresent"].as_bool().unwrap());
    }
}
