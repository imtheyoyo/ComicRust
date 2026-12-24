//! Serveur MySQL qui accepte les connexions et ne répond plus : il ne doit retenir que ceux qui l'interrogent.

use super::*;

const VITE: Duration = Duration::from_secs(8);

fn vite<T>(quoi: &str, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let r = f();
    assert!(t.elapsed() < VITE, "{quoi} : {:?}", t.elapsed());
    r
}

#[test]
fn choisir_la_base_ne_retient_pas_les_droits() {
    let Some(d) = Decor::commun("aucun") else { return };
    let (b, admin) = (&d.b, d.admin.as_str());
    let lea = d.lea();
    let args = json!({ "identifiant": "bob", "motDePasse": MDP, "admin": true });
    b.ok(admin, "compte_creer", args);
    let bob = Banc::cookie(&b.connexion("bob", MDP));
    let max = b.compte_partage(admin, "max", &["bd/Serie"]);
    let cle_bob = b.profil("bob");
    d.cr.relais.muet.store(true, Ordering::SeqCst);
    std::thread::scope(|s| {
        let choix = ["comicrack", "aucun"].map(|a| json!({ "source": "commune", "avancement": a }));
        let [suivre, simple] = choix;
        let bob = s.spawn(move || b.cmd(&bob, "base_choisir", suivre).statut);
        let max = s.spawn(move || b.cmd(&max, "base_choisir", simple).statut);
        std::thread::sleep(Duration::from_millis(500));
        // Le compte de lea est ouvert sur la base muette, ceux de bob et de max attendent sa réponse.
        let dossiers = json!({ "identifiant": "lea", "dossiers": [b.chemin("bd/Prive")] });
        vite("droits réduits", || b.ok(admin, "compte_definir_dossiers", dossiers));
        vite("compte supprimé", || b.ok(admin, "compte_supprimer", json!({ "identifiant": "bob" })));
        // Elle répond de nouveau : la demande du compte supprimé n'aboutit pas.
        d.cr.relais.muet.store(false, Ordering::SeqCst);
        assert_eq!((bob.join().unwrap(), max.join().unwrap()), (401, 200));
    });
    assert!(!cle_bob.exists(), "profil d'un compte supprimé recréé");
    let l = b.ok(admin, "base_lire", json!({}));
    assert!(l["comptes"].as_array().unwrap().iter().all(|c| c["suitComicrack"] == json!(false)), "{l}");
    d.choisir(admin, "commune", "comicrack"); // la place n'est pas prise par le compte supprimé
    attendre_que("nouveaux droits", || ids(b, &lea, None) == [B]);
}

#[test]
fn retirer_la_base_et_supprimer_un_compte_pendant_un_silence() {
    let Some(d) = Decor::commun("aucun") else { return };
    let (b, admin) = (&d.b, d.admin.as_str());
    let lea = d.lea();
    let max = b.compte_partage(admin, "max", &["bd/Serie"]);
    d.cr.relais.muet.store(true, Ordering::SeqCst);
    std::thread::sleep(Duration::from_secs(6)); // un sondage est en cours
    std::thread::scope(|s| {
        s.spawn(|| b.cmd(&max, "base_choisir", json!({ "source": "commune", "avancement": "aucun" })));
        s.spawn(|| b.cmd(admin, "base_definir", d.demande(1)));
        // Toutes les places des essais, et plus.
        for _ in 0..5 {
            let a = json!({ "cible": "comicrack", "connexion": d.cr.connexion() });
            s.spawn(|| b.cmd(admin, "base_tester", a));
        }
        std::thread::sleep(Duration::from_millis(500));
        vite("compte supprimé", || b.ok(admin, "compte_supprimer", json!({ "identifiant": "lea" })));
        vite("comptes", || b.ok(admin, "comptes_lister", json!({})));
        assert_eq!(vite("base retirée", || b.statut(admin, "base_retirer", json!({ "revision": 1 }))), 200);
        d.cr.relais.muet.store(false, Ordering::SeqCst);
    });
    assert_eq!(b.cmd(&lea, "capacites", json!({})).statut, 401);
    let l = b.ok(admin, "base_lire", json!({}));
    assert_eq!((&l["configuree"], &l["revision"]), (&json!(false), &json!(2)), "réglage arrivé trop tard : refusé");
}

/// Redémarrage avec un serveur muet : ouvrir la page ne retient pas la place du compte.
#[test]
fn ouverture_d_un_profil_sur_une_base_muette() {
    let Some(d) = Decor::commun("aucun") else { return };
    let lea = d.lea();
    drop(lea);
    let Decor { b, cr, .. } = d;
    cr.relais.muet.store(true, Ordering::SeqCst);
    let b = b.relancer();
    let (admin, lea) = (Banc::cookie(&b.connexion("alice", MDP)), Banc::cookie(&b.connexion("lea", MDP)));
    std::thread::scope(|s| {
        let ouverture = s.spawn(|| b.cmd(&lea, "ouvrir_bibliotheque", json!({})).statut);
        std::thread::sleep(Duration::from_millis(500));
        vite("compte supprimé", || b.ok(&admin, "compte_supprimer", json!({ "identifiant": "lea" })));
        assert_ne!(ouverture.join().unwrap(), 200);
    });
    cr.relais.muet.store(false, Ordering::SeqCst);
}
