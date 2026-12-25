//! Analyse périodique des dossiers (`docs/docker/API.md`, section 13), bibliothèques personnelles. Bibliothèque
//! commune : `mysql/analyses.rs`. Le fil du serveur n'est pas lancé : chaque test avance l'horloge et appelle un tour.

#![cfg(unix)]

mod commun;
#[path = "commun/horloge.rs"]
mod horloge;

use comicrust_core::library::LibraryBook;
use comicrust_core::store::{Store, StoreConfig};
use comicrust_web::analyses::exclusions::Cle;
use commun::*;
use horloge::*;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::net::TcpStream;
use std::path::Path;
use std::time::{Duration, Instant};

const AUTONOME: &str = "configurer_premier_demarrage";

fn configurer(b: &Banc, c: &str) {
    b.ok(c, AUTONOME, json!({ "choix": { "mode": "autonome" } }));
}

/// Administrateur « alice », `bd` surveillé.
fn alice(b: &Banc) -> String {
    let c = b.admin();
    configurer(b, &c);
    b.ok(&c, "ajouter_dossier", json!({ "chemin": b.chemin("bd") }));
    c
}

fn tomes(b: &Banc, dossier: &str, n: usize) {
    std::fs::create_dir_all(b.chemin(dossier)).unwrap();
    for i in 0..n {
        cbz(Path::new(&b.chemin(&format!("{dossier}/T{i:02}.cbz"))));
    }
}

/// Fiches de la base du compte, sans passer par son profil.
fn fiches(b: &Banc, compte: &str) -> Vec<LibraryBook> {
    let base = StoreConfig::Sqlite(b.profil(compte).join("comicrust.db"));
    Store::open_existing(&base).unwrap().load(None).unwrap().books
}

fn manquants(b: &Banc, compte: &str) -> usize {
    fiches(b, compte).iter().filter(|l| l.missing == Some(true)).count()
}

fn cle(b: &Banc, compte: &str) -> Cle {
    Cle::Compte(b.serveur.magasin.utilisateur(compte).unwrap().profil)
}

fn attendre(flux: &mut BufReader<TcpStream>, texte: &str) -> String {
    let debut = Instant::now();
    loop {
        assert!(debut.elapsed() < Duration::from_secs(20), "jamais reçu : {texte}");
        let mut l = String::new();
        flux.read_line(&mut l).unwrap();
        if l.contains(texte) {
            let mut suite = String::new();
            flux.read_line(&mut suite).unwrap();
            return suite;
        }
    }
}

/// Réglage « toutes les heures », puis une heure passe.
fn chaque_heure(b: &Banc, c: &str) -> Horloge {
    let h = Horloge::poser(b, MIDI);
    definir(b, c, "personnelle", "1h");
    h.avancer(HEURE);
    h
}

#[test]
fn reglage_droits_et_erreurs() {
    let b = Banc::nouveau();
    let c = b.admin();
    let h = Horloge::poser(&b, MIDI);
    let v = b.ok(&c, "analyse_auto_lire", json!({}));
    assert_eq!(v["commune"], Value::Null, "{v}");
    assert_eq!(date(&v["fuseau"]["maintenant"]), MIDI);
    assert_eq!((&v["personnelle"]["disponible"], &v["personnelle"]["etat"]), (&json!(false), &json!("inactive")));
    let regler = |c: &str, quoi: &str, p: Value| {
        b.cmd(c, "analyse_auto_definir", json!({ "bibliotheque": quoi, "planification": p }))
    };
    let r = regler(&c, "personnelle", json!({ "frequence": "1h" }));
    assert_eq!(r.statut, 409, "bibliothèque pas configurée");
    assert!(r.texte().contains("pas encore configurée"), "{}", r.texte());

    configurer(&b, &c);
    let p = etat(&b, &c, "personnelle");
    let jamais = json!({ "frequence": "jamais", "heure": null });
    assert_eq!((&p["planification"], &p["etat"], &p["prochain"]), (&jamais, &json!("inactive"), &Value::Null));
    assert_eq!((&p["disponible"], &p["modifiable"], &p["detaillee"]), (&json!(true), &json!(true), &json!(true)));
    for (quoi, p) in [
        ("personnelle", json!({ "frequence": "2h" })),
        ("personnelle", json!({ "frequence": "quotidienne" })),
        ("personnelle", json!({ "frequence": "quotidienne", "heure": "24:00" })),
        ("personnelle", json!(null)),
        ("autre", json!({ "frequence": "1h" })),
    ] {
        assert_eq!(regler(&c, quoi, p.clone()).statut, 400, "{quoi} {p}");
    }
    assert_eq!(regler(&c, "commune", json!({ "frequence": "1h" })).statut, 409, "aucune base commune");
    let lea = b.compte(&c, "lea");
    assert_eq!(regler(&lea, "commune", json!({ "frequence": "1h" })).statut, 403);
    assert_eq!(b.statut("", "analyse_auto_lire", json!({})), 401);

    let r = regler(&c, "personnelle", json!({ "frequence": "6h", "heure": "01:00" }));
    let p = &r.json()["personnelle"];
    assert_eq!(p["planification"], json!({ "frequence": "6h", "heure": null }));
    assert_eq!((p["etat"].as_str(), date(&p["prochain"])), (Some("planifiee"), MIDI + 6 * HEURE));
    // Le même réglage ne décale rien.
    h.avancer(HEURE);
    assert_eq!(date(&definir(&b, &c, "personnelle", "6h")["prochain"]), MIDI + 6 * HEURE);
    let r = regler(&c, "personnelle", json!({ "frequence": "quotidienne", "heure": "03:30" }));
    assert!(r.json()["personnelle"]["prochain"].as_str().unwrap().contains("T03:30:00"), "{}", r.texte());

    // Enregistré, lisible du seul serveur.
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(b.chemin("data/serveur/analyses.json")).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let b = b.relancer();
    let c = Banc::cookie(&b.connexion("alice", MDP));
    assert_eq!(etat(&b, &c, "personnelle")["planification"]["heure"], "03:30");

    // MCP : ni lecture, ni réglage.
    let jeton = b.ok(&c, "jeton_creer", json!({ "libelle": "t" }))["jeton"].as_str().unwrap().to_string();
    for nom in ["analyse_auto_lire", "analyse_auto_definir"] {
        let outil = json!({ "name": "executer_commande", "arguments": { "nom": nom, "arguments": {} } });
        let corps = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": outil });
        let auth = format!("Bearer {jeton}");
        let entetes = [("Authorization", auth.as_str()), ("Content-Type", "application/json")];
        let r = b.requete("POST", "/mcp", &entetes, corps.to_string().as_bytes()).texte();
        assert!(r.contains("403 : l'analyse automatique ne se règle pas par MCP."), "{r}");
    }
}

/// Aucune session, aucun profil ouvert, serveur redémarré après plusieurs passages manqués : un seul rattrapage.
#[test]
fn sans_session_apres_un_redemarrage() {
    let b = Banc::nouveau();
    let c = alice(&b);
    Horloge::poser(&b, MIDI);
    definir(&b, &c, "personnelle", "1h");
    let livre = b.chemin("bd/Album 01.cbz");
    let avant = (std::fs::read(&livre).unwrap(), std::fs::metadata(&livre).unwrap().modified().unwrap());

    let b = b.relancer();
    let h = Horloge::poser(&b, MIDI + 30 * HEURE);
    assert_eq!(tour(&b), 0, "pas juste après le démarrage");
    h.avancer(179);
    assert_eq!(tour(&b), 0);
    h.avancer(1);
    assert_eq!(tour(&b), 1);
    assert_eq!(fiches(&b, "alice").len(), 1);
    assert!(matches!(cle(&b, "alice"), Cle::Compte(p) if b.serveur.profils.ouvert(&p).is_none()), "profil ouvert");
    assert_eq!(tour(&b), 0, "un seul rattrapage");
    h.avancer(HEURE - 1);
    assert_eq!(tour(&b), 0);
    h.avancer(1);
    assert_eq!(tour(&b), 1);
    let apres = (std::fs::read(&livre).unwrap(), std::fs::metadata(&livre).unwrap().modified().unwrap());
    assert!(avant == apres, "fichier du livre modifié");

    let c = Banc::cookie(&b.connexion("alice", MDP));
    let p = etat(&b, &c, "personnelle");
    let d = &p["dernier"];
    assert_eq!((&d["resultat"], &d["ajoutes"], &d["fichiers"]), (&json!("terminee"), &json!(0), &json!(1)), "{p}");
    assert_eq!((date(&d["fin"]), date(&p["prochain"])), (h.maintenant(), h.maintenant() + HEURE));
}

/// Le fil du serveur fait les passages dus, sans aucune requête, et finit avec lui.
#[test]
fn fil_du_serveur() {
    let b = Banc::nouveau();
    let c = alice(&b);
    let _h = chaque_heure(&b, &c);
    comicrust_web::analyses::demarrer(&b.serveur);
    let debut = Instant::now();
    while fiches(&b, "alice").is_empty() {
        assert!(debut.elapsed() < Duration::from_secs(20), "aucun passage");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn horloge_changee() {
    let b = Banc::nouveau();
    let c = alice(&b);
    let h = chaque_heure(&b, &c);
    assert_eq!(tour(&b), 1);
    // Avancée de deux jours : un passage, pas quarante-huit.
    h.regler(MIDI + 48 * HEURE);
    assert_eq!((tour(&b), tour(&b)), (1, 0));
    // Reculée d'un mois : le compte repart, sans attendre un mois.
    h.regler(MIDI - 30 * 24 * HEURE);
    assert_eq!(tour(&b), 0);
    let prochain = date(&etat(&b, &c, "personnelle")["prochain"]);
    assert_eq!(prochain, h.maintenant() + HEURE);
    h.avancer(HEURE);
    assert_eq!(tour(&b), 1);
}

/// Page ouverte : l'état et les livres arrivent d'eux-mêmes.
#[test]
fn page_ouverte_prevenue() {
    let b = Banc::nouveau();
    let c = alice(&b);
    let lea = b.compte(&c, "lea");
    let (mut flux, mut autre) = (b.flux(&c), b.flux(&lea));
    let _h = chaque_heure(&b, &c);
    attendre(&mut flux, "event: analyse-auto-etat");
    assert_eq!(tour(&b), 1);
    assert_eq!(attendre(&mut flux, "event: analyse-auto-etat").trim(), r#"data: {"bibliotheque":"personnelle"}"#);
    let recu = attendre(&mut flux, "event: bibliotheque-modifiee");
    assert!(recu.contains(r#""ajoutes":1"#) && recu.contains(r#""origine":"externe""#), "{recu}");
    attendre(&mut flux, "event: analyse-auto-etat");
    let requete = json!({ "requete": { "tri": "serie", "sensTri": "asc", "debut": 0, "nombre": 10 } });
    assert_eq!(b.ok(&c, "lister_livres", requete)["total"], 1);
    // L'autre compte n'a rien reçu avant un événement qui le concerne.
    b.serveur.profils.emettre(&b.serveur.magasin.utilisateur("lea").unwrap().profil, "repere", &json!({}));
    let mut l = String::new();
    while !l.contains("repere") {
        assert!(!l.contains("analyse-auto"), "{l}");
        l.clear();
        autre.read_line(&mut l).unwrap();
    }
}

/// Dossier surveillé absent, illisible, vide, ou qui perd trop de livres d'un coup : aucun livre marqué manquant.
#[test]
fn garde_fous() {
    let b = Banc::nouveau();
    tomes(&b, "bd/A", 6);
    tomes(&b, "bd/B", 60);
    std::fs::create_dir(b.chemin("reserve")).unwrap();
    let c = b.admin();
    configurer(&b, &c);
    for d in ["bd/A", "bd/B"] {
        b.ok(&c, "ajouter_dossier", json!({ "chemin": b.chemin(d) }));
    }
    let h = chaque_heure(&b, &c);
    assert_eq!(tour(&b), 1);
    assert_eq!(fiches(&b, "alice").len(), 66);
    let passage = |raison: &str, livres: usize| {
        h.avancer(HEURE);
        assert_eq!(tour(&b), 1, "{raison}");
        assert_eq!(manquants(&b, "alice"), 0, "{raison}");
        let p = etat(&b, &c, "personnelle");
        let d = &p["dernier"];
        assert_eq!((&d["resultat"], &d["manquants"]), (&json!("partielle"), &json!(0)), "{raison} : {p}");
        assert_eq!(d["dossiersSautes"].as_array().unwrap().len(), 1, "{raison} : {p}");
        let s = &d["dossiersSautes"][0];
        assert_eq!((&s["raison"], &s["livres"]), (&json!(raison), &json!(livres)), "{p}");
        assert_eq!(p["etat"], "planifiee", "le passage compte : pas d'essais en rafale");
    };
    let (a, cote) = (b.chemin("bd/A"), b.chemin("reserve/A"));
    std::fs::rename(&a, &cote).unwrap();
    passage("absent", 6);
    std::fs::write(&a, b"").unwrap();
    passage("illisible", 6);
    std::fs::remove_file(&a).unwrap();
    std::fs::create_dir(&a).unwrap();
    passage("vide", 6);
    // Branche de disque absente : il reste un tome.
    std::fs::copy(format!("{cote}/T00.cbz"), format!("{a}/T00.cbz")).unwrap();
    passage("disparition", 5);
    // Quelques livres d'un grand dossier : vraiment manquants.
    std::fs::remove_dir(&a).ok();
    std::fs::remove_dir_all(&a).unwrap();
    std::fs::rename(&cote, &a).unwrap();
    for i in 0..3 {
        std::fs::rename(b.chemin(&format!("bd/B/T{i:02}.cbz")), b.chemin(&format!("reserve/{i}"))).unwrap();
    }
    h.avancer(HEURE);
    assert_eq!((tour(&b), manquants(&b, "alice")), (1, 3));
    assert_eq!(etat(&b, &c, "personnelle")["dernier"]["resultat"], "terminee");
    // Ils reviennent.
    for i in 0..3 {
        std::fs::rename(b.chemin(&format!("reserve/{i}")), b.chemin(&format!("bd/B/T{i:02}.cbz"))).unwrap();
    }
    h.avancer(HEURE);
    assert_eq!((tour(&b), manquants(&b, "alice")), (1, 0));
    assert_eq!(etat(&b, &c, "personnelle")["dernier"]["retrouves"], 3);

    // L'analyse manuelle garde ses seuils : 5 livres sur 6 disparus sont marqués.
    for i in 1..6 {
        std::fs::remove_file(format!("{a}/T{i:02}.cbz")).unwrap();
    }
    h.avancer(HEURE);
    assert_eq!((tour(&b), manquants(&b, "alice")), (1, 0));
    let mut flux = b.flux(&c);
    b.ok(&c, "lancer_scan", json!({}));
    attendre(&mut flux, "event: scan-termine");
    assert_eq!(manquants(&b, "alice"), 5);
}

/// Compte limité : ses dossiers seulement, d'après ses droits du moment, même s'il n'est pas revenu depuis.
#[test]
fn perimetre_du_compte() {
    let b = Banc::nouveau();
    tomes(&b, "bd/A/sous", 2);
    tomes(&b, "bd/A/autre", 2);
    tomes(&b, "bd/B", 2);
    std::os::unix::fs::symlink(b.chemin("dehors/secret.cbz"), b.chemin("bd/A/lien.cbz")).unwrap();
    let c = b.admin();
    let lea = b.compte_partage(&c, "lea", &["bd/A"]);
    configurer(&b, &lea);
    let h = chaque_heure(&b, &lea);
    assert_eq!(tour(&b), 1);
    let noms = |b: &Banc| {
        let mut l: Vec<String> = fiches(b, "lea").into_iter().map(|l| l.file.unwrap()).collect();
        l.sort();
        l
    };
    assert_eq!(noms(&b).len(), 4, "{:?}", noms(&b));
    assert!(noms(&b).iter().all(|f| f.contains("/bd/A/")));

    // Un dossier sauté n'est plus nommé quand il n'est plus partagé.
    std::fs::rename(b.chemin("bd/A"), b.chemin("ailleurs")).unwrap();
    h.avancer(HEURE);
    tour(&b);
    assert!(etat(&b, &lea, "personnelle").to_string().contains("/bd/A"));
    std::fs::rename(b.chemin("ailleurs"), b.chemin("bd/A")).unwrap();

    // Droits réduits à un sous-dossier : le compte ne s'est pas reconnecté.
    let partager = |d: &[&str]| {
        let d: Vec<String> = d.iter().map(|d| b.chemin(d)).collect();
        b.ok(&c, "compte_definir_dossiers", json!({ "identifiant": "lea", "dossiers": d }));
    };
    partager(&["bd/A/sous"]);
    assert_eq!(etat(&b, &lea, "personnelle")["dernier"]["dossiersSautes"], json!([]));
    cbz(Path::new(&b.chemin("bd/A/sous/neuf.cbz")));
    cbz(Path::new(&b.chemin("bd/A/autre/neuf.cbz")));
    std::fs::remove_file(b.chemin("bd/A/autre/T00.cbz")).unwrap();
    h.avancer(HEURE);
    assert_eq!(tour(&b), 1);
    let l = noms(&b);
    assert!(l.len() == 5 && l.contains(&b.chemin("bd/A/sous/neuf.cbz")), "{l:?}");
    assert_eq!(manquants(&b, "lea"), 0, "hors de ses dossiers : rien n'est conclu");

    // Plus aucun dossier : rien à analyser, sans essais en rafale.
    partager(&[]);
    h.avancer(HEURE);
    assert_eq!((tour(&b), tour(&b)), (1, 0));
    let p = etat(&b, &lea, "personnelle");
    assert_eq!((&p["dernier"]["resultat"], &p["etat"]), (&json!("echec"), &json!("planifiee")), "{p}");

    // Compte supprimé : oublié.
    let profil = b.serveur.magasin.utilisateur("lea").unwrap().profil;
    b.ok(&c, "compte_supprimer", json!({ "identifiant": "lea" }));
    h.avancer(HEURE);
    assert_eq!(tour(&b), 0);
    assert!(!std::fs::read_to_string(b.chemin("data/serveur/analyses.json")).unwrap().contains(&profil));
    assert!(!Path::new(&b.chemin(&format!("data/profils/{profil}"))).exists(), "profil recréé");
}

/// Bibliothèque occupée : remis de 10 minutes, une seule fois en attente. Demande pendant l'analyse : elle cède.
#[test]
fn cede_la_place() {
    let b = Banc::nouveau();
    let c = alice(&b);
    let h = chaque_heure(&b, &c);
    let profil = b.serveur.profil(&b.serveur.magasin.utilisateur("alice").unwrap()).unwrap();
    let garde = profil.services.biblio.prendre_edition().unwrap();
    assert_eq!((tour(&b), tour(&b)), (1, 0));
    let p = etat(&b, &c, "personnelle");
    assert_eq!((&p["etat"], date(&p["prochain"])), (&json!("attente"), h.maintenant() + 600), "{p}");
    assert!(p["attente"].is_string() && p["dernier"].is_null(), "{p}");
    drop(garde);
    assert_eq!(fiches(&b, "alice").len(), 0);
    h.avancer(599);
    assert_eq!(tour(&b), 0);
    h.avancer(1);
    assert_eq!(tour(&b), 1);
    assert_eq!(fiches(&b, "alice").len(), 1);

    // Analyse en cours, simulée : lecture et fiches permises, ouverture de page sans seconde analyse.
    let exclusions = b.serveur.profils.exclusions();
    let travail = exclusions.commencer(&cle(&b, "alice")).unwrap();
    assert_eq!(etat(&b, &c, "personnelle")["etat"], "enCours");
    assert_eq!(b.ok(&c, "lancer_scan_auto", json!({})), json!(false));
    b.ok(&c, "relire_bibliotheque", json!({}));
    let id = fiches(&b, "alice")[0].id.clone();
    let demande = json!({ "ids": [id], "champs": [{ "nom": "Series", "valeur": "Corrigée" }] });
    b.ok(&c, "appliquer_modifications", json!({ "demande": demande }));
    let u = b.ok(&c, "ouvrir_livre", json!({ "id": id }));
    assert_eq!(b.get(&format!("{}/0", u["urlBase"].as_str().unwrap()), &c).statut, 200);
    assert!(!travail.annule.load(std::sync::atomic::Ordering::Relaxed), "rien n'a interrompu l'analyse");
    std::thread::scope(|s| {
        let scan = s.spawn(|| b.statut(&c, "lancer_scan", json!({})));
        let debut = Instant::now();
        while !travail.annule.load(std::sync::atomic::Ordering::Relaxed) {
            assert!(debut.elapsed() < Duration::from_secs(10), "jamais interrompue");
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(100));
        assert!(!scan.is_finished(), "l'analyse manuelle attend la fin de l'autre");
        drop(travail);
        assert_eq!(scan.join().unwrap(), 200);
    });
    // « jamais » arrête l'analyse en cours sans l'attendre.
    let travail = exclusions.commencer(&cle(&b, "alice")).unwrap();
    definir(&b, &c, "personnelle", "jamais");
    assert!(travail.annule.load(std::sync::atomic::Ordering::Relaxed));
    drop(travail);
    h.avancer(100 * HEURE);
    assert_eq!(tour(&b), 0);
}

/// Vraie analyse interrompue par le bouton : ce qui est lu est gardé, elle reprend dix minutes plus tard.
#[test]
fn interrompue_puis_reprise() {
    let b = Banc::nouveau();
    let n = 1500;
    std::fs::create_dir(b.chemin("bd/S")).unwrap();
    let modele = std::fs::read(b.chemin("bd/Album 01.cbz")).unwrap();
    for i in 0..n {
        std::fs::write(b.chemin(&format!("bd/S/{i:04}.cbz")), &modele).unwrap();
    }
    let c = alice(&b);
    let h = chaque_heure(&b, &c);
    std::thread::scope(|s| {
        let t = s.spawn(|| tour(&b));
        // Interrompue par un changement de dossiers surveillés, une fois les premiers livres enregistrés.
        let debut = Instant::now();
        while fiches(&b, "alice").is_empty() {
            assert!(debut.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(20));
        }
        b.ok(&c, "ajouter_dossier", json!({ "chemin": b.chemin("bd/S") }));
        assert_eq!(t.join().unwrap(), 1);
    });
    let p = etat(&b, &c, "personnelle");
    let lus = fiches(&b, "alice").len();
    assert_eq!((&p["dernier"]["resultat"], &p["etat"]), (&json!("interrompue"), &json!("attente")), "{p}");
    assert!((200..n).contains(&lus), "{lus}");
    assert_eq!(manquants(&b, "alice"), 0);
    h.avancer(600);
    assert_eq!(tour(&b), 1);
    assert_eq!(fiches(&b, "alice").len(), n + 1);
    assert_eq!(etat(&b, &c, "personnelle")["dernier"]["resultat"], "terminee");
}

/// Un livre retiré, fichier laissé sur le disque, ne revient que sur demande.
#[test]
fn livre_retire_de_la_bibliotheque() {
    let b = Banc::nouveau();
    tomes(&b, "bd/S", 3);
    let c = alice(&b);
    let h = chaque_heure(&b, &c);
    tour(&b);
    assert_eq!(fiches(&b, "alice").len(), 4);
    b.ok(&c, "ouvrir_bibliotheque", json!({}));
    let id = |fin: &str| {
        let l = fiches(&b, "alice");
        l.into_iter().find(|l| l.file.as_deref().unwrap().ends_with(fin)).unwrap_or_else(|| panic!("{fin}")).id
    };
    let retirer = |id: &str| {
        let r = b.ok(&c, "retirer_livres", json!({ "ids": [id], "confirme": true }));
        assert_eq!((&r["nb"], &r["erreur"]), (&json!(1), &Value::Null), "{r}");
    };
    let passage = |livres: usize, ignores: usize| {
        h.avancer(HEURE);
        assert_eq!(tour(&b), 1);
        let p = etat(&b, &c, "personnelle");
        assert_eq!((fiches(&b, "alice").len(), &p["dernier"]["ignores"]), (livres, &json!(ignores)), "{p}");
    };
    let base = StoreConfig::Sqlite(b.profil("alice").join("comicrust.db"));
    let liste = || Store::open_existing(&base).unwrap().retraits().unwrap();
    let un = id("T00.cbz");
    b.ok(&c, "marquer_lecture", json!({ "ids": [un], "lu": true }));
    retirer(&un);
    passage(3, 1);
    // Ouverture d'une page : personne n'a demandé d'analyse non plus.
    let mut flux = b.flux(&c);
    assert_eq!(b.ok(&c, "lancer_scan_auto", json!({})), json!(true));
    attendre(&mut flux, "event: scan-termine");
    assert_eq!(fiches(&b, "alice").len(), 3);

    // « Annuler » rend le même livre, avec son avancement.
    let r = b.ok(&c, "annuler_derniere_action", json!({}));
    assert_eq!(r["ok"], json!(true), "{r}");
    assert_eq!(liste(), [], "effacé aussitôt");
    assert_eq!(id("T00.cbz"), un);
    assert!(b.ok(&c, "detail_livre", json!({ "id": un }))["lu"].as_bool().unwrap());
    passage(4, 0);

    // L'analyse demandée le reprend ; il n'est plus dans la liste.
    retirer(&un);
    passage(3, 1);
    b.ok(&c, "lancer_scan", json!({}));
    attendre(&mut flux, "event: scan-termine");
    assert_eq!(fiches(&b, "alice").len(), 4);
    assert_eq!(liste(), []);

    // Fichier déjà absent au moment du retrait : s'il revient un jour, il est ajouté.
    let deux = id("T01.cbz");
    std::fs::rename(b.chemin("bd/S/T01.cbz"), b.chemin("ailleurs")).unwrap();
    retirer(&deux);
    std::fs::rename(b.chemin("ailleurs"), b.chemin("bd/S/T01.cbz")).unwrap();
    passage(4, 0);
}

/// Disque absent, passage automatique, page ouverte pour voir ce qui se passe, retour du disque : rien n'a changé.
#[test]
fn page_ouverte_pendant_l_absence_d_un_disque() {
    let b = Banc::nouveau();
    // 15 livres : sous les seuils de l'analyse manuelle, qui les marquerait manquants.
    tomes(&b, "bd/A", 15);
    tomes(&b, "bd/B", 30);
    for i in 0..30 {
        std::fs::rename(b.chemin(&format!("bd/B/T{i:02}.cbz")), b.chemin(&format!("bd/B/U{i:02}.cbz"))).unwrap();
    }
    let c = alice(&b);
    let h = chaque_heure(&b, &c);
    tour(&b);
    b.ok(&c, "ouvrir_bibliotheque", json!({}));
    let depart = || {
        let mut l: Vec<String> = fiches(&b, "alice")
            .iter()
            .filter(|l| !l.file.as_deref().unwrap().contains("/C/"))
            .map(|l| format!("{l:?}"))
            .collect();
        l.sort();
        l
    };
    let avant = depart();
    assert_eq!(avant.len(), 46);
    let mut flux = b.flux(&c);
    let mut ouvrir_la_page = || {
        assert_eq!(b.ok(&c, "lancer_scan_auto", json!({})), json!(true));
        let recu = attendre(&mut flux, "event: scan-bilan");
        attendre(&mut flux, "event: scan-termine");
        serde_json::from_str::<Value>(recu.trim().strip_prefix("data: ").unwrap()).unwrap()
    };
    // Une copie d'un tome arrive au même moment.
    std::fs::create_dir(b.chemin("bd/C")).unwrap();
    std::fs::copy(b.chemin("bd/A/T03.cbz"), b.chemin("bd/C/T03.cbz")).unwrap();
    std::fs::rename(b.chemin("bd/A"), b.chemin("ailleurs")).unwrap();
    for vide in [false, true] {
        if vide {
            std::fs::create_dir(b.chemin("bd/A")).unwrap();
        }
        h.avancer(HEURE);
        assert_eq!(tour(&b), 1);
        let bilan = ouvrir_la_page();
        assert_eq!(depart(), avant, "{bilan}");
        assert_eq!((&bilan["erreursTotal"], &bilan["erreurs"]), (&json!(0), &json!([])), "{bilan}");
        assert_eq!(bilan["dossiersSautes"][0]["raison"], "disparition", "{bilan}");
        for t in ["resume", "texte"] {
            let t = bilan[t].as_str().unwrap();
            assert!(t.contains("1 dossier sauté") && t.contains("0 erreurs"), "{t}");
        }
        assert_eq!(fiches(&b, "alice").len(), 46, "copie laissée de côté");
    }
    std::fs::remove_dir(b.chemin("bd/A")).unwrap();
    std::fs::rename(b.chemin("ailleurs"), b.chemin("bd/A")).unwrap();
    let bilan = ouvrir_la_page();
    assert!(bilan.get("dossiersSautes").is_none(), "{bilan}");
    h.avancer(HEURE);
    assert_eq!(tour(&b), 1);
    assert_eq!(depart(), avant);
    assert_eq!(fiches(&b, "alice").len(), 47, "la copie est un livre de plus");

    // Le bouton garde ses seuils et son bilan.
    std::fs::rename(b.chemin("bd/A"), b.chemin("ailleurs")).unwrap();
    b.ok(&c, "lancer_scan", json!({}));
    assert!(!attendre(&mut flux, "event: scan-bilan").contains("dossiersSautes"));
    attendre(&mut flux, "event: scan-termine");
    assert_eq!(manquants(&b, "alice"), 15);
}

/// Une fiche corrigée à la main garde sa correction, même si le fichier change ensuite.
#[test]
fn fiche_corrigee_gardee() {
    let b = Banc::nouveau();
    let c = alice(&b);
    let h = chaque_heure(&b, &c);
    tour(&b);
    b.ok(&c, "relire_bibliotheque", json!({}));
    let id = fiches(&b, "alice")[0].id.clone();
    let demande = json!({ "ids": [id], "champs": [{ "nom": "Series", "valeur": "Corrigée" }] });
    b.ok(&c, "appliquer_modifications", json!({ "demande": demande }));
    let mut z = zip::ZipWriter::new(std::fs::File::create(b.chemin("bd/Album 01.cbz")).unwrap());
    use std::io::Write;
    for (nom, contenu) in
        [("ComicInfo.xml", b"<ComicInfo><Series>Du fichier</Series></ComicInfo>".to_vec()), ("1.png", png(9))]
    {
        z.start_file(nom, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(&contenu).unwrap();
    }
    z.finish().unwrap();
    h.avancer(HEURE);
    assert_eq!(tour(&b), 1);
    assert_eq!(etat(&b, &c, "personnelle")["dernier"]["misAJour"], 1);
    let f = &fiches(&b, "alice")[0];
    assert_eq!((f.series.as_deref(), f.page_count), (Some("Corrigée"), Some(1)));
}

/// Base illisible : échec annoncé, essais de plus en plus espacés, détail réservé à un administrateur.
#[test]
fn echec_et_nouveaux_essais() {
    let b = Banc::nouveau();
    let c = b.admin();
    let lea = b.compte(&c, "lea");
    configurer(&b, &lea);
    let h = Horloge::poser(&b, MIDI);
    definir(&b, &lea, "personnelle", "12h");
    b.serveur.profils.remplacer(&b.serveur.magasin.utilisateur("lea").unwrap().profil, || Ok(())).unwrap();
    let base = b.profil("lea").join("comicrust.db");
    let bonne = std::fs::read(&base).unwrap();
    std::fs::write(&base, b"ceci n'est pas une base").unwrap();
    h.avancer(12 * HEURE);
    for minutes in [10, 20, 40, 60, 60] {
        assert_eq!((tour(&b), tour(&b)), (1, 0));
        let p = etat(&b, &lea, "personnelle");
        assert_eq!((&p["etat"], &p["dernier"]["resultat"]), (&json!("attente"), &json!("echec")), "{p}");
        assert_eq!(date(&p["prochain"]) - h.maintenant(), minutes * 60);
        assert!(p["dernier"]["message"].as_str().unwrap().contains("le serveur réessaiera"), "détail montré : {p}");
        h.avancer(minutes * 60);
    }
    std::fs::write(&base, bonne).unwrap();
    assert_eq!(tour(&b), 1);
    let p = etat(&b, &lea, "personnelle");
    assert_eq!((&p["etat"], &p["dernier"]["resultat"]), (&json!("planifiee"), &json!("terminee")), "{p}");
    assert_eq!(date(&p["prochain"]), h.maintenant() + 12 * HEURE);
}
