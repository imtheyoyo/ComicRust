//! Tests du module `scripts_maj` : manifeste du dépôt, chemins, classement et installation avec
//! un faux serveur HTTP local (comme `tests_maj.rs`).

use super::*;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;

/// Version minimale écrite à la première génération du manifeste.
const VERSION_MIN_INITIALE: &str = "1.0.5";
/// Commande de régénération rappelée par le test de conformité.
const COMMANDE_REGENERER: &str = "cargo test -p comicrust-tauri --lib regenerer_manifeste_scripts -- --ignored";

fn dossier_exemples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts-exemples")
}

/// Le manifeste du dépôt correspond exactement aux fichiers de `scripts-exemples/` ; sa version
/// minimale ne dépasse pas la version de l'application construite avec lui.
#[test]
fn manifeste_du_depot_conforme_aux_fichiers() {
    let dossier = dossier_exemples();
    let octets = std::fs::read(dossier.join(FICHIER_MANIFESTE))
        .unwrap_or_else(|e| panic!("scripts-exemples/manifeste.json absent ({e}) : lancer `{COMMANDE_REGENERER}`"));
    let publie = Manifeste::analyser(&octets).expect("manifeste du dépôt invalide");
    let reel = Manifeste::depuis_dossier(&dossier, &publie.version, &publie.version_minimale_application).unwrap();
    if reel.fichiers != publie.fichiers {
        let attendus: BTreeSet<_> = reel.fichiers.iter().map(|f| (&f.chemin, &f.sha256, f.taille)).collect();
        let notes: BTreeSet<_> = publie.fichiers.iter().map(|f| (&f.chemin, &f.sha256, f.taille)).collect();
        let diff: Vec<String> = attendus.symmetric_difference(&notes).map(|(c, _, _)| c.to_string()).collect();
        panic!(
            "scripts-exemples/manifeste.json ne correspond plus aux fichiers (différences : {}). \
             Le régénérer avec : {COMMANDE_REGENERER}",
            diff.join(", ")
        );
    }
    assert!(octets == publie.en_json().as_bytes(), "manifeste mal formaté : lancer `{COMMANDE_REGENERER}`");
    assert!(
        maj::parse_version(&publie.version_minimale_application) <= maj::parse_version(maj::VERSION_ACTUELLE),
        "versionMinimaleApplication plus récente que la version de l'application"
    );
    assert!(!publie.fichiers.is_empty());
}

/// Régénère `scripts-exemples/manifeste.json` : liste des fichiers ; si elle change, la version du
/// lot devient la date du jour (`AAAA.MM.JJ`, puis `.1`, `.2`… le même jour). La version minimale
/// de l'application est gardée (la modifier à la main si un script demande une nouveauté de
/// l'application).
#[test]
#[ignore = "réécrit scripts-exemples/manifeste.json (à lancer à la main)"]
fn regenerer_manifeste_scripts() {
    let dossier = dossier_exemples();
    let chemin = dossier.join(FICHIER_MANIFESTE);
    let ancien = std::fs::read(&chemin).ok().and_then(|o| Manifeste::analyser(&o).ok());
    let min = ancien.as_ref().map_or(VERSION_MIN_INITIALE.to_string(), |m| m.version_minimale_application.clone());
    let mut nouveau = Manifeste::depuis_dossier(&dossier, "", &min).unwrap();
    nouveau.version = match &ancien {
        Some(a) if a.fichiers == nouveau.fichiers => a.version.clone(),
        _ => {
            let jour = chrono::Local::now().format("%Y.%m.%d").to_string();
            match &ancien {
                Some(a) if a.version == jour || a.version.starts_with(&format!("{jour}.")) => {
                    let n =
                        a.version.strip_prefix(&format!("{jour}.")).and_then(|n| n.parse::<u32>().ok()).unwrap_or(0);
                    format!("{jour}.{}", n + 1)
                }
                _ => jour,
            }
        }
    };
    std::fs::write(&chemin, nouveau.en_json()).unwrap();
    println!("manifeste écrit : version {}, {} fichiers", nouveau.version, nouveau.fichiers.len());
}

#[test]
fn chemins_du_manifeste() {
    for ok in ["exemples/a.py", "exemples/bd2/motifs.json", "README.md", "lib/LISEZMOI.txt", "a b/c-d_e.f"] {
        assert!(verifier_chemin(ok).is_ok(), "{ok}");
    }
    for ko in [
        "",
        "../x",
        "a/../x",
        "./a",
        "/etc/passwd",
        "C:/Windows/x",
        "a\\b",
        "a//b",
        "a/",
        "CON",
        "exemples/nul.txt",
        "com1.py",
        "a./b",
        "a /b",
        "x/__pycache__/y.pyc",
        "manifeste.json",
        "a\u{7}b",
        "a?b",
        "1/2/3/4/5/6/7/8/9",
    ] {
        assert!(verifier_chemin(ko).is_err(), "{ko:?} accepté");
    }
    assert!(verifier_chemin(&"a".repeat(300)).is_err());
}

#[test]
fn versions_du_lot_et_adresses() {
    assert_eq!(comparer_versions_lot("2026.11.29", "2026.11.29"), Ordering::Equal);
    assert_eq!(comparer_versions_lot("2026.11.29", "2026.11.29.1"), Ordering::Less);
    assert_eq!(comparer_versions_lot("2026.12.01", "2026.11.29.3"), Ordering::Greater);
    assert_eq!(comparer_versions_lot("2026.11.29.0", "2026.11.29"), Ordering::Equal);
    assert!(version_lot_valide("2026.11.29") && version_lot_valide("2026.11.29.2"));
    assert!(!version_lot_valide("") && !version_lot_valide("v1") && !version_lot_valide("1..2"));
    assert_eq!(url_fichier("https://h/s/", "exemples/a b.py"), "https://h/s/exemples/a%20b.py");
    assert_eq!(url_fichier("https://h/s", "é.py"), "https://h/s/%C3%A9.py");
    assert!(url_base_valide(URL_BASE));
    assert!(url_base_valide("http://127.0.0.1:8000/scripts-exemples/"));
    assert!(
        !url_base_valide("http://exemple.org/s/") && !url_base_valide("file:///c:/x") && !url_base_valide("ftp://x/")
    );
}

#[test]
fn manifeste_refuse_les_valeurs_douteuses() {
    let m = |fichiers: serde_json::Value| {
        serde_json::json!({"format": 1, "version": "2026.11.29", "versionMinimaleApplication": "1.0.6", "fichiers": fichiers})
            .to_string()
    };
    let h = "0".repeat(64);
    let bon = m(serde_json::json!([{"chemin": "a.py", "sha256": h, "taille": 1}]));
    assert!(Manifeste::analyser(bon.as_bytes()).is_ok());
    for mauvais in [
        m(serde_json::json!([{"chemin": "../a.py", "sha256": h, "taille": 1}])),
        m(serde_json::json!([{"chemin": "/a.py", "sha256": h, "taille": 1}])),
        m(serde_json::json!([{"chemin": "a.py", "sha256": "ABC", "taille": 1}])),
        m(
            serde_json::json!([{"chemin": "a.py", "sha256": h, "taille": 1}, {"chemin": "A.PY", "sha256": h, "taille": 1}]),
        ),
        m(serde_json::json!([{"chemin": "a", "sha256": h, "taille": 1}, {"chemin": "a/b", "sha256": h, "taille": 1}])),
        m(serde_json::json!([{"chemin": "a.py", "sha256": h, "taille": 1u64 << 40}])),
        r#"{"format": 2, "version": "1", "versionMinimaleApplication": "1.0.6", "fichiers": []}"#.to_string(),
        r#"{"format": 1, "version": "x", "versionMinimaleApplication": "1.0.6", "fichiers": []}"#.to_string(),
        "pas du json".to_string(),
    ] {
        assert!(Manifeste::analyser(mauvais.as_bytes()).is_err(), "{mauvais}");
    }
}

// ─────────────────────────────── Faux serveur ───────────────────────────────

/// Lot publié : fichiers servis sous `/s/` ; `faux` : fichiers servis avec un autre contenu que
/// celui annoncé dans le manifeste.
#[derive(Clone, Default)]
struct Lot {
    version: String,
    min: String,
    fichiers: BTreeMap<String, Vec<u8>>,
    faux: BTreeMap<String, Vec<u8>>,
    /// Manifeste servi tel quel (chemins malveillants…).
    manifeste_brut: Option<String>,
    /// Chemins servis avec un code HTTP d'erreur (404, 503…) au lieu de leur contenu.
    statuts: BTreeMap<String, u16>,
}

impl Lot {
    fn nouveau(version: &str, fichiers: &[(&str, &[u8])]) -> Self {
        Lot {
            version: version.into(),
            min: "1.0.6".into(),
            fichiers: fichiers.iter().map(|(c, o)| (c.to_string(), o.to_vec())).collect(),
            ..Default::default()
        }
    }

    fn manifeste(&self) -> Manifeste {
        Manifeste {
            format: FORMAT_MANIFESTE,
            version: self.version.clone(),
            version_minimale_application: self.min.clone(),
            fichiers: self
                .fichiers
                .iter()
                .map(|(c, o)| FichierManifeste { chemin: c.clone(), sha256: hex(o), taille: o.len() as u64 })
                .collect(),
        }
    }

    fn json(&self) -> String {
        self.manifeste_brut.clone().unwrap_or_else(|| self.manifeste().en_json())
    }
}

/// Serveur HTTP minimal (une connexion à la fois). Renvoie l'adresse de base `http://127.0.0.1:<port>/s/`.
fn serveur(lot: Lot) -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for flux in l.incoming() {
            let Ok(mut flux) = flux else { continue };
            let mut req = Vec::new();
            let mut buf = [0u8; 4096];
            while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                match flux.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => req.extend_from_slice(&buf[..n]),
                }
            }
            let texte = String::from_utf8_lossy(&req);
            let chemin = texte.split_whitespace().nth(1).unwrap_or("/").to_string();
            let rel = chemin.strip_prefix("/s/").map(|c| c.replace("%20", " "));
            let corps = rel.as_ref().and_then(|c| {
                if c == FICHIER_MANIFESTE {
                    Some(lot.json().into_bytes())
                } else {
                    lot.faux.get(c).or_else(|| lot.fichiers.get(c)).cloned()
                }
            });
            let (statut, corps) = match (rel.as_ref().and_then(|c| lot.statuts.get(c)), corps) {
                (Some(code), _) => (*code, b"erreur".to_vec()),
                (None, Some(c)) => (200, c),
                (None, None) => (404, b"absent".to_vec()),
            };
            let tete = format!("HTTP/1.1 {statut} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", corps.len());
            let _ = flux.write_all(tete.as_bytes());
            let _ = flux.write_all(&corps);
        }
    });
    format!("http://127.0.0.1:{port}/s/")
}

/// Installation portable : `scripts\` avec les fichiers du `lot` livré (et son manifeste local),
/// `data\` vide.
fn installation(racine: &Path, livre: &Lot) -> PathBuf {
    let app = racine.join("app");
    let scripts = app.join("scripts");
    std::fs::create_dir_all(app.join("data")).unwrap();
    for (c, o) in &livre.fichiers {
        let p = scripts.join(c);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, o).unwrap();
    }
    std::fs::write(scripts.join(FICHIER_MANIFESTE), livre.manifeste().en_json()).unwrap();
    app
}

/// Contenu de tous les fichiers sous `dir` (chemins relatifs).
fn instantane(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn aller(racine: &Path, d: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                aller(racine, &p, out);
            } else {
                out.insert(maj::texte_rel(p.strip_prefix(racine).unwrap()), std::fs::read(&p).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    aller(dir, dir, &mut out);
    out
}

fn service(app: &Path, base: &str) -> MajScripts {
    MajScripts::nouveau(app.to_path_buf()).avec_url(base).avec_version("1.0.6")
}

fn etats(v: &VerifScripts) -> Vec<(String, EtatFichier, bool)> {
    v.changements.iter().map(|c| (c.chemin.clone(), c.etat, c.coche)).collect()
}

fn lire(app: &Path, c: &str) -> Vec<u8> {
    std::fs::read(app.join("scripts").join(c)).unwrap()
}

const V1: &[(&str, &[u8])] = &[
    ("README.md", b"lisez 1"),
    ("exemples/a.py", b"a 1"),
    ("exemples/b.py", b"b 1"),
    ("exemples/c.py", b"c 1"),
    ("exemples/vieux.py", b"vieux 1"),
];

/// Lot v2 : a et b changent, c identique, vieux retiré, d nouveau (dans un nouveau dossier).
fn lot_v2() -> Lot {
    Lot::nouveau(
        "2026.12.01",
        &[
            ("README.md", b"lisez 1"),
            ("exemples/a.py", b"a 2"),
            ("exemples/b.py", b"b 2"),
            ("exemples/c.py", b"c 1"),
            ("exemples/neuf/d.py", b"d 2"),
        ],
    )
}

#[test]
fn deja_a_jour() {
    let tmp = tempfile::tempdir().unwrap();
    let lot = Lot::nouveau("2026.11.29", V1);
    let app = installation(tmp.path(), &lot);
    let v = service(&app, &serveur(lot)).verifier().unwrap();
    assert!(v.changements.is_empty(), "{:?}", v.changements);
    assert_eq!((v.a_jour, v.disponibles, v.lot_plus_ancien, v.scripts_a_jour), (5, 0, false, true));
    assert_eq!(v.version_lot_installee.as_deref(), Some("2026.11.29"));
}

/// Classement complet puis installation des fichiers cochés par défaut : le fichier modifié est
/// gardé, le retiré signalé et jamais supprimé ; puis le fichier modifié coché est sauvegardé et
/// remplacé.
#[test]
fn classement_puis_installation() {
    let tmp = tempfile::tempdir().unwrap();
    let app = installation(tmp.path(), &Lot::nouveau("2026.11.29", V1));
    // L'utilisateur modifie b.py et ajoute son propre script.
    std::fs::write(app.join("scripts/exemples/b.py"), b"b perso").unwrap();
    std::fs::write(app.join("scripts/perso.py"), b"perso").unwrap();
    let ms = service(&app, &serveur(lot_v2()));
    let v = ms.verifier().unwrap();
    assert_eq!(
        etats(&v),
        [
            ("exemples/a.py".to_string(), EtatFichier::MiseAJour, true),
            ("exemples/neuf/d.py".to_string(), EtatFichier::Nouveau, true),
            ("exemples/b.py".to_string(), EtatFichier::Modifie, false),
            ("exemples/vieux.py".to_string(), EtatFichier::Retire, false),
        ]
    );
    assert_eq!((v.a_jour, v.disponibles, v.version_lot.as_str()), (2, 2, "2026.12.01"));
    assert!(!v.scripts_a_jour);
    // b.py modifié : la version publiée (b 2) diffère de la livrée (b 1) ; vieux.py : signalé seulement.
    let nouv: Vec<bool> = v.changements.iter().map(|c| c.nouvelle_version).collect();
    assert_eq!(nouv, [true, true, true, false]);

    // Installation des fichiers cochés par défaut.
    let coches: Vec<String> = v.changements.iter().filter(|c| c.coche).map(|c| c.chemin.clone()).collect();
    let b = ms.installer(&coches).unwrap();
    assert_eq!(b.installes, ["exemples/a.py", "exemples/neuf/d.py"]);
    assert!(b.sauvegardes.is_empty() && b.dossier_sauvegarde.is_none());
    assert_eq!(lire(&app, "exemples/a.py"), b"a 2");
    assert_eq!(lire(&app, "exemples/neuf/d.py"), b"d 2");
    assert_eq!(lire(&app, "exemples/b.py"), b"b perso");
    assert_eq!(lire(&app, "exemples/vieux.py"), b"vieux 1");
    assert_eq!(lire(&app, "perso.py"), b"perso");
    assert_eq!(lire(&app, FICHIER_MANIFESTE), lot_v2().manifeste().en_json().as_bytes());
    assert!(!app.join("data").join(DOSSIER_TRAVAIL).exists());
    let suivi = maj::lire_manifeste(&app).unwrap();
    assert_eq!(suivi.get("scripts/exemples/a.py").unwrap().0, hex(b"a 2"));
    assert!(suivi.contains_key("scripts/manifeste.json"));

    // Nouvelle vérification : seuls le modifié et le retiré restent.
    let v = ms.verifier().unwrap();
    assert_eq!(
        etats(&v),
        [
            ("exemples/b.py".to_string(), EtatFichier::Modifie, false),
            ("exemples/vieux.py".to_string(), EtatFichier::Retire, false),
        ]
    );
    // b.py a encore une nouvelle version publiée : pas « à jour ».
    assert!(!v.scripts_a_jour);
    // Un fichier retiré ne s'installe jamais (et n'est pas supprimé).
    assert!(ms.installer(&["exemples/vieux.py".into()]).unwrap_err().contains("retiré"));
    assert!(ms.installer(&["exemples/inconnu.py".into()]).unwrap_err().contains("ne fait pas partie"));

    // Le modifié coché : sauvegardé puis remplacé.
    let b = ms.installer(&["exemples/b.py".into()]).unwrap();
    assert_eq!(
        (b.installes.as_slice(), b.sauvegardes.as_slice()),
        (&["exemples/b.py".to_string()][..], &["exemples/b.py".to_string()][..])
    );
    assert_eq!(lire(&app, "exemples/b.py"), b"b 2");
    let dossier = PathBuf::from(b.dossier_sauvegarde.unwrap());
    assert!(dossier.starts_with(app.join("data").join("sauvegardes").join("scripts")));
    assert_eq!(std::fs::read(dossier.join("exemples/b.py")).unwrap(), b"b perso");
    let v = ms.verifier().unwrap();
    assert_eq!(etats(&v), [("exemples/vieux.py".to_string(), EtatFichier::Retire, false)]);
    // Seul un fichier retiré du lot reste signalé : les scripts sont à jour.
    assert!(v.scripts_a_jour);
}

/// Exemple modifié (ou supprimé) par l'utilisateur alors que la version publiée est celle livrée :
/// signalé (on peut le remettre d'origine) mais rien de nouveau, les scripts sont « à jour ».
#[test]
fn modifie_sans_nouvelle_version_reste_a_jour() {
    let tmp = tempfile::tempdir().unwrap();
    let lot = Lot::nouveau("2026.11.29", V1);
    let app = installation(tmp.path(), &lot);
    maj::assurer_manifeste_scripts(&app);
    std::fs::write(app.join("scripts/exemples/b.py"), b"b perso").unwrap();
    std::fs::remove_file(app.join("scripts/exemples/c.py")).unwrap();
    let v = service(&app, &serveur(lot)).verifier().unwrap();
    assert_eq!(
        etats(&v),
        [
            ("exemples/b.py".to_string(), EtatFichier::Modifie, false),
            ("exemples/c.py".to_string(), EtatFichier::Supprime, false),
        ]
    );
    assert!(v.changements.iter().all(|c| !c.nouvelle_version));
    assert!(v.scripts_a_jour && v.disponibles == 0);
}

/// Premier usage d'une installation 1.0.5 (sans manifeste local ni suivi) : les fichiers
/// présents inconnus sont « modifiés » (jamais remplacés sans accord) ; avec le suivi relevé au
/// démarrage (`assurer_manifeste_scripts`), ils sont mis à jour normalement.
#[test]
fn premier_usage_sans_manifeste_local() {
    let tmp = tempfile::tempdir().unwrap();
    let app = installation(tmp.path(), &Lot::nouveau("2026.11.29", V1));
    std::fs::remove_file(app.join("scripts").join(FICHIER_MANIFESTE)).unwrap();
    let base = serveur(lot_v2());
    let v = service(&app, &base).verifier().unwrap();
    assert!(v.version_lot_installee.is_none());
    assert!(etats(&v).iter().any(|(c, e, _)| c == "exemples/a.py" && *e == EtatFichier::Modifie));
    maj::assurer_manifeste_scripts(&app);
    let v = service(&app, &base).verifier().unwrap();
    assert!(etats(&v).contains(&("exemples/a.py".into(), EtatFichier::MiseAJour, true)));
}

/// Relevé du premier lancement avec le manifeste local : un exemple déjà modifié n'est pas noté
/// comme livré.
#[test]
fn releve_initial_depuis_le_manifeste_local() {
    let tmp = tempfile::tempdir().unwrap();
    let app = installation(tmp.path(), &Lot::nouveau("2026.11.29", V1));
    std::fs::write(app.join("scripts/exemples/b.py"), b"b perso").unwrap();
    maj::assurer_manifeste_scripts(&app);
    let suivi = maj::lire_manifeste(&app).unwrap();
    assert!(suivi.contains_key("scripts/exemples/a.py") && suivi.contains_key("scripts/manifeste.json"));
    assert!(!suivi.contains_key("scripts/exemples/b.py"));
}

/// Fichier livré puis supprimé par l'utilisateur : proposé décoché, réinstallé s'il est coché.
#[test]
fn fichier_supprime_par_l_utilisateur() {
    let tmp = tempfile::tempdir().unwrap();
    let app = installation(tmp.path(), &Lot::nouveau("2026.11.29", V1));
    maj::assurer_manifeste_scripts(&app);
    std::fs::remove_file(app.join("scripts/exemples/a.py")).unwrap();
    let ms = service(&app, &serveur(lot_v2()));
    let v = ms.verifier().unwrap();
    assert!(etats(&v).contains(&("exemples/a.py".into(), EtatFichier::Supprime, false)));
    ms.installer(&["exemples/a.py".into()]).unwrap();
    assert_eq!(lire(&app, "exemples/a.py"), b"a 2");
}

/// Empreinte téléchargée fausse : rien n'est modifié (ni `scripts\`, ni le suivi, ni de dossier
/// de travail laissé).
#[test]
fn empreinte_fausse_ne_modifie_rien() {
    let tmp = tempfile::tempdir().unwrap();
    let app = installation(tmp.path(), &Lot::nouveau("2026.11.29", V1));
    maj::assurer_manifeste_scripts(&app);
    std::fs::write(app.join("scripts/exemples/b.py"), b"b perso").unwrap();
    let avant = instantane(&app);
    let mut lot = lot_v2();
    lot.faux.insert("exemples/neuf/d.py".into(), b"d 9".to_vec());
    let ms = service(&app, &serveur(lot));
    let tout = ["exemples/a.py", "exemples/b.py", "exemples/neuf/d.py"].map(String::from);
    let e = ms.installer(&tout).unwrap_err();
    assert!(e.contains("ne correspond pas au manifeste publié") && e.contains("empreinte"), "{e}");
    assert!(e.contains("réessaie dans quelques minutes") && e.contains("Rien n'a été modifié"), "{e}");
    assert_eq!(instantane(&app), avant);
}

/// Juste après une publication, le cache de GitHub peut servir un fichier d'une autre version que
/// le manifeste (plus gros ou plus petit qu'annoncé) : refus, message « réessaie dans quelques
/// minutes », rien n'est modifié.
#[test]
fn taille_differente_cache_de_publication() {
    for contenu in [&b"d 2 avec beaucoup plus de texte"[..], &b"d"[..]] {
        let tmp = tempfile::tempdir().unwrap();
        let app = installation(tmp.path(), &Lot::nouveau("2026.11.29", V1));
        maj::assurer_manifeste_scripts(&app);
        let avant = instantane(&app);
        let mut lot = lot_v2();
        lot.faux.insert("exemples/neuf/d.py".into(), contenu.to_vec());
        let e = service(&app, &serveur(lot)).installer(&["exemples/neuf/d.py".into()]).unwrap_err();
        assert!(e.starts_with("« exemples/neuf/d.py » : le fichier téléchargé ne correspond pas"), "{e}");
        assert!(e.contains("taille différente") && e.contains("réessaie dans quelques minutes"), "{e}");
        assert!(e.contains("Rien n'a été modifié") && !e.contains("plus gros que prévu"), "{e}");
        assert_eq!(instantane(&app), avant);
    }
}

/// Manifeste absent (404) ou erreur du serveur : messages en français, sans « http status ».
#[test]
fn manifeste_introuvable_ou_erreur_serveur() {
    let tmp = tempfile::tempdir().unwrap();
    let app = installation(tmp.path(), &Lot::nouveau("2026.11.29", V1));
    for (code, attendu) in [
        (404, "Aucun lot de scripts publié à cette adresse (manifeste introuvable"),
        (503, "GitHub a répondu une erreur (code 503)"),
    ] {
        let mut lot = lot_v2();
        lot.statuts.insert(FICHIER_MANIFESTE.into(), code);
        let ms = service(&app, &serveur(lot));
        for e in [ms.verifier().unwrap_err(), ms.installer(&["exemples/a.py".into()]).unwrap_err()] {
            assert!(e.starts_with(attendu), "{e}");
            assert!(!e.contains("http status"), "{e}");
        }
    }
}

/// Manifeste publié avec un chemin malveillant : refusé en entier, rien n'est écrit.
#[test]
fn chemin_malveillant_refuse() {
    for chemin in ["../evil.py", "/etc/evil.py", "C:/evil.py", "exemples/../../evil.py", "exemples\\..\\evil.py"] {
        let tmp = tempfile::tempdir().unwrap();
        let app = installation(tmp.path(), &Lot::nouveau("2026.11.29", V1));
        let avant = instantane(tmp.path());
        let mut lot = lot_v2();
        let mut m = lot.manifeste();
        m.fichiers.push(FichierManifeste { chemin: chemin.into(), sha256: hex(b"x"), taille: 1 });
        lot.manifeste_brut = Some(m.en_json());
        let ms = service(&app, &serveur(lot));
        assert!(ms.verifier().unwrap_err().contains("chemin refusé"), "{chemin}");
        assert!(ms.installer(&[chemin.to_string()]).unwrap_err().contains("chemin refusé"));
        assert_eq!(instantane(tmp.path()), avant);
    }
}

#[test]
fn version_minimale_non_atteinte() {
    let tmp = tempfile::tempdir().unwrap();
    let app = installation(tmp.path(), &Lot::nouveau("2026.11.29", V1));
    let mut lot = lot_v2();
    lot.min = "9.0.0".into();
    let ms = service(&app, &serveur(lot));
    let e = ms.verifier().unwrap_err();
    assert!(e.contains("9.0.0") && e.contains("1.0.6"), "{e}");
    let avant = instantane(&app);
    assert!(ms.installer(&["exemples/a.py".into()]).unwrap_err().contains("9.0.0"));
    assert_eq!(instantane(&app), avant);
}

/// Lot publié plus ancien que le lot installé (release publiée avant l'avancée de `main`) :
/// rien n'est proposé ni installé.
#[test]
fn lot_publie_plus_ancien() {
    let tmp = tempfile::tempdir().unwrap();
    let app = installation(tmp.path(), &lot_v2());
    let ms = service(&app, &serveur(Lot::nouveau("2026.11.29", V1)));
    let v = ms.verifier().unwrap();
    assert!(v.lot_plus_ancien && v.changements.is_empty());
    assert!(ms.installer(&["exemples/a.py".into()]).unwrap_err().contains("plus récents"));
    assert_eq!(lire(&app, "exemples/a.py"), b"a 2");
}

#[test]
fn serveur_injoignable() {
    let tmp = tempfile::tempdir().unwrap();
    let app = installation(tmp.path(), &Lot::nouveau("2026.11.29", V1));
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let ms = service(&app, &format!("http://127.0.0.1:{port}/s/"));
    for e in [ms.verifier().unwrap_err(), ms.installer(&["exemples/a.py".into()]).unwrap_err()] {
        assert!(e.starts_with("GitHub injoignable : vérifie la connexion ("), "{e}");
    }
    // Adresse non HTTPS refusée avant toute connexion.
    let ms = service(&app, "http://exemple.invalid/s/");
    assert!(ms.verifier().unwrap_err().contains("HTTPS"));
    // Fichier annoncé mais absent du serveur (404) : rien n'est modifié.
    let mut lot = lot_v2();
    lot.fichiers.remove("exemples/neuf/d.py");
    lot.manifeste_brut = Some(lot_v2().manifeste().en_json());
    let avant = instantane(&app);
    let e = service(&app, &serveur(lot)).installer(&["exemples/neuf/d.py".into()]).unwrap_err();
    assert!(e.contains("introuvable sur GitHub (code 404)") && e.contains("réessaie dans quelques minutes"), "{e}");
    assert!(e.contains("Rien n'a été modifié") && !e.contains("http status"), "{e}");
    assert_eq!(instantane(&app), avant);
}

/// Échec au milieu du remplacement : ce qui a déjà été posé est défait (anciens fichiers remis,
/// fichiers et dossiers créés retirés).
#[test]
fn remplacement_tout_ou_rien() {
    let tmp = tempfile::tempdir().unwrap();
    let scripts = tmp.path().join("scripts");
    let prep = tmp.path().join("prep");
    let anciens = tmp.path().join("anciens");
    std::fs::create_dir_all(scripts.join("exemples")).unwrap();
    std::fs::write(scripts.join("exemples/a.py"), b"a 1").unwrap();
    std::fs::create_dir_all(prep.join("exemples/neuf")).unwrap();
    std::fs::write(prep.join("exemples/a.py"), b"a 2").unwrap();
    std::fs::write(prep.join("exemples/neuf/d.py"), b"d 2").unwrap();
    // Troisième fichier absent de la préparation : échec après deux poses.
    let chemins = ["exemples/a.py", "exemples/neuf/d.py", "exemples/z.py"].map(String::from);
    let e = remplacer(&scripts, &prep, &anciens, &chemins).unwrap_err();
    assert!(e.contains("rien n'a été modifié"), "{e}");
    assert_eq!(instantane(&scripts), BTreeMap::from([("exemples/a.py".to_string(), b"a 1".to_vec())]));
    assert!(!scripts.join("exemples/neuf").exists());
}

/// Lien symbolique dans `scripts\` : jamais suivi.
#[cfg(unix)]
#[test]
fn lien_symbolique_refuse() {
    let tmp = tempfile::tempdir().unwrap();
    let app = installation(tmp.path(), &Lot::nouveau("2026.11.29", V1));
    maj::assurer_manifeste_scripts(&app);
    let ailleurs = tmp.path().join("ailleurs");
    std::fs::create_dir_all(&ailleurs).unwrap();
    std::os::unix::fs::symlink(&ailleurs, app.join("scripts/exemples/neuf")).unwrap();
    let ms = service(&app, &serveur(lot_v2()));
    let e = ms.installer(&["exemples/neuf/d.py".into()]).unwrap_err();
    assert!(e.contains("lien"), "{e}");
    assert!(std::fs::read_dir(&ailleurs).unwrap().next().is_none());
}

/// Une copie restée d'une installation interrompue bloque la suivante (jamais effacée).
#[test]
fn copies_restees_jamais_effacees() {
    let tmp = tempfile::tempdir().unwrap();
    let app = installation(tmp.path(), &Lot::nouveau("2026.11.29", V1));
    let reste = app.join("data").join(DOSSIER_TRAVAIL).join("anciens/exemples/a.py");
    std::fs::create_dir_all(reste.parent().unwrap()).unwrap();
    std::fs::write(&reste, b"seule copie").unwrap();
    let e = service(&app, &serveur(lot_v2())).installer(&["exemples/a.py".into()]).unwrap_err();
    assert!(e.contains("interrompue"), "{e}");
    assert_eq!(std::fs::read(&reste).unwrap(), b"seule copie");
}

/// Contrat JSON (camelCase).
#[test]
fn contrat_json() {
    let v = VerifScripts {
        version_lot: "2026.12.01".into(),
        version_lot_installee: None,
        version_minimale: "1.0.6".into(),
        version_application: "1.0.6".into(),
        lot_plus_ancien: false,
        a_jour: 1,
        disponibles: 1,
        scripts_a_jour: false,
        changements: vec![ChangementScript {
            chemin: "a.py".into(),
            etat: EtatFichier::MiseAJour,
            taille: 3,
            coche: true,
            nouvelle_version: true,
        }],
    };
    assert_eq!(
        serde_json::to_value(&v).unwrap(),
        serde_json::json!({"versionLot": "2026.12.01", "versionLotInstallee": null, "versionMinimale": "1.0.6",
            "versionApplication": "1.0.6", "lotPlusAncien": false, "aJour": 1, "disponibles": 1,
            "scriptsAJour": false,
            "changements": [{"chemin": "a.py", "etat": "miseAJour", "taille": 3, "coche": true, "nouvelleVersion": true}]})
    );
    let noms: Vec<_> =
        [EtatFichier::AJour, EtatFichier::Nouveau, EtatFichier::Modifie, EtatFichier::Supprime, EtatFichier::Retire]
            .iter()
            .map(|e| serde_json::to_value(e).unwrap())
            .collect();
    assert_eq!(noms, ["aJour", "nouveau", "modifie", "supprime", "retire"]);
}
