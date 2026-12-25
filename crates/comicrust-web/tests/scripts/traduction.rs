//! Traduction automatique des textes écrits par les scripts (`docs/docker/API.md`, section 12.10), contre de faux services
//! locaux. Aucune vraie clé.

use super::*;
use std::cell::RefCell;

const DEEPL: &str = "CleDeeplFictive-0001";
const GOOGLE: &str = "CleGoogleFictive-0002";
const ANGLAIS: &str = "The hero returns home after a long journey across the sea.";

thread_local! {
    static SERVICE: RefCell<String> = const { RefCell::new(String::new()) };
}

fn regler(r: &Path, c: &mut Config) {
    actifs(r, c);
    c.scripts.traduction = Some(SERVICE.with(|s| s.borrow().clone()));
}

fn atelier(adresse: &str) -> Atelier {
    SERVICE.with(|s| *s.borrow_mut() = adresse.to_string());
    Atelier::nouveau(regler)
}

/// Réponse des trois services : chaque texte devient « FR: … ».
fn traduire(q: &faux::Requete) -> faux::Page {
    let corps: Value = serde_json::from_str(&q.corps).unwrap_or_default();
    let fr = |cle: &str| -> Vec<String> {
        corps[cle].as_array().unwrap().iter().map(|t| format!("FR: {}", t.as_str().unwrap())).collect()
    };
    let r = if q.chemin.starts_with("/v2/translate") {
        let t: Vec<Value> = fr("text").iter().map(|t| json!({ "detected_source_language": "EN", "text": t })).collect();
        json!({ "translations": t })
    } else if q.chemin.starts_with("/language/") {
        let t: Vec<Value> =
            fr("q").iter().map(|t| json!({ "detectedSourceLanguage": "en", "translatedText": t })).collect();
        json!({ "data": { "translations": t } })
    } else {
        json!([[["FR: gratuit", "x"]], null, "en"])
    };
    (200, String::new(), r.to_string().into_bytes())
}

impl Atelier {
    fn regler_traduction(&self, args: Value) -> Value {
        self.b.ok(&self.admin, "enregistrer_reglages_traduction", args)
    }

    fn apercu(&self, run: &str) -> String {
        self.b.ok(&self.admin, "script_apercu", json!({ "runId": run })).to_string()
    }
}

/// `texte` n'est dans aucun fichier de `/data`.
fn absent_du_disque(d: &Path, texte: &str) {
    for e in std::fs::read_dir(d).unwrap().flatten() {
        if e.path().is_dir() {
            absent_du_disque(&e.path(), texte);
        } else {
            let o = std::fs::read(e.path()).unwrap_or_default();
            assert!(!o.windows(texte.len()).any(|w| w == texte.as_bytes()), "{}", e.path().display());
        }
    }
}

#[test]
fn apercu_traduit_et_cles_protegees() {
    let (adresse, recues) = faux::serveur(traduire);
    let mut a = atelier(&adresse);
    let corps = format!(
        "books[0].summary = {ANGLAIS:?}\nbooks[0].title = {ANGLAIS:?}\nassert books[0].summary == {ANGLAIS:?}\n\
         comicrust.log(str(dict(os.environ)))"
    );
    let defaut = json!({ "actif": false, "service": "deepl", "deeplDefinie": false, "googleDefinie": false });
    assert_eq!(a.b.ok(&a.admin, "lire_reglages_traduction", json!({})), defaut);
    // Désactivée : aucun appel, même avec une clé.
    let r = a.regler_traduction(json!({ "reglages": {}, "cleDeepl": DEEPL, "cleGoogle": format!(" {GOOGLE}\n") }));
    assert_eq!(r, json!({ "actif": false, "service": "deepl", "deeplDefinie": true, "googleDefinie": true }));
    let f = a.affirmer(&corps);
    assert!(!a.apercu(&f.run).contains("FR: "));
    assert!(recues.lock().unwrap().is_empty());

    a.regler_traduction(json!({ "reglages": { "actif": true } }));
    let f = a.affirmer(&corps);
    let apercu = a.apercu(&f.run);
    assert_eq!(apercu.matches("FR: ").count(), 1, "le titre n'est pas traduit : {apercu}");
    assert!(apercu.contains(&format!("FR: {ANGLAIS}")), "{apercu}");
    assert!(f.journal.contains("1 texte(s) traduit(s)"), "{}", f.journal);
    a.appliquer(&f.run);
    let livre = a.b.ok(&a.admin, "detail_livre", json!({ "id": a.livre })).to_string();
    assert!(livre.contains(&format!("FR: {ANGLAIS}")), "{livre}");
    // La clé ne part que chez son service, dans un en-tête.
    let q = recues.lock().unwrap().last().unwrap().clone();
    assert!(q.entetes.contains(DEEPL) && !q.entetes.contains(GOOGLE) && !q.chemin.contains(DEEPL), "{q:?}");
    a.regler_traduction(json!({ "reglages": { "service": "google" } }));
    a.affirmer(&corps);
    let q = recues.lock().unwrap().last().unwrap().clone();
    assert!(q.chemin.starts_with("/language/") && q.entetes.contains(GOOGLE) && !q.entetes.contains(DEEPL), "{q:?}");
    a.regler_traduction(json!({ "reglages": { "service": "gratuit" } }));
    let essai = a.b.ok(&a.admin, "tester_traduction", json!({}));
    assert_eq!(essai, "FR: gratuit");
    let q = recues.lock().unwrap().last().unwrap().clone();
    assert!(!format!("{q:?}").contains("Fictive"), "{q:?}");

    // Ni sur le disque, ni dans une réponse, ni dans les événements.
    let lue = a.b.ok(&a.admin, "lire_reglages_traduction", json!({})).to_string();
    let diagnostic = a.b.ok(&a.admin, "texte_diagnostic", json!({})).to_string();
    let etat = a.b.ok(&a.admin, "script_etat", json!({ "runId": f.run })).to_string();
    for cle in [DEEPL, GOOGLE] {
        absent_du_disque(Path::new(&a.b.chemin("data")), cle);
        assert!([&lue, &diagnostic, &etat, &f.journal].iter().all(|t| !t.contains(cle)));
    }

    // Réglage propre au compte.
    a.b.ok(&a.admin, "compte_creer", json!({ "identifiant": "bob", "motDePasse": MDP, "admin": true }));
    let bob = Banc::cookie(&a.b.connexion("bob", MDP));
    assert_eq!(a.b.ok(&bob, "lire_reglages_traduction", json!({})), defaut);

    // Une clé chiffrée déplacée vers l'autre service, ou un autre compte, ne se déchiffre pas.
    let reglages = a.b.profil("alice").join("comicrust-tauri.json");
    let mut v: Value = serde_json::from_slice(&std::fs::read(&reglages).unwrap()).unwrap();
    v["traduction"]["clesChiffrees"]["google"] = v["traduction"]["clesChiffrees"]["deepl"].clone();
    std::fs::write(&reglages, v.to_string()).unwrap();
    std::fs::write(a.b.profil("bob").join("comicrust-tauri.json"), v.to_string()).unwrap();
    let r = a.b.ok(&a.admin, "lire_reglages_traduction", json!({}));
    assert_eq!((&r["deeplDefinie"], &r["googleDefinie"]), (&json!(true), &json!(false)));
    let r = a.b.ok(&bob, "lire_reglages_traduction", json!({}));
    assert_eq!((&r["deeplDefinie"], &r["googleDefinie"]), (&json!(false), &json!(false)));

    // Clé absente : inchangée ; vide : effacée ; impossible : refusée sans être répétée.
    for mauvaise in ["une clé accentuée", "deux mots", "a\r\nX-Autre: b", &"a".repeat(201)] {
        let r = a.b.cmd(&a.admin, "enregistrer_reglages_traduction", json!({ "reglages": {}, "cleDeepl": mauvaise }));
        assert!(r.statut == 400 && !r.texte().contains(mauvaise), "{} {}", r.statut, r.texte());
    }
    assert_eq!(a.regler_traduction(json!({ "reglages": {} }))["deeplDefinie"], true);
    assert_eq!(a.regler_traduction(json!({ "reglages": {}, "cleDeepl": "" }))["deeplDefinie"], false);
}

/// Service en panne, quota épuisé, clé refusée, redirection : texte d'origine gardé et avertissement.
#[test]
fn echecs_du_service() {
    let (ailleurs, detournees) = faux::serveur(traduire);
    let reponse = std::sync::Arc::new(std::sync::Mutex::new((456, String::new())));
    let imposee = reponse.clone();
    let (adresse, recues) = faux::serveur(move |_| {
        let (s, e) = imposee.lock().unwrap().clone();
        (s, e, b"{}".to_vec())
    });
    let mut a = atelier(&adresse);
    let r = a.b.cmd(&a.admin, "tester_traduction", json!({}));
    assert!(r.statut == 502 && r.texte().contains("aucune clé d'API DeepL"), "{} {}", r.statut, r.texte());
    a.regler_traduction(json!({ "reglages": { "actif": true }, "cleDeepl": DEEPL }));
    let corps = format!("books[0].summary = {ANGLAIS:?}\nbooks[0].notes = {:?}", ANGLAIS.replace("hero", "king"));
    let redirection = format!("Location: {ailleurs}/v2/translate\r\n");
    for (code, entetes, texte, appels) in [
        (456, "", "quota ou crédit du service épuisé", 1),
        (403, "", "clé d'API refusée", 1),
        (307, redirection.as_str(), "traduction de « Summary » impossible", 2),
        (400, "", "HTTP 400", 2),
        // Panne passagère : deux nouveaux essais par texte.
        (503, "", "HTTP 503", 6),
    ] {
        *reponse.lock().unwrap() = (code, entetes.to_string());
        recues.lock().unwrap().clear();
        let f = a.affirmer(&corps);
        assert!(f.journal.contains(texte) && f.journal.contains("texte d'origine gardé"), "{code} : {}", f.journal);
        assert!(!f.journal.contains(DEEPL) && !f.journal.contains(ANGLAIS), "{}", f.journal);
        let apercu = a.apercu(&f.run);
        assert!(apercu.contains(ANGLAIS) && !apercu.contains("FR: "), "{apercu}");
        assert_eq!(recues.lock().unwrap().len(), appels, "{code}");
        let r = a.b.cmd(&a.admin, "tester_traduction", json!({}));
        assert!(r.statut == 502 && !r.texte().contains(DEEPL), "{} {}", r.statut, r.texte());
    }
    assert!(detournees.lock().unwrap().is_empty(), "une redirection emporte la clé");
}

/// Plafond de caractères par exécution : au-delà, le texte d'origine est gardé.
#[test]
fn budget() {
    let (adresse, recues) = faux::serveur(traduire);
    let mut a = atelier(&adresse);
    a.regler_traduction(json!({ "reglages": { "actif": true }, "cleDeepl": DEEPL }));
    let f = a.affirmer(&format!(
        "ligne = {ANGLAIS:?} + ' '\n\
         books[0].summary = '\\n'.join(ligne * 100 for _ in range(33))\nbooks[0].notes = 'More words. ' + ligne * 150"
    ));
    assert!(f.journal.contains("limite de 200000 caractères"), "{}", f.journal);
    assert!(f.journal.contains("traduction de « Notes » impossible"), "{}", f.journal);
    let envoyes: usize = recues.lock().unwrap().iter().map(|q| q.corps.len()).sum();
    assert!((150_000..210_000).contains(&envoyes), "{envoyes}");
}

/// Service muet : arrêter le script n'attend pas sa réponse, et l'arrêt du serveur non plus.
#[test]
fn arret_pendant_la_traduction() {
    let (adresse, recues) = faux::serveur(|q| {
        std::thread::sleep(Duration::from_secs(25));
        traduire(q)
    });
    let mut a = atelier(&adresse);
    a.regler_traduction(json!({ "reglages": { "actif": true }, "cleDeepl": DEEPL }));
    a.ecrire(&format!("books[0].summary = {ANGLAIS:?}"));
    for fois in 1..=2 {
        let run = a.lancer();
        attendre_que("requête envoyée", || recues.lock().unwrap().len() == fois);
        let debut = Instant::now();
        if fois == 1 {
            a.b.ok(&a.admin, "script_arreter", json!({ "runId": run }));
            let f = a.terminer(run);
            assert!(f.journal.contains("arrêt demandé) : texte d'origine gardé"), "{} {}", f.fin, f.journal);
        } else {
            a.b.serveur.fermer();
        }
        assert!(debut.elapsed() < Duration::from_secs(8), "{:?}", debut.elapsed());
    }
}
