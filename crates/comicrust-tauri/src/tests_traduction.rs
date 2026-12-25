//! Tests de la traduction automatique (`traduction.rs`, `reglages.rs`) : clients DeepL et Google
//! contre un faux serveur local (formats de requête et de réponse, en-têtes, erreurs), réglages
//! (défauts, fusion, clé jamais affichée ni écrite en clair).

use crate::reglages::{self, ReglagesTraduction};
use crate::traduction::{Client, DeepL, ErreurService, Google, GoogleGratuit, Service, Traduction};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

/// Requête reçue par le faux serveur.
#[derive(Debug, Clone, Default)]
struct Requete {
    chemin: String,
    entetes: String,
    corps: String,
}

/// Faux serveur HTTP (une connexion à la fois) : `reponse(requete)` = (statut, corps JSON).
fn serveur(reponse: impl Fn(&Requete) -> (u16, String) + Send + 'static) -> (String, Arc<Mutex<Vec<Requete>>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
    let vues: Arc<Mutex<Vec<Requete>>> = Arc::default();
    let v2 = vues.clone();
    std::thread::spawn(move || {
        for flux in l.incoming() {
            let Ok(mut flux) = flux else { continue };
            let mut req = Vec::new();
            let mut buf = [0u8; 4096];
            let (tete, corps_deja) = loop {
                let n = flux.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break (String::from_utf8_lossy(&req).to_string(), Vec::new());
                }
                req.extend_from_slice(&buf[..n]);
                if let Some(p) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                    break (String::from_utf8_lossy(&req[..p]).to_string(), req[p + 4..].to_vec());
                }
            };
            let longueur = tete
                .lines()
                .find_map(|l| {
                    l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0))
                })
                .unwrap_or(0);
            let mut corps = corps_deja;
            while corps.len() < longueur {
                let n = flux.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break;
                }
                corps.extend_from_slice(&buf[..n]);
            }
            let chemin = tete.split_whitespace().nth(1).unwrap_or("/").to_string();
            let r =
                Requete { chemin, entetes: tete.to_lowercase(), corps: String::from_utf8_lossy(&corps).to_string() };
            let (statut, texte) = reponse(&r);
            v2.lock().unwrap().push(r);
            let _ = write!(
                flux,
                "HTTP/1.1 {statut} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{texte}",
                texte.len()
            );
        }
    });
    (url, vues)
}

fn lignes() -> Vec<String> {
    vec!["Hello world and friends.".into(), "Second sentence here.".into()]
}

#[test]
fn deepl_format_de_la_requete_et_de_la_reponse() {
    let (url, vues) = serveur(|_| {
        (
            200,
            r#"{"translations":[{"detected_source_language":"EN","text":"Bonjour"},{"detected_source_language":"FR","text":"Deux"}]}"#
                .into(),
        )
    });
    let r = DeepL::avec_url("ma-cle-deepl", &url).traduire(&lignes()).unwrap();
    assert_eq!((r[0].texte.as_str(), r[0].langue.as_deref()), ("Bonjour", Some("EN")));
    assert_eq!(r[1].langue.as_deref(), Some("FR"));
    let q = vues.lock().unwrap()[0].clone();
    assert_eq!(q.chemin, "/v2/translate", "la clé ne figure jamais dans l'adresse");
    assert!(q.entetes.contains("authorization: deepl-auth-key ma-cle-deepl"), "{}", q.entetes);
    let corps: serde_json::Value = serde_json::from_str(&q.corps).unwrap();
    assert_eq!(corps["target_lang"], "FR");
    assert_eq!(corps["text"], serde_json::json!(lignes()));
}

#[test]
fn deepl_cle_gratuite_utilise_le_serveur_gratuit() {
    assert_eq!(DeepL::new("abc:fx").url_base(), "https://api-free.deepl.com");
    assert_eq!(DeepL::new("abc").url_base(), "https://api.deepl.com");
}

#[test]
fn google_format_de_la_requete_et_de_la_reponse() {
    let (url, vues) = serveur(|_| {
        (
            200,
            r#"{"data":{"translations":[{"translatedText":"Bonjour","detectedSourceLanguage":"en"},{"translatedText":"Deux","detectedSourceLanguage":"en"}]}}"#
                .into(),
        )
    });
    let r = Google::avec_url("ma-cle-google", &url).traduire(&lignes()).unwrap();
    assert_eq!((r[0].texte.as_str(), r[0].langue.as_deref()), ("Bonjour", Some("en")));
    let q = vues.lock().unwrap()[0].clone();
    assert_eq!(q.chemin, "/language/translate/v2", "la clé ne figure jamais dans l'adresse");
    assert!(q.entetes.contains("x-goog-api-key: ma-cle-google"), "{}", q.entetes);
    let corps: serde_json::Value = serde_json::from_str(&q.corps).unwrap();
    assert_eq!((corps["target"].as_str(), corps["format"].as_str()), (Some("fr"), Some("text")));
    assert_eq!(corps["q"], serde_json::json!(lignes()));
}

#[test]
fn codes_http_classes() {
    for (code, attendu) in [(403, "cle"), (456, "quota"), (429, "passagere"), (503, "passagere"), (400, "autre")] {
        let (url, _) = serveur(move |_| (code, "{}".into()));
        let e = DeepL::avec_url("k", &url).traduire(&lignes()).unwrap_err();
        let ok = match attendu {
            "cle" => e == ErreurService::Cle,
            "quota" => e == ErreurService::Quota,
            "passagere" => matches!(e, ErreurService::Passagere(_)),
            _ => matches!(e, ErreurService::Autre(_)),
        };
        assert!(ok, "HTTP {code} : {e:?}");
    }
}

/// Google répond 403 pour bien d'autres raisons qu'une clé refusée.
#[test]
fn refus_de_google_selon_la_raison() {
    for (code, corps, attendu) in [
        (403, r#"{"error":{"errors":[{"reason":"dailyLimitExceeded"}]}}"#, "quota"),
        (403, r#"{"error":{"errors":[{"reason":"userRateLimitExceeded"}]}}"#, "peu de temps"),
        (403, r#"{"error":{"status":"PERMISSION_DENIED","details":[{"reason":"SERVICE_DISABLED"}]}}"#, "pas activée"),
        (403, r#"{"error":{"errors":[{"reason":"accessNotConfigured"}]}}"#, "pas activée"),
        (403, r#"{"error":{"details":[{"reason":"BILLING_DISABLED"}]}}"#, "facturation"),
        (403, r#"{"error":{"details":[{"reason":"API_KEY_SERVICE_BLOCKED"}]}}"#, "restrictions"),
        (400, r#"{"error":{"status":"INVALID_ARGUMENT","details":[{"reason":"API_KEY_INVALID"}]}}"#, "refusée"),
        (403, r#"{"error":{"message":"texte CLE-SECRETE-TEST","errors":[{"reason":"forbidden"}]}}"#, "refusée"),
        (403, "<html>", "refusée"),
    ] {
        let (url, _) = serveur(move |_| (code, corps.into()));
        let e = Google::avec_url("CLE-SECRETE-TEST", &url).traduire(&lignes()).unwrap_err().to_string();
        assert!(e.contains(attendu), "{corps} : {e}");
        assert!(!e.contains("CLE-SECRETE"), "{e}");
        assert_eq!(e.contains("clé d'API refusée"), attendu == "refusée", "{corps} : {e}");
    }
}

#[test]
fn erreur_reseau_sans_la_cle() {
    // Port fermé : l'erreur de connexion ne doit jamais contenir la clé.
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
    drop(l);
    let e = Google::avec_url("CLE-SECRETE-TEST", &url).traduire(&lignes()).unwrap_err();
    assert!(matches!(e, ErreurService::Passagere(_)), "{e:?}");
    assert!(!e.to_string().contains("CLE-SECRETE-TEST"), "{e}");
}

#[test]
fn test_de_connexion_rend_la_phrase_traduite() {
    let (url, _) = serveur(|_| {
        (200, r#"{"translations":[{"detected_source_language":"EN","text":"Le héros rentre chez lui."}]}"#.into())
    });
    let t = crate::traduction::tester(Box::new(DeepL::avec_url("k", &url))).unwrap();
    assert_eq!(t, "Le héros rentre chez lui.");
}

#[test]
fn client_sans_cle_refuse() {
    let e = crate::traduction::client(Service::Google, "  ").err().unwrap();
    assert!(e.contains("aucune clé d'API Google"), "{e}");
}

#[test]
fn reglages_par_defaut_desactives_et_sans_cle() {
    let d = tempfile::tempdir().unwrap();
    let r = reglages::lire_reglages_traduction(d.path()).unwrap();
    assert!(!r.actif && !r.deepl_definie && !r.google_definie);
    assert_eq!(r.service, Service::DeepL);
}

#[test]
fn reglages_fusion_cles_et_json_sans_cle() {
    let d = tempfile::tempdir().unwrap();
    let r = reglages::enregistrer_reglages_traduction(
        d.path(),
        ReglagesTraduction {
            actif: Some(true),
            service: Some(Service::Google),
            cle_google: Some("  CLE-SECRETE-TEST ".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(r.actif && r.google_definie && !r.deepl_definie);
    assert_eq!(r.service, Service::Google);
    let json = serde_json::to_string(&r).unwrap();
    assert!(!json.contains("CLE-SECRETE-TEST") && json.contains("googleDefinie"), "{json}");
    // Jamais en clair dans le fichier.
    let texte = std::fs::read_to_string(reglages::chemin_reglages(d.path())).unwrap();
    assert!(!texte.contains("CLE-SECRETE-TEST"), "{texte}");
    // Clé absente d'une mise à jour : inchangée ; chaîne vide : effacée.
    let r = reglages::enregistrer_reglages_traduction(
        d.path(),
        ReglagesTraduction { actif: Some(false), ..Default::default() },
    )
    .unwrap();
    // Sans coffre (hors Windows), la clé n'est pas conservée entre deux écritures.
    assert!(!r.actif && r.google_definie == cfg!(windows), "clé non touchée");
    let r = reglages::enregistrer_reglages_traduction(
        d.path(),
        ReglagesTraduction { cle_google: Some(String::new()), ..Default::default() },
    )
    .unwrap();
    assert!(!r.google_definie);
}

#[test]
fn reglages_lecture_tolerante_et_debug_masque() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        reglages::chemin_reglages(d.path()),
        r#"{"traduction": {"actif": "oui", "service": "inconnu", "cleDeepl": 5}}"#,
    )
    .unwrap();
    let r = reglages::lire_reglages_traduction(d.path()).unwrap();
    assert!(!r.actif && !r.deepl_definie && r.service == Service::DeepL);
    let t = ReglagesTraduction { cle_deepl: Some("CLE-SECRETE-TEST".into()), ..Default::default() };
    assert!(!format!("{t:?}").contains("CLE-SECRETE-TEST"));
    // Texte non chiffré (ancienne forme ou saisie à la main) : relu tel quel.
    std::fs::write(reglages::chemin_reglages(d.path()), r#"{"traduction": {"cleDeepl": "abc"}}"#).unwrap();
    assert!(reglages::lire_reglages_traduction(d.path()).unwrap().deepl_definie);
}

// ───────────────────── Google Traduction gratuit, sans clé (v1.0.24) ─────────────────────

const REPONSE_GRATUITE: &str =
    r#"[[["Bonjour le monde. ","Hello world. ",null,null,10],["Au revoir.","Goodbye.",null,null,10]],null,"en"]"#;

#[test]
fn gratuit_format_de_la_requete_et_de_la_reponse() {
    let (url, vues) = serveur(|_| (200, REPONSE_GRATUITE.into()));
    let r = GoogleGratuit::avec_url(&url).traduire(&["Hello world. Goodbye.".to_string()]).unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].texte, "Bonjour le monde. Au revoir.", "segments recollés");
    assert_eq!(r[0].langue.as_deref(), Some("en"));
    let q = vues.lock().unwrap()[0].clone();
    assert!(q.chemin.starts_with("/translate_a/single?client=gtx&sl=auto&tl=fr"), "{}", q.chemin);
    assert!(!q.chemin.contains("Hello"), "le texte ne passe pas dans l'adresse : {}", q.chemin);
    assert_eq!(q.corps, "q=Hello%20world.%20Goodbye.");
    assert!(!q.entetes.contains("authorization") && !q.entetes.contains("x-goog-api-key"), "{}", q.entetes);
}

#[test]
fn gratuit_accents_et_retours_encodes() {
    let (url, vues) = serveur(|_| (200, REPONSE_GRATUITE.into()));
    GoogleGratuit::avec_url(&url).traduire(&["Café & thé".to_string()]).unwrap();
    assert_eq!(vues.lock().unwrap()[0].corps, "q=Caf%C3%A9%20%26%20th%C3%A9");
}

#[test]
fn gratuit_429_est_une_panne_passagere() {
    let (url, _) = serveur(|_| (429, "{}".into()));
    let e = GoogleGratuit::avec_url(&url).traduire(&["Hello there my friend.".to_string()]).unwrap_err();
    assert!(matches!(e, ErreurService::Passagere(_)), "{e:?}");
}

#[test]
fn gratuit_sans_cle_et_reglages() {
    assert!(crate::traduction::client(Service::GoogleGratuit, "").is_ok());
    assert!(!Service::GoogleGratuit.demande_une_cle());
    assert_eq!(serde_json::to_string(&Service::GoogleGratuit).unwrap(), "\"gratuit\"");
    let d = tempfile::tempdir().unwrap();
    let r = reglages::enregistrer_reglages_traduction(
        d.path(),
        ReglagesTraduction { actif: Some(true), service: Some(Service::GoogleGratuit), ..Default::default() },
    )
    .unwrap();
    assert!(r.actif && r.service == Service::GoogleGratuit);
    assert_eq!(reglages::lire(d.path()).unwrap().traduction.cle(), "");
}

#[test]
fn gratuit_une_ligne_par_requete_avec_pause_et_lignes_trop_longues_gardees() {
    let (url, vues) = serveur(|_| (200, REPONSE_GRATUITE.into()));
    let t = Traduction::new(Box::new(GoogleGratuit::avec_url(&url)), Arc::default());
    let longue = format!("{} end.", "word ".repeat(1_000));
    let texte = format!("The hero returns home after a long trip.\nA second line with enough words inside.\n{longue}");
    let debut = std::time::Instant::now();
    let r = t.traduire(&texte).unwrap().unwrap();
    assert!(debut.elapsed() >= std::time::Duration::from_millis(550), "pause de 600 ms entre deux requêtes");
    assert_eq!(
        vues.lock().unwrap().len(),
        2,
        "une requête par ligne ; la ligne de plus de 4 500 caractères n'est pas envoyée"
    );
    assert!(r.ends_with(&longue), "ligne trop longue gardée telle quelle");
}

#[test]
fn gratuit_plafond_de_caracteres_par_execution() {
    let (url, vues) = serveur(|_| (200, REPONSE_GRATUITE.into()));
    let t = Traduction::new(Box::new(GoogleGratuit::avec_url(&url)), Arc::default());
    // Dix lignes de 4 000 caractères dépassent le plafond de 30 000.
    let lignes: Vec<String> = (0..10).map(|_| format!("{} end.", "word ".repeat(800))).collect();
    let e = t.traduire(&lignes.join("\n")).unwrap_err();
    assert!(e.contains("limite de 30000"), "{e}");
    assert_eq!(vues.lock().unwrap().len(), 0);
}
