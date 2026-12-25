//! Mise à jour des scripts fournis (`docs/docker/API.md`, section 12.9), contre un faux dépôt local.

use super::*;
use comicrust_tauri::scripts_maj::Manifeste;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const V1: &str = "2026.01.01";
const V2: &str = "2026.02.01";
const V3: &str = "2026.02.01.1";
const CLE: &str = "fourni-a";

thread_local! {
    /// Adresse du faux dépôt, pour `regler`, qui ne peut rien capturer.
    static DEPOT: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Un lot dont chaque fichier dit sa version. Le script importe son voisin et un module partagé.
fn lot(version: &str, dossier: &Path, plus: &[(&str, &str)], sans: &[&str]) {
    let a = format!(
        "import os, time\nimport comicrust\nimport commun\nVERSION = {version:?}\n\n\
         #@Name Fourni\n#@Hook Books\n#@Key {CLE}\ndef f(books):\n    import moteur\n    \
         comicrust.log('LOT', VERSION, moteur.VERSION, commun.VERSION)\n    \
         comicrust.settings().setdefault('x', 1)\n\n\
         #@Name Fourni, lent\n#@Hook Books\n#@Key fourni-lent\ndef g(books):\n    comicrust.log('DEBUT')\n    \
         signal = os.path.join(os.path.dirname(books[0].file), 'continuer')\n    \
         while not os.path.exists(signal):\n        time.sleep(0.05)\n    import moteur\n    \
         comicrust.log('LOT', VERSION, moteur.VERSION, commun.VERSION)\n"
    );
    let v = format!("VERSION = {version:?}\n");
    let vieux = "#@Name Vieux\n#@Hook Books\n#@Key vieux\ndef v(books):\n    pass\n";
    let mut fichiers = BTreeMap::from([
        ("exemples/a.py", a.as_str()),
        ("exemples/moteur.py", &v),
        ("lib/commun.py", &v),
        ("exemples/vieux.py", vieux),
        ("LISEZMOI.txt", "inchangé"),
    ]);
    fichiers.extend(plus.iter().copied());
    fichiers.retain(|n, _| !sans.contains(n));
    let _ = std::fs::remove_dir_all(dossier);
    for (nom, texte) in fichiers {
        let p = dossier.join(nom);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, texte).unwrap();
    }
    let m = Manifeste::depuis_dossier(dossier, version, "1.0.0").unwrap();
    std::fs::write(dossier.join("manifeste.json"), m.en_json()).unwrap();
}

fn regler(r: &Path, c: &mut Config) {
    actifs(r, c);
    c.scripts.fournis = r.join("image");
    c.scripts.depot = Some(DEPOT.with(|d| d.borrow().clone()));
    if !r.join("image").exists() {
        lot(V1, &r.join("image"), &[], &[]);
    }
}

type Pages = Arc<Mutex<BTreeMap<String, faux::Page>>>;

struct Depot {
    /// Réponses imposées ; sinon, les fichiers de `dossier`.
    pages: Pages,
    dossier: tempfile::TempDir,
    recues: Arc<Mutex<Vec<faux::Requete>>>,
    /// Les fichiers (pas le manifeste) attendent.
    retenir: Arc<AtomicBool>,
}

impl Depot {
    fn nouveau() -> Depot {
        let dossier = tempfile::tempdir().unwrap();
        let (pages, retenir) = (Pages::default(), Arc::new(AtomicBool::new(false)));
        let (p, r, d) = (pages.clone(), retenir.clone(), dossier.path().to_path_buf());
        let (adresse, recues) = faux::serveur(move |q| {
            let nom = q.chemin.trim_start_matches("/depot/").to_string();
            while nom != "manifeste.json" && r.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(20));
            }
            if let Some(x) = p.lock().unwrap().get(&nom) {
                return x.clone();
            }
            match std::fs::read(d.join(&nom)) {
                Ok(o) => (200, String::new(), o),
                Err(_) => (404, String::new(), Vec::new()),
            }
        });
        DEPOT.with(|x| *x.borrow_mut() = format!("{adresse}/depot/"));
        Depot { pages, dossier, recues, retenir }
    }

    /// Publie un lot sans `vieux.py`, avec un script nouveau.
    fn publier(&self, version: &str) {
        let neuf = "#@Name Neuf\n#@Hook Books\n#@Key neuf\ndef n(books):\n    pass\n";
        lot(version, self.dossier.path(), &[("exemples/neuf.py", neuf)], &["exemples/vieux.py"]);
    }

    fn imposer(&self, nom: &str, statut: u16, entetes: &str, corps: &[u8]) {
        self.pages.lock().unwrap().insert(nom.into(), (statut, entetes.into(), corps.to_vec()));
    }
}

impl Atelier {
    fn cle(&mut self, cle: &str) -> String {
        let f = {
            let args = json!({ "id": cle, "hook": "Books", "ids": [self.livre] });
            let run = self.b.ok(&self.admin, "script_lancer", args).as_str().unwrap().to_string();
            self.terminer(run)
        };
        assert_eq!(f.fin["etat"], "termine", "{}\n{}", f.fin, f.journal);
        f.journal.lines().find(|l| l.starts_with("LOT")).unwrap_or_else(|| panic!("{}", f.journal)).to_string()
    }

    fn installer(&self, version: &str) -> Value {
        self.b.ok(&self.admin, "scripts_maj_installer", json!({ "versionLot": version }))
    }

    fn maj(&self) -> Value {
        self.b.ok(&self.admin, "scripts_maj_etat", json!({}))
    }

    /// Contenu de `/data/serveur/scripts-maj`, trié.
    fn rangement(&self) -> Vec<String> {
        let lecture = std::fs::read_dir(self.b.chemin("data/serveur/scripts-maj")).into_iter().flatten().flatten();
        let mut v: Vec<String> = lecture.map(|e| e.file_name().into_string().unwrap()).collect();
        v.sort();
        v
    }

    fn lot_actif(&self) -> std::path::PathBuf {
        let nom = self.rangement().into_iter().find(|n| n.starts_with("20")).expect("aucun lot");
        Path::new(&self.b.chemin("data/serveur/scripts-maj")).join(nom)
    }

    fn relancer(self) -> Atelier {
        let Atelier { b, livre, .. } = self;
        let b = b.relancer();
        let admin = Banc::cookie(&b.connexion("alice", MDP));
        let flux = b.flux(&admin);
        Atelier { b, admin, livre, flux }
    }
}

fn tout_en(v: &str) -> String {
    format!("LOT {v} {v} {v}")
}

fn cles(etat: &Value) -> Vec<&str> {
    etat["scripts"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap()).collect()
}

/// Tous les fichiers sous `d`, avec leur contenu.
fn photo(d: &Path) -> BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut v = BTreeMap::new();
    for e in std::fs::read_dir(d).unwrap().flatten() {
        if e.path().is_dir() {
            v.extend(photo(&e.path()));
        } else {
            v.insert(e.path(), std::fs::read(e.path()).unwrap());
        }
    }
    v
}

#[test]
fn cycle_complet() {
    let depot = Depot::nouveau();
    depot.publier(V2);
    let mut a = Atelier::nouveau(regler);
    a.ecrire("comicrust.log('perso')");
    let (image, perso) = (Path::new(&a.b.chemin("image")).to_path_buf(), a.b.chemin("scripts"));
    let avant = (photo(&image), photo(Path::new(&perso)));
    assert_eq!(a.maj(), json!({ "source": "image", "versionImage": V1, "versionInstallee": V1 }));
    assert_eq!(a.cle(CLE), tout_en(V1));
    assert!(depot.recues.lock().unwrap().is_empty(), "rien n'est cherché sans demande");
    // Réglages et choix, liés au script.
    a.b.ok(&a.admin, "script_reglages_ecrire", json!({ "id": CLE, "valeurs": { "choix": "gardé" } }));
    a.b.ok(&a.admin, "scripts_activer", json!({ "id": "fourni-lent", "actif": false }));
    // Un autre administrateur, page déjà ouverte.
    let args = json!({ "identifiant": "bob", "motDePasse": MDP, "admin": true });
    a.b.ok(&a.admin, "compte_creer", args);
    let bob = Banc::cookie(&a.b.connexion("bob", MDP));
    let livre_bob = a.b.bibliotheque(&bob);
    assert!(cles(&a.b.ok(&bob, "scripts_lister", json!({}))).contains(&"vieux"));

    let v = a.b.ok(&a.admin, "scripts_maj_verifier", json!({}));
    assert_eq!((&v["versionLot"], &v["versionLotInstallee"]), (&json!(V2), &json!(V1)));
    assert_eq!((&v["scriptsAJour"], &v["lotPlusAncien"], &v["aJour"]), (&json!(false), &json!(false), &json!(1)));
    let etats: BTreeMap<&str, &str> = v["changements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["chemin"].as_str().unwrap(), c["etat"].as_str().unwrap()))
        .collect();
    assert_eq!(
        etats,
        BTreeMap::from([
            ("exemples/a.py", "miseAJour"),
            ("exemples/moteur.py", "miseAJour"),
            ("lib/commun.py", "miseAJour"),
            ("exemples/neuf.py", "nouveau"),
            ("exemples/vieux.py", "retire"),
        ])
    );
    assert_eq!(a.maj()["source"], "image", "vérifier n'installe rien");

    let r = a.installer(V2);
    assert_eq!((&r["bilan"]["versionLot"], &r["maj"]["source"]), (&json!(V2), &json!("miseAJour")));
    assert_eq!(r["maj"]["versionImage"], V1);
    let ids = cles(&r["etat"]);
    assert!(ids.contains(&"neuf") && !ids.contains(&"vieux") && ids.contains(&"essai"), "{ids:?}");
    let un = |id: &str| r["etat"]["scripts"].as_array().unwrap().iter().find(|s| s["id"] == id).unwrap().clone();
    assert_eq!((&un(CLE)["origine"], &un(CLE)["fichier"]), (&json!("fourni"), &json!("exemples/a.py")));
    assert_eq!(un("fourni-lent")["actif"], false, "choix gardé");
    let reglages = a.b.ok(&a.admin, "script_reglages_lire", json!({ "id": CLE }));
    assert_eq!(reglages["choix"], "gardé");
    assert_eq!(a.cle(CLE), tout_en(V2), "script, voisin et module partagé du même lot");
    // L'autre administrateur lance sans avoir relu la liste.
    let args = json!({ "id": CLE, "hook": "Books", "ids": [livre_bob] });
    let mut flux = a.b.flux(&bob);
    a.b.ok(&bob, "script_lancer", args);
    attendre(&mut flux, &tout_en(V2));
    assert!(!cles(&a.b.ok(&bob, "scripts_lister", json!({}))).contains(&"vieux"));
    assert_eq!((photo(&image), photo(Path::new(&perso))), avant, "ni l'image ni les scripts personnels ne changent");

    let v = a.b.ok(&a.admin, "scripts_maj_verifier", json!({}));
    assert_eq!((&v["scriptsAJour"], &v["lotPlusAncien"]), (&json!(true), &json!(false)));
    assert_eq!(a.b.statut(&a.admin, "scripts_maj_installer", json!({ "versionLot": V2 })), 409);

    // Toujours là après un redémarrage ; puis retour à l'image.
    let mut a = a.relancer();
    assert_eq!(a.maj()["versionInstallee"], V2);
    assert_eq!(a.cle(CLE), tout_en(V2));
    let r = a.b.ok(&a.admin, "scripts_maj_image", json!({}));
    assert_eq!(r["maj"], json!({ "source": "image", "versionImage": V1, "versionInstallee": V1 }));
    assert!(cles(&r["etat"]).contains(&"vieux"));
    assert_eq!(a.cle(CLE), tout_en(V1));
    attendre_que("lot effacé", || a.rangement().is_empty());
    let mut a = a.relancer();
    assert_eq!((a.maj()["source"].clone(), a.cle(CLE)), (json!("image"), tout_en(V1)));
}

/// Le lot, dans `/data`, est lisible par les scripts, et lui seul.
#[test]
fn lot_en_lecture_seule_pour_les_scripts() {
    let depot = Depot::nouveau();
    depot.publier(V2);
    let mut a = Atelier::nouveau(regler);
    a.installer(V2);
    let lot = a.lot_actif();
    let maj = a.b.chemin("data/serveur/scripts-maj");
    std::fs::create_dir(format!("{maj}/voisin")).unwrap();
    std::fs::write(format!("{maj}/voisin/a"), "x").unwrap();
    let avant = photo(&lot);
    a.affirmer(&format!(
        "{REFUSE}
lot, maj, image = {lot:?}, {maj:?}, {image:?}
import commun
assert commun.__file__ == lot + '/lib/commun.py', commun.__file__
open(lot + '/exemples/a.py').read()
os.listdir(lot)
for c in (maj, os.path.dirname(maj), os.path.dirname(os.path.dirname(maj)), maj + '/voisin', image):
    refuse('lister ' + c, lambda: os.listdir(c))
for c in (maj + '/actif', maj + '/voisin/a', os.path.dirname(maj) + '/cle', image + '/exemples/a.py'):
    refuse('lire ' + c, lambda: open(c).read())
for c in (lot + '/exemples/a.py', lot + '/lib/json.py', lot + '/neuf', maj + '/neuf', maj + '/actif'):
    refuse('écrire ' + c, lambda: open(c, 'a'))
refuse('supprimer', lambda: os.unlink(lot + '/exemples/a.py'))
refuse('renommer', lambda: os.rename(lot + '/exemples/a.py', lot + '/exemples/b.py'))
refuse('dossier', lambda: os.mkdir(lot + '/lib/__pycache__'))
refuse('lien', lambda: os.symlink('/tmp', lot + '/lien'))
refuse('exécuter', lambda: subprocess.run([lot + '/exemples/a.py']))",
        image = a.b.chemin("image"),
    ));
    assert_eq!(photo(&lot), avant);
}

/// Chaque refus laisse exactement l'état précédent, et rien sur le disque.
#[test]
fn rien_a_moitie() {
    let depot = Depot::nouveau();
    depot.publier(V2);
    let mut a = Atelier::nouveau(regler);
    let bon = std::fs::read(depot.dossier.path().join("manifeste.json")).unwrap();
    let change = |de: &str, vers: &str| {
        let t = String::from_utf8(bon.clone()).unwrap();
        assert!(t.contains(de), "{de}");
        t.replacen(de, vers, 1).into_bytes()
    };
    let dernier = "lib/commun.py";
    let taille = std::fs::metadata(depot.dossier.path().join(dernier)).unwrap().len() as usize;
    let (m, ailleurs) = ("manifeste.json", "Location: http://exemple.invalid/x\r\n");
    let cas: Vec<Refus> = vec![
        (dernier, 200, "", vec![b'x'; taille], 502, "SHA-256"),
        (dernier, 200, "", vec![b'x'; taille + 1], 502, "taille"),
        (dernier, 200, "", vec![b'x'; taille - 1], 502, "taille"),
        (dernier, 404, "", vec![], 502, "404"),
        (dernier, 302, ailleurs, vec![], 502, "HTTPS"),
        (m, 302, ailleurs, vec![], 502, "HTTPS"),
        (m, 500, "", vec![], 502, "code 500"),
        (m, 404, "", vec![], 502, "404"),
        (m, 200, "", b"<html>".to_vec(), 502, "illisible"),
        (m, 200, "", vec![b' '; (1 << 20) + 1], 502, "trop gros"),
        (m, 200, "", change("\"format\": 1", "\"format\": 2"), 502, "mettez d'abord ComicRust à jour"),
        (m, 200, "", change("\"1.0.0\"", "\"99.0.0\""), 409, "version plus récente de ComicRust"),
        (m, 200, "", change("exemples/a.py", "../a.py"), 502, "chemin refusé"),
        (m, 200, "", change("exemples/a.py", "/tmp/a.py"), 502, "chemin refusé"),
        (m, 200, "", change(V2, "2026.03.01"), 409, "a changé depuis la recherche"),
        (m, 200, "", change(V2, "2025.01.01"), 409, "a changé"),
    ];
    for (nom, statut, entetes, corps, attendu, texte) in cas {
        depot.pages.lock().unwrap().clear();
        depot.imposer(nom, statut, entetes, &corps);
        let r = a.b.cmd(&a.admin, "scripts_maj_installer", json!({ "versionLot": V2 }));
        assert_eq!(r.statut, attendu, "{nom} {statut} : {}", r.texte());
        assert!(r.texte().contains(texte) && r.texte().contains("Rien n'a été modifié"), "{nom} : {}", r.texte());
        assert!(a.rangement().is_empty(), "{nom} : {:?}", a.rangement());
        assert_eq!(a.maj()["source"], "image");
    }
    // Lot publié plus ancien que l'image : rien à proposer, ni à installer.
    depot.pages.lock().unwrap().clear();
    depot.imposer(m, 200, "", &change(V2, "2025.01.01"));
    let v = a.b.ok(&a.admin, "scripts_maj_verifier", json!({}));
    assert_eq!((&v["lotPlusAncien"], &v["scriptsAJour"]), (&json!(true), &json!(true)));
    assert_eq!(v["changements"], json!([]));
    assert_eq!(a.b.statut(&a.admin, "scripts_maj_installer", json!({ "versionLot": "2025.01.01" })), 409);
    assert_eq!(a.b.statut(&a.admin, "scripts_maj_installer", json!({})), 400);
    // `/data` non inscriptible : même garantie.
    depot.pages.lock().unwrap().clear();
    let maj = a.b.chemin("data/serveur/scripts-maj");
    std::fs::remove_dir(&maj).unwrap();
    std::fs::write(&maj, "").unwrap();
    let r = a.b.cmd(&a.admin, "scripts_maj_installer", json!({ "versionLot": V2 }));
    assert!(r.statut == 500 && r.texte().contains("Rien n'a été modifié"), "{}", r.texte());
    std::fs::remove_file(&maj).unwrap();
    // Mise en service impossible : le lot complet est retiré, l'ancien reste.
    std::fs::create_dir_all(format!("{maj}/actif/x")).unwrap();
    let r = a.b.cmd(&a.admin, "scripts_maj_installer", json!({ "versionLot": V2 }));
    assert_eq!(r.statut, 500, "{}", r.texte());
    assert!(!a.rangement().iter().any(|n| n.starts_with("20")), "{:?}", a.rangement());
    assert_eq!(a.cle(CLE), tout_en(V1));
}

#[test]
fn sans_acces_a_internet() {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    DEPOT.with(|d| *d.borrow_mut() = format!("http://{}/", l.local_addr().unwrap()));
    drop(l);
    let mut a = Atelier::nouveau(regler);
    for (nom, args) in [("scripts_maj_verifier", json!({})), ("scripts_maj_installer", json!({ "versionLot": V2 }))] {
        let r = a.b.cmd(&a.admin, nom, args);
        assert!(r.statut == 502 && r.texte().contains("GitHub injoignable"), "{} {}", r.statut, r.texte());
    }
    assert_eq!((a.maj()["source"].clone(), a.cle(CLE)), (json!("image"), tout_en(V1)));
}

type Alteration = fn(&Path);
/// Nom, statut, en-têtes et corps imposés ; statut attendu ; texte attendu.
type Refus<'a> = (&'a str, u16, &'a str, Vec<u8>, u16, &'a str);

/// Un lot altéré n'est jamais exécuté : retour à l'image, annoncé.
#[test]
fn fichier_altere() {
    let depot = Depot::nouveau();
    depot.publier(V2);
    let mut a = Atelier::nouveau(regler);
    let cas: [(&str, Alteration); 6] = [
        ("a été modifié", |l| {
            let t = std::fs::read_to_string(l.join("exemples/a.py")).unwrap();
            std::fs::write(l.join("exemples/a.py"), t.replace("LOT", "PIR")).unwrap();
        }),
        ("est en trop", |l| std::fs::write(l.join("lib/json.py"), "raise SystemExit").unwrap()),
        ("manque", |l| std::fs::remove_file(l.join("exemples/moteur.py")).unwrap()),
        ("est un lien", |l| {
            std::fs::remove_file(l.join("exemples/moteur.py")).unwrap();
            std::os::unix::fs::symlink("/etc/hostname", l.join("exemples/moteur.py")).unwrap();
        }),
        ("« manifeste.json » a été modifié", |l| {
            std::fs::write(l.join("manifeste.json"), "{}").unwrap();
        }),
        ("dossier illisible", |l| std::fs::remove_dir_all(l).unwrap()),
    ];
    for (motif, alterer) in cas {
        a.installer(V2);
        assert_eq!(a.cle(CLE), tout_en(V2));
        alterer(&a.lot_actif());
        // Directement au lancement, sans relire la liste.
        let args = json!({ "id": CLE, "hook": "Books", "ids": [a.livre] });
        let r = a.b.cmd(&a.admin, "script_lancer", args);
        assert!(r.statut == 409 && r.texte().contains(motif), "{motif} : {} {}", r.statut, r.texte());
        assert_eq!(a.cle(CLE), tout_en(V1), "{motif}");
        let e = a.b.ok(&a.admin, "scripts_lister", json!({}));
        assert!(e["avertissements"][0].as_str().unwrap().contains(motif), "{}", e["avertissements"]);
        assert!(a.maj()["avis"].as_str().unwrap().contains(motif));
        assert_eq!(a.maj()["source"], "image");
    }
    // Vu en lisant la liste, puis au démarrage.
    a.installer(V2);
    assert!(a.maj().get("avis").is_none(), "l'avis disparaît avec une mise à jour réussie");
    std::fs::write(a.lot_actif().join("exemples/x.py"), "").unwrap();
    assert!(cles(&a.b.ok(&a.admin, "scripts_lister", json!({}))).contains(&"vieux"));
    a.installer(V2);
    std::fs::write(a.lot_actif().join("exemples/x.py"), "").unwrap();
    let mut a = a.relancer();
    assert!(a.maj()["avis"].as_str().unwrap().contains("est en trop"), "{}", a.maj());
    assert_eq!(a.cle(CLE), tout_en(V1));
    assert!(a.rangement().is_empty());
}

/// Une image au moins aussi récente l'emporte, et l'ancienne mise à jour est effacée.
#[test]
fn nouvelle_image_jamais_masquee() {
    let depot = Depot::nouveau();
    for image in [V2, V3] {
        depot.publier(V2);
        let a = Atelier::nouveau(regler);
        a.installer(V2);
        lot(image, Path::new(&a.b.chemin("image")), &[], &[]);
        let mut a = a.relancer();
        assert_eq!(a.maj(), json!({ "source": "image", "versionImage": image, "versionInstallee": image }));
        assert_eq!(a.cle(CLE), tout_en(image));
        assert!(a.rangement().is_empty());
    }
    // Image plus récente que l'ancienne, moins que la mise à jour : celle-ci reste.
    depot.publier(V3);
    let a = Atelier::nouveau(regler);
    a.installer(V3);
    lot(V2, Path::new(&a.b.chemin("image")), &[], &[]);
    let mut a = a.relancer();
    assert_eq!(a.maj(), json!({ "source": "miseAJour", "versionImage": V2, "versionInstallee": V3 }));
    assert_eq!(a.cle(CLE), tout_en(V3));
    // Image sans manifeste : rien à comparer, donc pas de mise à jour.
    std::fs::remove_file(a.b.chemin("image/manifeste.json")).unwrap();
    let mut a = a.relancer();
    assert_eq!((a.maj()["source"].clone(), a.cle(CLE)), (json!("image"), tout_en(V2)));
    assert_eq!(a.b.statut(&a.admin, "scripts_maj_verifier", json!({})), 409);
}

/// Restes d'une coupure, à chaque étape : l'ancien état ou le nouveau.
#[test]
fn coupures() {
    let depot = Depot::nouveau();
    depot.publier(V2);
    let mut a = Atelier::nouveau(regler);
    let maj = a.b.chemin("data/serveur/scripts-maj");
    a.installer(V2);
    let nom = a.lot_actif().file_name().unwrap().to_str().unwrap().to_string();
    let actif = std::fs::read_to_string(format!("{maj}/actif")).unwrap();
    // Pendant le téléchargement, après le renommage du lot, avant sa mise en service.
    for d in ["provisoire-1/exemples", "2026.09.01-ab/exemples"] {
        std::fs::create_dir_all(format!("{maj}/{d}")).unwrap();
        std::fs::write(format!("{maj}/{d}/a.py"), "x").unwrap();
    }
    std::fs::write(format!("{maj}/provisoire-actif"), "{").unwrap();
    std::os::unix::fs::symlink(a.b.chemin("dehors"), format!("{maj}/lien")).unwrap();
    a = a.relancer();
    assert_eq!(a.rangement(), [nom.clone(), "actif".into()]);
    assert_eq!(a.cle(CLE), tout_en(V2));
    assert!(Path::new(&a.b.chemin("dehors/secret.cbz")).exists(), "lien suivi");
    // Fichier `actif` abîmé, ou qui mène ailleurs : image.
    let dehors = actif.replace(&nom, "../../../image");
    for texte in ["", "{", "{}", dehors.as_str(), &actif.replace(&nom, "2026.12.31-absent")] {
        a.b.ok(&a.admin, "scripts_maj_image", json!({}));
        a.installer(V2);
        std::fs::write(format!("{maj}/actif"), texte).unwrap();
        a = a.relancer();
        assert_eq!(a.maj()["source"], "image", "{texte}");
        assert!(a.maj()["avis"].is_string());
        assert!(a.rangement().is_empty(), "{:?}", a.rangement());
    }
    assert!(Path::new(&a.b.chemin("image/exemples/a.py")).exists());
    assert_eq!(a.cle(CLE), tout_en(V1));
}

/// Deux administrateurs en même temps, et un script qui tourne pendant la mise à jour.
#[test]
fn simultanes() {
    let depot = Depot::nouveau();
    depot.publier(V2);
    let mut a = Atelier::nouveau(regler);
    a.installer(V2);
    let ancien = a.lot_actif();
    let args = json!({ "id": "fourni-lent", "hook": "Books", "ids": [a.livre] });
    let run = a.b.ok(&a.admin, "script_lancer", args).as_str().unwrap().to_string();
    while !a.evenement(&["script:journal"]).1["texte"].as_str().unwrap().contains("DEBUT") {}

    depot.publier(V3);
    depot.recues.lock().unwrap().clear();
    depot.retenir.store(true, Ordering::SeqCst);
    let en_attente = std::thread::scope(|s| {
        let premier = s.spawn(|| a.b.cmd(&a.admin, "scripts_maj_installer", json!({ "versionLot": V3 })));
        attendre_que("téléchargement commencé", || depot.recues.lock().unwrap().len() >= 2);
        for (nom, args) in [("scripts_maj_installer", json!({ "versionLot": V3 })), ("scripts_maj_image", json!({}))] {
            let r = a.b.cmd(&a.admin, nom, args);
            assert!(r.statut == 409 && r.texte().contains("déjà en cours"), "{} {}", r.statut, r.texte());
        }
        // Pendant ce temps, l'ancien lot sert toujours.
        assert_eq!(a.maj()["versionInstallee"], V2);
        depot.retenir.store(false, Ordering::SeqCst);
        premier.join().unwrap()
    });
    assert_eq!(en_attente.statut, 200, "{}", en_attente.texte());
    assert_eq!(a.maj()["versionInstallee"], V3);
    assert!(ancien.is_dir(), "le script en cours garde ses fichiers");
    std::fs::write(a.b.chemin("bd/continuer"), "").unwrap();
    let f = a.terminer(run);
    assert!(f.journal.contains(&tout_en(V2)), "{}", f.journal);
    attendre_que("ancien lot effacé", || !ancien.exists());
    assert_eq!(a.cle(CLE), tout_en(V3));
}
