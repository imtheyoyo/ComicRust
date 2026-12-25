//! Mesures (pas des tests) : `cargo test --release -p comicrust-web --test mesures -- --ignored --nocapture
//! --test-threads 1`.

#![cfg(unix)]

mod commun;
#[path = "commun/horloge.rs"]
mod horloge;

use comicrust_core::library::LibraryBook;
use comicrust_core::store::{new_book_id, Store, StoreConfig};
use commun::*;
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Réglable : `DOSSIERS=50 LIVRES=5000`.
fn nombre(nom: &str, defaut: usize) -> usize {
    std::env::var(nom).ok().and_then(|v| v.parse().ok()).unwrap_or(defaut)
}

/// Compte restreint à beaucoup de dossiers et de livres.
fn grosse_bibliotheque(b: &Banc) -> (String, String, Vec<String>) {
    let (n_dossiers, n_livres) = (nombre("DOSSIERS", 500), nombre("LIVRES", 20_000));
    let admin = b.admin();
    let mut livres = Vec::new();
    for d in 0..n_dossiers {
        std::fs::create_dir(b.chemin(&format!("bd/D{d:03}"))).unwrap();
    }
    for i in 0..n_livres {
        let f = b.chemin(&format!("bd/D{:03}/Serie {i:05}.cbz", i % n_dossiers));
        std::fs::write(&f, b"").unwrap();
        livres.push(LibraryBook { id: new_book_id(), file: Some(f), ..Default::default() });
    }
    let dossiers: Vec<String> = (0..n_dossiers).map(|d| b.chemin(&format!("bd/D{d:03}"))).collect();
    let args = json!({ "identifiant": "lea", "motDePasse": MDP, "admin": false, "dossiers": dossiers });
    b.ok(&admin, "compte_creer", args);
    let lea = Banc::cookie(&b.connexion("lea", MDP));
    b.ok(&lea, "configurer_premier_demarrage", json!({ "choix": { "mode": "autonome" } }));
    let base = StoreConfig::Sqlite(b.profil("lea").join("comicrust.db"));
    Store::open_existing(&base).unwrap().upsert(&livres).unwrap();
    assert_eq!(b.ok(&lea, "relire_bibliotheque", json!({}))["nbLivres"], json!(n_livres));
    (admin, lea, dossiers)
}

fn mediane(mut v: Vec<Duration>) -> Duration {
    v.sort();
    v[v.len() / 2]
}

fn chrono(f: impl FnOnce()) -> Duration {
    let t = Instant::now();
    f();
    t.elapsed()
}

#[test]
#[ignore = "mesure"]
fn cout_du_perimetre_et_saturation() {
    let b = Banc::nouveau();
    let (admin, lea, dossiers) = grosse_bibliotheque(&b);
    let relire = || drop(b.ok(&lea, "relire_bibliotheque", json!({})));
    println!("chargement, compte restreint : {:?}", mediane((0..7).map(|_| chrono(relire)).collect()));
    let bac = &b.serveur.profil(&b.serveur.magasin.utilisateur("lea").unwrap()).unwrap().bac;
    let dernier = dossiers.len() - 1;
    let livre = format!("{}/Serie {dernier:05}.cbz", dossiers[dernier]);
    let verifier = || drop(bac.verifier_livre(&livre).unwrap());
    println!("contrôle d'un livre (couverture, page) : {:?}", mediane((0..99).map(|_| chrono(verifier)).collect()));

    let requete = json!({ "requete": { "tri": "serie", "sensTri": "asc", "debut": 0, "nombre": 10 } });
    b.ok(&admin, "configurer_premier_demarrage", json!({ "choix": { "mode": "autonome" } }));
    let lister = || drop(b.cmd(&admin, "lister_livres", requete.clone()));
    println!("administrateur, au calme : {:?}", mediane((0..9).map(|_| chrono(lister)).collect()));
    if std::env::var_os("SANS_CHARGE").is_some() {
        return;
    }
    let fini = AtomicBool::new(false);
    std::thread::scope(|s| {
        for _ in 0..100 {
            s.spawn(|| {
                while !fini.load(Ordering::SeqCst) {
                    // Une réponse trop tardive fait échouer le client : sans importance ici.
                    let demande = || b.cmd(&lea, "relire_bibliotheque", json!({}));
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(demande));
                }
            });
        }
        std::thread::sleep(Duration::from_secs(3));
        let t: Vec<Duration> = (0..9).map(|_| chrono(lister)).collect();
        println!(
            "administrateur, compte restreint à 100 connexions : max {:?}, médiane {:?}",
            t.iter().max(),
            mediane(t.clone())
        );
        let retirer = || drop(b.ok(&admin, "compte_definir_dossiers", json!({ "identifiant": "lea", "dossiers": [] })));
        println!("retrait de ses dossiers : {:?}", chrono(retirer));
        fini.store(true, Ordering::SeqCst);
    });
}

/// Mémoire résidente du processus, en Mio.
fn memoire() -> u64 {
    let t = std::fs::read_to_string("/proc/self/status").unwrap();
    let l = t.lines().find(|l| l.starts_with("VmRSS")).unwrap();
    l.split_whitespace().nth(1).unwrap().parse::<u64>().unwrap() / 1024
}

/// Analyse automatique des bibliothèques de plusieurs comptes absents (`COMPTES=3 LIVRES=20000`).
#[test]
#[ignore = "mesure"]
fn analyse_automatique_de_comptes_absents() {
    use horloge::*;
    let (comptes, livres, dossiers) = (nombre("COMPTES", 3), nombre("LIVRES", 20_000), nombre("DOSSIERS", 500));
    let b = Banc::nouveau();
    let modele = std::fs::read(b.chemin("bd/Album 01.cbz")).unwrap();
    for d in 0..dossiers {
        std::fs::create_dir(b.chemin(&format!("bd/D{d:03}"))).unwrap();
    }
    for i in 0..livres {
        std::fs::write(b.chemin(&format!("bd/D{:03}/Serie {i:05}.cbz", i % dossiers)), &modele).unwrap();
    }
    let admin = b.admin();
    b.ok(&admin, "configurer_premier_demarrage", json!({ "choix": { "mode": "autonome" } }));
    let _h = Horloge::poser(&b, MIDI);
    for i in 0..comptes {
        let c = b.compte(&admin, &format!("c{i}"));
        b.ok(&c, "configurer_premier_demarrage", json!({ "choix": { "mode": "autonome" } }));
        definir(&b, &c, "personnelle", "1h");
    }
    let b = b.relancer();
    let admin = Banc::cookie(&b.connexion("alice", MDP));
    b.ok(&admin, "ouvrir_bibliotheque", json!({}));
    let h = Horloge::poser(&b, MIDI);
    let fini = AtomicBool::new(false);
    println!("au repos : {} Mio", memoire());
    let requete = json!({ "requete": { "tri": "serie", "sensTri": "asc", "debut": 0, "nombre": 10 } });
    let lister = || drop(b.cmd(&admin, "lister_livres", requete.clone()));
    println!("commande d'un autre compte, au calme : {:?}", mediane((0..50).map(|_| chrono(lister)).collect()));
    for passage in ["premier", "sans changement", "sans changement"] {
        h.avancer(2 * HEURE);
        fini.store(false, Ordering::SeqCst);
        let (duree, pointe, t) = std::thread::scope(|s| {
            let suivi = s.spawn(|| {
                let (mut pointe, mut t) = (0, Vec::new());
                while !fini.load(Ordering::SeqCst) {
                    pointe = pointe.max(memoire());
                    t.push(chrono(lister));
                    std::thread::sleep(Duration::from_millis(20));
                }
                (pointe, t)
            });
            let duree = chrono(|| assert_eq!(tour(&b), comptes));
            fini.store(true, Ordering::SeqCst);
            let (pointe, t) = suivi.join().unwrap();
            (duree, pointe, t)
        });
        println!(
            "{passage} : {comptes} comptes de {livres} livres en {duree:?}, pointe {pointe} Mio, après {} Mio ; commande \
             d'un autre compte : médiane {:?}, max {:?}",
            memoire(),
            mediane(t.clone()),
            t.iter().max().unwrap()
        );
    }
}
