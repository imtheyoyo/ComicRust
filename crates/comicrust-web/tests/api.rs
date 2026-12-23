//! Tests d'intégration : un vrai serveur sur une adresse locale, interrogé en HTTP brut (pour
//! maîtriser `Host`, `Origin` et les flux). Données et mots de passe factices, dans un dossier
//! temporaire.

#![cfg(unix)]

use comicrust_web::config::{Config, Delais};
use comicrust_web::http::{self, Serveur};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const MDP: &str = "mot-de-passe-de-test";

struct Banc {
    dossier: tempfile::TempDir,
    adresse: SocketAddr,
    serveur: Arc<Serveur>,
    execution: tokio::runtime::Runtime,
}

struct Reponse {
    statut: u16,
    entetes: Vec<(String, String)>,
    corps: Vec<u8>,
}

impl Reponse {
    fn entete(&self, nom: &str) -> Option<&str> {
        self.entetes.iter().find(|(n, _)| n.eq_ignore_ascii_case(nom)).map(|(_, v)| v.as_str())
    }
    fn texte(&self) -> String {
        String::from_utf8_lossy(&self.corps).into_owned()
    }
    fn json(&self) -> Value {
        serde_json::from_slice(&self.corps).unwrap_or_else(|_| panic!("pas du JSON : {}", self.texte()))
    }
}

fn png(teinte: u8) -> Vec<u8> {
    let mut octets = Vec::new();
    image::RgbImage::from_pixel(40, 60, image::Rgb([teinte, 40, 90]))
        .write_to(&mut std::io::Cursor::new(&mut octets), image::ImageFormat::Png)
        .unwrap();
    octets
}

fn cbz(chemin: &Path) {
    let mut z = zip::ZipWriter::new(std::fs::File::create(chemin).unwrap());
    for i in 1..=3u8 {
        z.start_file(format!("p{i}.png"), zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(&png(i * 50)).unwrap();
    }
    z.finish().unwrap();
}

/// Envoie la requête et rend le flux, réponse non lue.
fn envoyer(adresse: SocketAddr, methode: &str, chemin: &str, entetes: &[(&str, &str)], corps: &[u8]) -> TcpStream {
    let mut t = TcpStream::connect(adresse).unwrap();
    t.set_read_timeout(Some(Duration::from_secs(40))).unwrap();
    let mut r = format!("{methode} {chemin} HTTP/1.1\r\nConnection: close\r\n");
    if !entetes.iter().any(|(n, _)| n.eq_ignore_ascii_case("host")) {
        r.push_str(&format!("Host: {adresse}\r\n"));
    }
    for (n, v) in entetes {
        r.push_str(&format!("{n}: {v}\r\n"));
    }
    r.push_str(&format!("Content-Length: {}\r\n\r\n", corps.len()));
    t.write_all(r.as_bytes()).unwrap();
    t.write_all(corps).unwrap();
    t
}

fn lire_entetes(l: &mut BufReader<TcpStream>) -> (u16, Vec<(String, String)>) {
    let mut ligne = String::new();
    l.read_line(&mut ligne).unwrap();
    let statut = ligne.split_whitespace().nth(1).unwrap().parse().unwrap();
    let mut entetes = Vec::new();
    loop {
        ligne.clear();
        l.read_line(&mut ligne).unwrap();
        let Some((n, v)) = ligne.trim_end().split_once(':') else { break };
        entetes.push((n.to_string(), v.trim().to_string()));
    }
    (statut, entetes)
}

fn dechunker(mut o: &[u8]) -> Vec<u8> {
    let mut sortie = Vec::new();
    while let Some(fin) = o.windows(2).position(|w| w == b"\r\n") {
        let n = usize::from_str_radix(std::str::from_utf8(&o[..fin]).unwrap().trim(), 16).unwrap();
        if n == 0 {
            break;
        }
        sortie.extend_from_slice(&o[fin + 2..fin + 2 + n]);
        o = &o[fin + 4 + n..];
    }
    sortie
}

impl Banc {
    fn nouveau() -> Banc {
        Self::avec(Delais::default())
    }

    fn avec(delais: Delais) -> Banc {
        let dossier = tempfile::tempdir().unwrap();
        let r = dossier.path().canonicalize().unwrap();
        for d in ["bd", "extraction", "dehors", "web"] {
            std::fs::create_dir(r.join(d)).unwrap();
        }
        cbz(&r.join("bd/Album 01.cbz"));
        cbz(&r.join("dehors/secret.cbz"));
        std::fs::write(r.join("web/index.html"), "<p>accueil ComicRust</p>").unwrap();
        let (adresse, serveur, execution) = Self::demarrer(&r, delais);
        Banc { dossier, adresse, serveur, execution }
    }

    fn demarrer(r: &Path, delais: Delais) -> (SocketAddr, Arc<Serveur>, tokio::runtime::Runtime) {
        let config = Config {
            data: r.join("data"),
            ecoute: String::new(),
            bibliotheques: vec![r.join("bd")],
            extraction: r.join("extraction"),
            url_publique: None,
            statique: r.join("web"),
            delais,
        };
        let serveur = Serveur::nouveau(config).unwrap();
        let execution = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        let prise = execution.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
        let adresse = prise.local_addr().unwrap();
        execution.spawn(http::servir(prise, http::routeur(serveur.clone()), delais, std::future::pending()));
        (adresse, serveur, execution)
    }

    /// Arrête le serveur puis en démarre un autre sur les mêmes données (les sessions sont perdues).
    fn relancer(self) -> Banc {
        let Banc { dossier, serveur, execution, .. } = self;
        serveur.fermer();
        execution.shutdown_timeout(Duration::from_secs(5));
        drop(serveur);
        let (adresse, serveur, execution) = Self::demarrer(&dossier.path().canonicalize().unwrap(), Delais::default());
        Banc { dossier, adresse, serveur, execution }
    }

    /// Dossier de profil du compte.
    fn profil(&self, identifiant: &str) -> PathBuf {
        let cle = self.serveur.magasin.utilisateur(identifiant).unwrap().profil;
        self.chemin(&format!("data/profils/{cle}")).into()
    }

    /// Crée un compte ordinaire et ouvre sa session.
    fn compte(&self, admin: &str, identifiant: &str) -> String {
        let args = json!({ "identifiant": identifiant, "motDePasse": MDP, "admin": false });
        self.ok(admin, "compte_creer", args);
        Self::cookie(&self.connexion(identifiant, MDP))
    }

    fn couverture(&self, cookie: &str, id: &str) -> Reponse {
        self.get(&format!("/api/couverture/{id}"), cookie)
    }

    fn chemin(&self, relatif: &str) -> String {
        self.dossier.path().canonicalize().unwrap().join(relatif).display().to_string()
    }

    fn requete(&self, methode: &str, chemin: &str, entetes: &[(&str, &str)], corps: &[u8]) -> Reponse {
        let t = envoyer(self.adresse, methode, chemin, entetes, corps);
        let mut l = BufReader::new(t);
        let (statut, entetes) = lire_entetes(&mut l);
        let mut corps = Vec::new();
        l.read_to_end(&mut corps).unwrap();
        let mut r = Reponse { statut, entetes, corps };
        if r.entete("transfer-encoding") == Some("chunked") {
            r.corps = dechunker(&r.corps);
        }
        r
    }

    fn get(&self, chemin: &str, cookie: &str) -> Reponse {
        self.requete("GET", chemin, &[("Cookie", cookie)], b"")
    }

    fn post(&self, chemin: &str, cookie: &str, corps: &Value) -> Reponse {
        let entetes = [("Cookie", cookie), ("Content-Type", "application/json"), ("X-ComicRust", "1")];
        self.requete("POST", chemin, &entetes, corps.to_string().as_bytes())
    }

    fn cmd(&self, cookie: &str, nom: &str, args: Value) -> Reponse {
        self.post(&format!("/api/cmd/{nom}"), cookie, &args)
    }

    /// Commande qui doit réussir.
    fn ok(&self, cookie: &str, nom: &str, args: Value) -> Value {
        let r = self.cmd(cookie, nom, args);
        assert_eq!(r.statut, 200, "{nom} : {}", r.texte());
        r.json()
    }

    fn statut(&self, cookie: &str, nom: &str, args: Value) -> u16 {
        self.cmd(cookie, nom, args).statut
    }

    fn cookie(r: &Reponse) -> String {
        r.entete("set-cookie").expect("cookie").split(';').next().unwrap().to_string()
    }

    fn premier(&self, identifiant: &str, mdp: &str) -> Reponse {
        let code = self.serveur.code_installation().unwrap_or_default();
        let corps = json!({ "identifiant": identifiant, "motDePasse": mdp, "codeInstallation": code });
        self.post("/api/premier-compte", "", &corps)
    }

    fn admin(&self) -> String {
        let r = self.premier("alice", MDP);
        assert_eq!(r.statut, 200, "{}", r.texte());
        Self::cookie(&r)
    }

    fn connexion(&self, id: &str, mdp: &str) -> Reponse {
        self.post("/api/connexion", "", &json!({ "identifiant": id, "motDePasse": mdp }))
    }

    /// Ouvre un flux d'événements déjà abonné.
    fn flux(&self, cookie: &str) -> BufReader<TcpStream> {
        let t = envoyer(self.adresse, "GET", "/api/evenements", &[("Cookie", cookie)], b"");
        let mut l = BufReader::new(t);
        let (statut, entetes) = lire_entetes(&mut l);
        assert_eq!(statut, 200);
        assert!(entetes.iter().any(|(n, v)| n == "x-accel-buffering" && v == "no"));
        attendre(&mut l, ": ping");
        l
    }

    /// Configure la bibliothèque du compte, analyse et rend l'identifiant du livre.
    fn bibliotheque(&self, c: &str) -> String {
        self.ok(c, "configurer_premier_demarrage", json!({ "choix": { "mode": "autonome" } }));
        self.ok(c, "ajouter_dossier", json!({ "chemin": self.chemin("bd") }));
        let mut flux = self.flux(c);
        self.ok(c, "lancer_scan", json!({}));
        attendre(&mut flux, "event: scan-termine");
        let requete = json!({ "tri": "serie", "sensTri": "asc", "debut": 0, "nombre": 10 });
        let page = self.ok(c, "lister_livres", json!({ "requete": requete }));
        let livre = &page["livres"][0];
        assert!(livre["urlCouverture"].as_str().unwrap().starts_with("/api/couverture/"), "{livre}");
        livre["id"].as_str().unwrap().to_string()
    }
}

/// Lit le flux jusqu'à une ligne contenant `motif` (faux : fin du flux).
fn chercher(l: &mut BufReader<TcpStream>, motif: &str) -> bool {
    let debut = Instant::now();
    let mut ligne = String::new();
    while debut.elapsed() < Duration::from_secs(40) {
        ligne.clear();
        match l.read_line(&mut ligne) {
            Ok(0) | Err(_) => return false,
            Ok(_) if ligne.contains(motif) => return true,
            Ok(_) => {}
        }
    }
    false
}

fn attendre(l: &mut BufReader<TcpStream>, motif: &str) {
    assert!(chercher(l, motif), "« {motif} » jamais reçu");
}

#[test]
fn rien_sans_session() {
    let b = Banc::nouveau();
    assert_eq!(b.get("/sante", "").texte(), "ok");
    assert_eq!(b.get("/api/etat-initial", "").json()["configure"], json!(false));
    assert!(b.get("/", "").texte().contains("accueil ComicRust"));
    assert!(b.get("/une/page/du/front", "").texte().contains("accueil ComicRust"));
    assert_eq!(b.get("/api/inconnu", "").statut, 404);
    for chemin in ["/api/session", "/api/evenements", "/api/couverture/x", "/api/page/x/0"] {
        assert_eq!(b.get(chemin, "").statut, 401, "{chemin}");
        assert_eq!(b.get(chemin, "comicrust_session=invente").statut, 401, "{chemin}");
    }
    for nom in ["lister_livres", "capacites", "lister_repertoire", "comptes_lister", "jeton_creer", "inconnue"] {
        assert_eq!(b.statut("", nom, json!({})), 401, "{nom}");
    }
    // Les fichiers statiques ne sortent pas de leur dossier.
    for chemin in ["/../dehors/secret.cbz", "/%2e%2e/dehors/secret.cbz", "/..%2fdehors%2fsecret.cbz"] {
        let r = b.get(chemin, "");
        assert!(!r.corps.starts_with(b"PK"), "{chemin} : {}", r.statut);
    }
}

#[test]
fn comptes_cookie_et_limitation_des_essais() {
    let b = Banc::nouveau();
    assert_eq!(b.premier("alice", "court").statut, 400);
    assert_eq!(b.premier("../../x", MDP).statut, 400);
    let r = b.premier("Alice", MDP);
    assert_eq!(r.json(), json!({ "utilisateur": { "identifiant": "alice", "admin": true } }));
    let brut = r.entete("set-cookie").unwrap();
    assert!(brut.contains("HttpOnly") && brut.contains("SameSite=Strict") && brut.contains("Path=/"), "{brut}");
    assert!(!brut.contains("Secure"), "{brut}");
    assert_eq!(b.premier("bob", MDP).statut, 409);
    // Ni mot de passe en clair ni jeton de session sur le disque.
    let comptes = std::fs::read_to_string(b.chemin("data/comptes.json")).unwrap();
    assert!(comptes.contains("$argon2id$") && !comptes.contains(MDP));

    let c = Banc::cookie(&r);
    assert_eq!(b.get("/api/session", &c).json()["utilisateur"]["identifiant"], json!("alice"));
    assert_eq!(b.post("/api/deconnexion", &c, &json!({})).statut, 204);
    assert_eq!(b.get("/api/session", &c).statut, 401);

    assert_eq!(b.connexion("inconnu", MDP).statut, 401);
    for _ in 0..5 {
        assert_eq!(b.connexion("alice", "faux-mot-de-passe").statut, 401);
    }
    let r = b.connexion("alice", MDP);
    assert_eq!(r.statut, 429, "même le bon mot de passe attend");
    assert!(r.entete("retry-after").unwrap().parse::<u64>().unwrap() >= 1);
}

#[test]
fn csrf_hote_et_origine() {
    let b = Banc::nouveau();
    let c = b.admin();
    let json_type = ("Content-Type", "application/json");
    let marque = ("X-ComicRust", "1");
    let envoi = |entetes: &[(&str, &str)]| b.requete("POST", "/api/cmd/infos", entetes, b"{}").statut;
    let cookie = ("Cookie", c.as_str());
    assert_eq!(envoi(&[cookie, json_type, marque]), 200);
    assert_eq!(envoi(&[cookie, json_type]), 403);
    assert_eq!(envoi(&[cookie, marque]), 403);
    assert_eq!(envoi(&[cookie, marque, ("Content-Type", "text/plain")]), 403);
    let meme = format!("http://{}", b.adresse);
    assert_eq!(envoi(&[cookie, json_type, marque, ("Origin", &meme)]), 200);
    assert_eq!(envoi(&[cookie, json_type, marque, ("Origin", "http://mechant.example")]), 403);
    assert_eq!(envoi(&[cookie, json_type, marque, ("Origin", "null")]), 403);
    // « DNS rebinding » : un nom extérieur est refusé, même en lecture et sans origine.
    let hote = ("Host", "mechant.example:8080");
    assert_eq!(envoi(&[cookie, json_type, marque, hote]), 403);
    assert_eq!(b.requete("GET", "/api/session", &[cookie, hote], b"").statut, 403);
    assert_eq!(b.requete("GET", "/sante", &[hote], b"").statut, 200);
    let connexion = json!({ "identifiant": "alice", "motDePasse": MDP }).to_string();
    let r = b.requete("POST", "/api/connexion", &[json_type], connexion.as_bytes());
    assert_eq!(r.statut, 403, "la connexion est protégée aussi");
}

#[test]
fn parcours_scan_lecture_extraction_et_evenements() {
    let b = Banc::nouveau();
    let c = b.admin();
    // Le front charge son thème avant tout : les thèmes livrés sont déjà là.
    b.ok(&c, "charger_theme", json!({ "id": "moderne-sombre" }));
    assert_eq!(b.ok(&c, "ouvrir_bibliotheque", json!({}))["premierDemarrage"], json!(true));
    let id = b.bibliotheque(&c);

    let couv = b.get(&format!("/api/couverture/{id}"), &c);
    assert_eq!((couv.statut, couv.entete("content-type")), (200, Some("image/jpeg")));
    assert!(couv.corps.starts_with(&[0xFF, 0xD8]));

    let livre = b.ok(&c, "ouvrir_livre", json!({ "id": id }));
    let base = livre["urlBase"].as_str().unwrap();
    assert!(base.starts_with("/api/page/"), "{livre}");
    let page = b.get(&format!("{base}/0"), &c);
    assert_eq!(page.statut, 200, "{}", page.texte());
    assert_eq!(page.corps, png(50));
    assert!(page.entete("cache-control").unwrap().contains("private"));
    assert_eq!(b.get(&format!("{base}/99"), &c).statut, 404);
    assert_eq!(b.get("/api/page/inconnu/0", &c).statut, 404);

    // Deux onglets : les deux flux reçoivent, aucun ne coupe l'autre.
    let (mut un, mut deux) = (b.flux(&c), b.flux(&c));
    // Un livre ouvert n'est pas marqué : fermé d'abord.
    b.ok(&c, "fermer_livre", json!({ "jeton": livre["jeton"] }));
    b.ok(&c, "marquer_lecture", json!({ "ids": [id], "lu": true }));
    attendre(&mut un, "event: bibliotheque-modifiee");
    attendre(&mut deux, "event: bibliotheque-modifiee");

    let dest = b.chemin("extraction/Album");
    let fichier = b.chemin("bd/Album 01.cbz");
    let r = b.ok(&c, "extraire_pages", json!({ "fichier": fichier, "images": [0, 2], "dossier": dest }));
    assert_eq!(r["nbExtraites"], json!(2));
    assert_eq!(std::fs::read(format!("{dest}/003_p3.png")).unwrap(), png(150));

    let racines = b.ok(&c, "lister_repertoire", json!({ "chemin": null }));
    assert_eq!(racines["racines"].as_array().unwrap().len(), 2);
    assert_eq!(racines["racines"][0]["ecriture"], json!(false));
    let contenu = b.ok(&c, "lister_repertoire", json!({ "chemin": b.chemin("bd") }));
    assert_eq!(contenu["parent"], json!(null));
    assert_eq!(contenu["entrees"][0]["nom"], json!("Album 01.cbz"));

    let cap = b.ok(&c, "capacites", json!({}));
    assert_eq!(cap["cible"], json!("docker"));
    assert_eq!((&cap["ecritureBibliotheque"], &cap["scriptsActifs"]), (&json!(false), &json!(false)));
    let indisponibles: Vec<&str> = cap["indisponibles"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    for nom in ["configurer_mysql", "lancer_transfert", "reveler_dossier_themes", "ouvrir_dossier_fichier"] {
        assert!(indisponibles.contains(&nom), "{nom}");
    }
    assert!(!indisponibles.contains(&"lancer_scan"));
}

#[test]
fn chemins_hors_des_racines_refuses() {
    let b = Banc::nouveau();
    let c = b.admin();
    let id = b.bibliotheque(&c);
    symlink(b.chemin("dehors"), b.chemin("bd/lien")).unwrap();
    symlink(b.chemin("dehors/sortie.cbl"), b.chemin("extraction/piege.cbl")).unwrap();
    let secret = b.chemin("dehors/secret.cbz");
    let traversee = format!("{}/../dehors/secret.cbz", b.chemin("bd"));
    let lien = b.chemin("bd/lien/secret.cbz");
    let cbz = b.chemin("bd/Album 01.cbz");

    for mauvais in [secret.as_str(), &traversee, &lien, "/etc/passwd", "relatif.cbz", &b.chemin("data/comptes.json")] {
        for (nom, args) in [
            ("ouvrir_fichier", json!({ "chemin": mauvais })),
            ("extraire_pages", json!({ "fichier": mauvais, "images": [0], "dossier": b.chemin("extraction") })),
            ("ajouter_recent", json!({ "chemin": mauvais })),
            ("analyser_cbl", json!({ "chemin": mauvais })),
            ("importer_cbl", json!({ "chemin": mauvais })),
            ("proposer_fichier", json!({ "id": id, "chemin": mauvais })),
            ("ajouter_dossier", json!({ "chemin": mauvais })),
            ("chercher_manquants", json!({ "ids": [id], "dossier": mauvais })),
            ("lister_repertoire", json!({ "chemin": mauvais })),
            ("appliquer_relocalisations", json!({ "demandes": [{ "id": id, "ancien": cbz, "nouveau": mauvais }] })),
        ] {
            assert_eq!(b.statut(&c, nom, args), 403, "{nom} {mauvais}");
        }
    }
    // Écritures : jamais dans la bibliothèque ni hors de l'extraction.
    for dest in
        [b.chemin("bd"), b.chemin("bd/sous"), b.chemin("dehors"), format!("{}/../dehors", b.chemin("extraction"))]
    {
        let args = json!({ "fichier": cbz, "images": [0], "dossier": dest });
        assert_eq!(b.statut(&c, "extraire_pages", args), 403, "{dest}");
    }
    // `.cbl` ajouté par la commande : le vrai nom (un lien vers l'extérieur) est contrôlé.
    for dest in [b.chemin("extraction/piege"), b.chemin("bd/liste"), b.chemin("dehors/liste.cbl")] {
        assert_eq!(b.statut(&c, "exporter_cbl", json!({ "id": "x", "chemin": dest })), 403, "{dest}");
    }
    assert!(!Path::new(&b.chemin("dehors/sortie.cbl")).exists());

    // Dossier : le lien sortant n'est pas montré.
    let contenu = b.ok(&c, "lister_repertoire", json!({ "chemin": b.chemin("bd") }));
    assert!(!contenu.to_string().contains("\"lien\""), "{contenu}");

    // Un livre de la base devenu un lien vers l'extérieur n'est plus lu.
    std::fs::remove_file(&cbz).unwrap();
    symlink(&secret, &cbz).unwrap();
    assert_eq!(b.statut(&c, "ouvrir_livre", json!({ "id": id })), 403);
    assert_eq!(b.statut(&c, "lire_pages", json!({ "id": id })), 403);
    assert_eq!(b.get(&format!("/api/couverture/{id}"), &c).statut, 403);
}

#[test]
fn structures_et_fonctions_absentes() {
    let b = Banc::nouveau();
    let c = b.admin();
    let ini = b.chemin("dehors/ComicRack.ini");
    for choix in [
        json!({ "mode": "comicrack" }),
        json!({ "mode": "autonome", "cheminIni": ini }),
        json!({ "mode": "comicrack", "cheminIni": ini }),
    ] {
        assert_eq!(b.statut(&c, "configurer_premier_demarrage", json!({ "choix": choix })), 501);
    }
    // Tableaux à la place des objets (serde les accepterait) : refusés.
    for (nom, args) in [
        ("configurer_premier_demarrage", json!({ "choix": ["comicrack", ini] })),
        ("appliquer_modifications", json!({ "demande": [["x"], [], null, true, true] })),
        ("appliquer_relocalisations", json!({ "demandes": [["x", "a", ini]] })),
        ("ouvrir_fichier", json!([ini])),
    ] {
        assert_eq!(b.statut(&c, nom, args), 400, "{nom}");
    }
    for nom in [
        "lancer_transfert",
        "apercu_transfert",
        "configurer_mysql",
        "test_connexion_mysql",
        "lire_connexions_mysql",
        "script_lancer",
        "scripts_lister",
        "scripts_auto",
        "maj_verifier",
        "maj_regler",
        "maj_redemarrer",
        "reveler_dossier_themes",
        "ouvrir_dossier_fichier",
        "classer_chemin",
        "definir_titre_fenetre",
        "tester_traduction",
    ] {
        let r = b.cmd(&c, nom, json!({ "demande": { "source": "comicdb", "comicdb": ini } }));
        assert_eq!((r.statut, r.texte().contains("version Docker")), (501, true), "{nom}");
    }
    assert_eq!(b.statut(&c, "commande_inconnue", json!({})), 404);
    assert_eq!(b.statut(&c, "lister_livres", json!({ "requete": 3 })), 400);
}

#[test]
fn ecriture_dans_la_bibliotheque_refusee() {
    let b = Banc::nouveau();
    let c = b.admin();
    let id = b.bibliotheque(&c);
    let cbz = b.chemin("bd/Album 01.cbz");
    let avant = std::fs::read(&cbz).unwrap();
    for (nom, args) in [
        ("ecrire_infos_fichiers", json!({ "ids": [id], "confirme": true })),
        ("lancer_ecriture_infos", json!({ "ids": [id], "confirme": true })),
        ("convertir_cbr_cbz", json!({ "ids": [id], "confirme": true })),
        (
            "renommer_deplacer",
            json!({ "demande": { "ids": [id], "modele": "x", "apercu": false, "dossierCible": b.chemin("dehors") } }),
        ),
        (
            "appliquer_modifications",
            json!({ "demande": { "ids": [id], "champs": [], "ecrireDansFichier": true, "confirme": true } }),
        ),
    ] {
        assert_eq!(b.statut(&c, nom, args), 403, "{nom}");
    }
    // La fiche reste modifiable (base du profil), le fichier ne change pas.
    let demande = json!({ "ids": [id], "champs": [{ "nom": "Series", "valeur": "Essai" }] });
    b.ok(&c, "appliquer_modifications", json!({ "demande": demande }));
    assert_eq!(b.ok(&c, "detail_livre", json!({ "id": id }))["serie"], json!("Essai"));
    assert_eq!(std::fs::read(&cbz).unwrap(), avant);
}

#[test]
fn comptes_isoles() {
    let b = Banc::nouveau();
    let alice = b.admin();
    let id = b.bibliotheque(&alice);
    let livre = b.ok(&alice, "ouvrir_livre", json!({ "id": id }));
    let base = livre["urlBase"].as_str().unwrap().to_string();

    b.ok(&alice, "compte_creer", json!({ "identifiant": "bob", "motDePasse": MDP, "admin": false }));
    let bob = Banc::cookie(&b.connexion("bob", MDP));
    assert_eq!(b.ok(&bob, "ouvrir_bibliotheque", json!({}))["premierDemarrage"], json!(true));
    assert_eq!(b.get(&format!("/api/couverture/{id}"), &bob).statut, 404);
    assert_eq!(b.get(&format!("{base}/0"), &bob).statut, 404);

    // Les événements d'un compte n'arrivent pas à l'autre.
    let mut flux_bob = b.flux(&bob);
    let mut flux_alice = b.flux(&alice);
    b.ok(&alice, "fermer_livre", json!({ "jeton": livre["jeton"] }));
    b.ok(&alice, "marquer_lecture", json!({ "ids": [id], "lu": true }));
    attendre(&mut flux_alice, "event: bibliotheque-modifiee");

    for (nom, args) in [
        ("comptes_lister", json!({})),
        ("compte_creer", json!({ "identifiant": "eve", "motDePasse": MDP, "admin": true })),
        ("compte_supprimer", json!({ "identifiant": "alice" })),
        ("compte_changer_mot_de_passe", json!({ "identifiant": "alice", "motDePasse": MDP })),
    ] {
        assert_eq!(b.statut(&bob, nom, args), 403, "{nom}");
    }
    assert_eq!(b.statut(&alice, "compte_supprimer", json!({ "identifiant": "alice" })), 400);

    // Changement de son mot de passe : l'ancien est exigé, les autres sessions tombent.
    let autre = Banc::cookie(&b.connexion("bob", MDP));
    let neuf = "nouveau-mot-de-passe";
    let sans = json!({ "identifiant": "bob", "motDePasse": neuf });
    assert_eq!(b.statut(&bob, "compte_changer_mot_de_passe", sans), 400);
    let avec = json!({ "identifiant": "bob", "motDePasse": neuf, "ancienMotDePasse": MDP });
    b.ok(&bob, "compte_changer_mot_de_passe", avec);
    assert_eq!(b.get("/api/session", &bob).statut, 200);
    assert_eq!(b.get("/api/session", &autre).statut, 401);

    // Suppression : session et flux coupés, profil mis de côté.
    b.ok(&alice, "compte_supprimer", json!({ "identifiant": "bob" }));
    assert_eq!(b.get("/api/session", &bob).statut, 401);
    assert!(!chercher(&mut flux_bob, "bibliotheque-modifiee"), "bob ne doit rien recevoir d'alice");
    assert_eq!(std::fs::read_dir(b.chemin("data/profils")).unwrap().count(), 1);
    assert_eq!(std::fs::read_dir(b.chemin("data/profils-supprimes")).unwrap().count(), 1);
    assert_eq!(b.ok(&alice, "comptes_lister", json!({})).as_array().unwrap().len(), 1);
}

#[test]
fn mcp_avec_jetons() {
    let b = Banc::nouveau();
    let c = b.admin();
    let mcp = |jeton: Option<&str>, corps: Value, plus: &[(&str, &str)]| {
        let valeur = jeton.map(|j| format!("Bearer {j}"));
        let mut entetes = vec![("Content-Type", "application/json")];
        if let Some(v) = &valeur {
            entetes.push(("Authorization", v));
        }
        entetes.extend_from_slice(plus);
        b.requete("POST", "/mcp", &entetes, corps.to_string().as_bytes())
    };
    let liste = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
    assert_eq!(mcp(None, liste.clone(), &[]).statut, 401);
    // Un cookie de session n'ouvre pas MCP.
    assert_eq!(mcp(None, liste.clone(), &[("Cookie", &c)]).statut, 401);

    let cree = b.ok(&c, "jeton_creer", json!({ "libelle": "essai" }));
    let (jeton, id) = (cree["jeton"].as_str().unwrap().to_string(), cree["id"].as_str().unwrap().to_string());
    assert!(!std::fs::read_to_string(b.chemin("data/comptes.json")).unwrap().contains(&jeton));
    assert!(!b.ok(&c, "jetons_lister", json!({})).to_string().contains(&jeton));
    assert_eq!(mcp(Some("0000"), liste.clone(), &[]).statut, 401);
    assert_eq!(mcp(Some(&jeton), liste.clone(), &[("Origin", "http://mechant.example")]).statut, 403);
    assert_eq!(mcp(Some(&jeton), liste.clone(), &[("Host", "mechant.example")]).statut, 403);

    let init = json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize",
                       "params": { "protocolVersion": "2025-03-26" } });
    assert_eq!(mcp(Some(&jeton), init, &[]).json()["result"]["protocolVersion"], json!("2025-03-26"));
    let notification = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    assert_eq!(mcp(Some(&jeton), notification, &[]).statut, 202);
    let outils = mcp(Some(&jeton), liste.clone(), &[]).json();
    assert_eq!(outils["result"]["tools"].as_array().unwrap().len(), 2);

    let appel = |nom: &str, args: Value| {
        let params = json!({ "name": "executer_commande", "arguments": { "nom": nom, "arguments": args } });
        let r = mcp(Some(&jeton), json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": params }), &[]);
        let r = r.json()["result"].clone();
        (r["isError"].as_bool().unwrap(), r["content"][0]["text"].as_str().unwrap().to_string())
    };
    assert!(!appel("capacites", json!({})).0);
    assert!(!appel("configurer_premier_demarrage", json!({ "choix": { "mode": "autonome" } })).0);
    let (erreur, texte) = appel("ouvrir_fichier", json!({ "chemin": "/etc/passwd" }));
    assert!(erreur && texte.starts_with("403"), "{texte}");
    for nom in ["jeton_creer", "compte_creer", "comptes_lister", "jetons_lister"] {
        let (erreur, texte) = appel(nom, json!({ "libelle": "x" }));
        assert!(erreur && texte.starts_with("403"), "{nom} : {texte}");
    }
    assert!(appel("script_lancer", json!({})).1.starts_with("501"));
    assert!(appel("convertir_cbr_cbz", json!({})).1.starts_with("403"));

    b.ok(&c, "jeton_supprimer", json!({ "id": id }));
    assert_eq!(mcp(Some(&jeton), liste, &[]).statut, 401);
}

#[test]
fn donnees_dans_une_racine_refusees() {
    let t = tempfile::tempdir().unwrap();
    let r: PathBuf = t.path().canonicalize().unwrap();
    let config = Config {
        data: r.join("bd/data"),
        ecoute: String::new(),
        bibliotheques: vec![r.join("bd")],
        extraction: r.join("extraction"),
        url_publique: None,
        statique: r.join("web"),
        delais: Delais::default(),
    };
    assert!(Serveur::nouveau(config).is_err());
}

// ───────────── Défauts trouvés par la revue de sécurité ─────────────

#[test]
fn premier_compte_exige_le_code_d_installation() {
    let b = Banc::nouveau();
    let essai = |code: Value| {
        let corps = json!({ "identifiant": "intrus", "motDePasse": MDP, "codeInstallation": code });
        b.post("/api/premier-compte", "", &corps).statut
    };
    let sans = json!({ "identifiant": "intrus", "motDePasse": MDP });
    assert_eq!(b.post("/api/premier-compte", "", &sans).statut, 403);
    assert_eq!(essai(json!("")), 403);
    assert_eq!(essai(json!(null)), 403);
    assert_eq!(b.get("/api/etat-initial", "").json()["configure"], json!(false));
    let code = b.serveur.code_installation().unwrap();
    assert_eq!(code.len(), 14, "{code}");
    // Casse, espaces et tirets indifférents.
    assert_eq!(essai(json!(format!(" {} ", code.to_lowercase().replace('-', " ")))), 200);
    assert_eq!(b.serveur.code_installation(), None);

    let b = Banc::nouveau();
    let faux = json!({ "identifiant": "intrus", "motDePasse": MDP, "codeInstallation": "AAAA-AAAA-AAAA" });
    for _ in 0..5 {
        assert_eq!(b.post("/api/premier-compte", "", &faux).statut, 403);
    }
    assert_eq!(b.premier("alice", MDP).statut, 429, "essais limités, même avec le bon code");
}

#[test]
fn webcomic_ne_lit_aucun_fichier_du_serveur() {
    let b = Banc::nouveau();
    let c = b.admin();
    let id = b.bibliotheque(&c);
    let xml = format!(
        "<WebComic><Images><Image Url=\"file://{}\"/><Image Url=\"../data/comptes.json\"/></Images></WebComic>",
        b.chemin("data/comptes.json")
    );
    let livre_connu = b.chemin("bd/Album 01.cbz");
    std::fs::write(b.chemin("bd/piege.cbw"), &xml).unwrap();
    std::fs::write(b.chemin("extraction/faux.cbz"), &xml).unwrap();
    for f in ["bd/piege.cbw", "extraction/faux.cbz"] {
        let r = b.cmd(&c, "ouvrir_fichier", json!({ "chemin": b.chemin(f) }));
        assert_eq!(r.statut, 500, "{f} : {}", r.texte());
        assert!(r.texte().contains("WebComic"), "{}", r.texte());
        let args = json!({ "fichier": b.chemin(f), "images": [0], "dossier": b.chemin("extraction/sortie") });
        assert_eq!(b.statut(&c, "extraire_pages", args), 500, "{f}");
    }
    assert!(!Path::new(&b.chemin("extraction/sortie")).exists());

    // L'analyse ne l'ajoute pas.
    let mut flux = b.flux(&c);
    b.ok(&c, "lancer_scan", json!({}));
    attendre(&mut flux, "event: scan-termine");
    let requete = json!({ "tri": "serie", "sensTri": "asc", "debut": 0, "nombre": 10 });
    assert_eq!(b.ok(&c, "lister_livres", json!({ "requete": requete }))["livres"].as_array().unwrap().len(), 1);

    // Un livre déjà connu, remplacé par un WebComic (reconnu par son contenu).
    std::fs::write(&livre_connu, &xml).unwrap();
    assert_eq!(b.statut(&c, "ouvrir_livre", json!({ "id": id })), 500);
    assert_eq!(b.statut(&c, "lire_pages", json!({ "id": id })), 500);
    assert_eq!(b.get(&format!("/api/couverture/{id}"), &c).statut, 404);
}

#[test]
fn analyse_ignore_les_liens_sortants() {
    let b = Banc::nouveau();
    let c = b.admin();
    symlink(b.chemin("dehors/secret.cbz"), b.chemin("bd/Lien 02.cbz")).unwrap();
    b.bibliotheque(&c);
    let requete = json!({ "tri": "serie", "sensTri": "asc", "debut": 0, "nombre": 10 });
    let livres = b.ok(&c, "lister_livres", json!({ "requete": requete }));
    assert_eq!(livres["livres"].as_array().unwrap().len(), 1, "{livres}");
}

#[test]
fn export_cbl_n_ecrase_jamais() {
    let b = Banc::nouveau();
    let c = b.admin();
    let id = b.bibliotheque(&c);
    let demande = json!({ "type": "lecture", "nom": "Essai", "livres": [id] });
    let r = b.ok(&c, "creer_liste", json!({ "demande": demande }));
    let liste = r["creee"].as_str().or(r["selection"].as_str()).unwrap_or_else(|| panic!("{r}")).to_string();
    let export = |nom: &str| b.cmd(&c, "exporter_cbl", json!({ "id": liste, "chemin": b.chemin(nom) }));
    std::fs::write(b.chemin("extraction/autre.cbl"), "liste d'un autre compte").unwrap();
    for nom in ["extraction/autre.cbl", "extraction/autre"] {
        let r = export(nom);
        assert_eq!((r.statut, r.texte().contains("existe déjà")), (409, true), "{}", r.texte());
    }
    assert_eq!(std::fs::read_to_string(b.chemin("extraction/autre.cbl")).unwrap(), "liste d'un autre compte");
    assert_eq!(export("extraction/neuf").statut, 200);
    assert!(std::fs::read_to_string(b.chemin("extraction/neuf.cbl")).unwrap().contains("Essai"));
    // Export impossible : la réservation du nom ne laisse pas de fichier vide.
    let args = json!({ "id": "inconnue", "chemin": b.chemin("extraction/rate.cbl") });
    assert_eq!(b.statut(&c, "exporter_cbl", args), 500);
    assert!(!Path::new(&b.chemin("extraction/rate.cbl")).exists());
}

#[test]
fn changement_de_mot_de_passe_perime_connexions_et_jetons() {
    let b = Banc::nouveau();
    let c = b.admin();
    // Connexion vérifiée avec l'ancien mot de passe, session ouverte après le changement.
    let verifie = b.serveur.magasin.authentifier("alice", MDP).unwrap();
    let jeton = b.ok(&c, "jeton_creer", json!({ "libelle": "ia" }))["jeton"].as_str().unwrap().to_string();
    let neuf = "nouveau-mot-de-passe";
    let args = json!({ "identifiant": "alice", "motDePasse": neuf, "ancienMotDePasse": MDP });
    b.ok(&c, "compte_changer_mot_de_passe", args);
    let tardive = format!("comicrust_session={}", b.serveur.sessions.creer(&verifie));
    assert_eq!(b.get("/api/session", &tardive).statut, 401);
    assert_eq!(b.get("/api/session", &c).statut, 200, "la session qui a fait le changement reste ouverte");
    // Les jetons MCP du compte sont révoqués.
    assert!(b.serveur.magasin.compte_du_jeton(&jeton).is_none());
    assert_eq!(b.ok(&c, "jetons_lister", json!({})), json!([]));
}

#[test]
fn profil_jamais_repris_par_un_homonyme() {
    let b = Banc::nouveau();
    let c = b.admin();
    let creer = || b.ok(&c, "compte_creer", json!({ "identifiant": "bob", "motDePasse": MDP, "admin": false }));
    creer();
    let ancien = b.serveur.magasin.utilisateur("bob").unwrap();
    let bob = Banc::cookie(&b.connexion("bob", MDP));
    b.bibliotheque(&bob);
    b.ok(&c, "compte_supprimer", json!({ "identifiant": "bob" }));
    creer();
    // Requête de l'ancien compte encore en cours : elle ne rouvre aucun profil.
    assert_eq!(b.serveur.profil(&ancien).err().map(|e| e.statut), Some(401));
    // Un dossier recréé par un travail en retard, à l'ancien emplacement, reste orphelin.
    let neuf = b.serveur.magasin.utilisateur("bob").unwrap();
    assert_eq!(b.get("/api/session", &bob).statut, 401);
    let bob = Banc::cookie(&b.connexion("bob", MDP));
    assert_eq!(b.ok(&bob, "ouvrir_bibliotheque", json!({}))["premierDemarrage"], json!(true));
    assert_ne!(ancien.profil, neuf.profil);
    assert!(Path::new(&b.chemin(&format!("data/profils/{}", neuf.profil))).is_dir());
}

/// Requête commencée, corps jamais fini.
fn corps_incomplet(adresse: SocketAddr, chemin: &str) -> TcpStream {
    let mut t = TcpStream::connect(adresse).unwrap();
    t.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let r = format!(
        "POST {chemin} HTTP/1.1\r\nHost: {adresse}\r\nContent-Type: application/json\r\nX-ComicRust: 1\r\n\
         Content-Length: 1000\r\n\r\n{{"
    );
    t.write_all(r.as_bytes()).unwrap();
    t
}

#[test]
fn corps_incomplet_coupe_et_plafond_par_adresse() {
    let b = Banc::avec(Delais { corps: Duration::from_secs(6), ..Delais::default() });
    // Une adresse prend toutes les places qu'elle peut ; une autre adresse passe toujours.
    let ouvertes: Vec<TcpStream> = (0..600).map(|_| corps_incomplet(b.adresse, "/api/connexion")).collect();
    std::thread::sleep(Duration::from_millis(500));
    let autre = b.execution.block_on(async {
        let prise = tokio::net::TcpSocket::new_v4().unwrap();
        prise.bind("127.0.0.2:0".parse().unwrap()).unwrap();
        prise.connect(b.adresse).await.unwrap().into_std().unwrap()
    });
    autre.set_nonblocking(false).unwrap();
    autre.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    (&autre).write_all(b"GET /sante HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").unwrap();
    let mut texte = String::new();
    (&autre).read_to_string(&mut texte).expect("serveur bloqué pour les autres adresses");
    assert!(texte.starts_with("HTTP/1.1 200"), "{texte}");
    // Puis chaque corps incomplet est coupé avec un 408.
    let mut texte = String::new();
    (&ouvertes[0]).read_to_string(&mut texte).unwrap();
    assert!(texte.starts_with("HTTP/1.1 408"), "{texte}");
    drop(ouvertes);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(b.get("/sante", "").statut, 200);
    // Sans session, le corps d'une commande n'est pas attendu.
    let mut texte = String::new();
    let debut = Instant::now();
    corps_incomplet(b.adresse, "/api/cmd/infos").read_to_string(&mut texte).unwrap();
    assert!(texte.starts_with("HTTP/1.1 401") && debut.elapsed() < Duration::from_secs(2), "{texte}");
    // Corps trop gros sans session.
    let r = b.post("/api/connexion", "", &json!({ "identifiant": "x".repeat(20_000), "motDePasse": "" }));
    assert_eq!(r.statut, 413);
}

#[test]
fn flux_d_evenements_plafonnes_par_compte() {
    let b = Banc::nouveau();
    let c = b.admin();
    let mut flux: Vec<_> = (0..20).map(|_| b.flux(&c)).collect();
    // État seul : le corps d'un flux accepté ne finit jamais.
    let refuse = envoyer(b.adresse, "GET", "/api/evenements", &[("Cookie", &c)], b"");
    assert_eq!(lire_entetes(&mut BufReader::new(refuse)).0, 429);
    // Un onglet fermé rend sa place.
    drop(flux.pop());
    std::thread::sleep(Duration::from_millis(500));
    drop(b.flux(&c));
}

#[test]
fn client_qui_ne_lit_pas_coupe_mais_pas_un_client_lent() {
    const TAILLE: usize = 40 * 1024 * 1024;
    let b = Banc::avec(Delais { ecriture: Duration::from_secs(1), ..Delais::default() });
    std::fs::write(b.chemin("web/gros.bin"), vec![7u8; TAILLE]).unwrap();
    let demander = || envoyer(b.adresse, "GET", "/gros.bin", &[], b"");
    let lire = |mut t: TcpStream, pause: Duration| {
        let (mut bloc, mut total) = (vec![0u8; 1024 * 1024], 0);
        while let Ok(n) = t.read(&mut bloc) {
            if n == 0 {
                break;
            }
            total += n;
            std::thread::sleep(pause);
        }
        total
    };
    let muet = demander();
    std::thread::sleep(Duration::from_secs(3));
    assert!(lire(muet, Duration::ZERO) < TAILLE, "envoi non coupé");
    let debut = Instant::now();
    assert!(lire(demander(), Duration::from_millis(60)) > TAILLE, "client lent coupé");
    assert!(debut.elapsed() > Duration::from_secs(2), "le client lent doit dépasser le délai");
}

// ───────────── Version 0.1.1 ─────────────

/// Rouge du premier point de l'image : 50, 100 ou 150 selon la page de [`cbz`].
fn page_de_la_couverture(r: &Reponse) -> u8 {
    assert_eq!(r.statut, 200, "{}", r.texte());
    let rouge = image::load_from_memory(&r.corps).unwrap().into_rgb8().get_pixel(3, 3).0[0];
    (rouge + 25) / 50
}

fn noms(dossier: impl AsRef<Path>) -> Vec<String> {
    let mut l: Vec<String> = std::fs::read_dir(dossier)
        .map(|d| d.flatten().map(|e| e.file_name().into_string().unwrap()).collect())
        .unwrap_or_default();
    l.sort();
    l
}

/// Fait de l'image `image` la couverture du livre, dans la base du compte.
fn choisir_couverture(b: &Banc, c: &str, id: &str, image: i64) {
    let mut lues = b.ok(c, "lire_pages", json!({ "id": id }));
    let pages = lues["pages"].as_array_mut().unwrap();
    for p in pages.iter_mut() {
        p["type"] = if p["image"] == json!(image) { json!("FrontCover") } else { json!("Story") };
        p["rotation"] = json!(90);
    }
    let demande = json!({ "ids": [id], "champs": [], "pages": pages });
    b.ok(c, "appliquer_modifications", json!({ "demande": demande }));
    b.ok(c, "fermer_pages", json!({ "jeton": lues["jeton"] }));
}

#[test]
fn couvertures_communes_sans_fuite_ni_empoisonnement() {
    let b = Banc::nouveau();
    let alice = b.admin();
    let bob = b.compte(&alice, "bob");
    let commun = b.chemin("data/commun/couvertures");
    let id_alice = b.bibliotheque(&alice);
    let cache = b.serveur.profils.couvertures();

    // Alice prépare tout ce qu'elle peut changer avant que Bob ne demande la même image.
    choisir_couverture(&b, &alice, &id_alice, 1);
    assert_eq!(page_de_la_couverture(&b.couverture(&alice, &id_alice)), 2);
    let id_bob = b.bibliotheque(&bob);
    assert_eq!(page_de_la_couverture(&b.couverture(&bob, &id_bob)), 1, "réglages d'Alice sans effet chez Bob");
    assert_eq!((noms(&commun).len(), cache.calculs()), (2, 2));

    // Même image demandée par les deux : calculée une seule fois, rien dans les profils.
    choisir_couverture(&b, &alice, &id_alice, 0);
    assert_eq!(b.couverture(&alice, &id_alice).corps, b.couverture(&bob, &id_bob).corps);
    assert_eq!((noms(&commun).len(), cache.calculs()), (2, 2));
    for compte in ["alice", "bob"] {
        assert!(!b.profil(compte).join("couvertures").exists());
    }

    // L'image est en cache, mais un compte qui n'a pas le livre ne la voit pas, quel que soit le nom demandé.
    let eve = b.compte(&alice, "eve");
    let entree = noms(&commun).remove(0);
    for demande in [&id_alice, &id_bob, &entree, entree.trim_end_matches(".jpg")] {
        assert_eq!(b.couverture(&eve, demande).statut, 404, "{demande}");
    }

    // Entrées supprimées (ménage) : recalculées.
    std::fs::remove_dir_all(&commun).unwrap();
    assert_eq!(page_de_la_couverture(&b.couverture(&bob, &id_bob)), 1);

    // Le livre devient un lien vers l'extérieur : refusé, malgré le cache.
    std::fs::remove_file(b.chemin("bd/Album 01.cbz")).unwrap();
    symlink(b.chemin("dehors/secret.cbz"), b.chemin("bd/Album 01.cbz")).unwrap();
    assert_eq!(b.couverture(&bob, &id_bob).statut, 403);
    // Même en passant le contrôle de la route, le cache refuse un fichier hors des racines.
    assert!(b
        .serveur
        .profil(&b.serveur.magasin.utilisateur("bob").unwrap())
        .unwrap()
        .services
        .biblio
        .couverture(&id_bob)
        .is_err());
    assert_eq!(noms(&commun).len(), 1);
}

#[test]
fn profil_sans_copie_ni_dossier_inutile() {
    let b = Banc::nouveau();
    let c = b.admin();
    let id = b.bibliotheque(&c);
    assert_eq!(b.couverture(&c, &id).statut, 200);
    let themes = b.ok(&c, "lister_themes", json!({}));
    assert_eq!(themes.as_array().unwrap().iter().filter(|t| t["livre"] == json!(true)).count(), 3, "{themes}");
    assert!(b.ok(&c, "charger_theme", json!({ "id": "classique" }))["css"].as_str().unwrap().contains("--cr-fond"));
    assert!(b.ok(&c, "exporter_theme", json!({ "id": "classique" })).as_str().unwrap().contains("--cr-fond"));
    assert_eq!(b.ok(&c, "reinitialiser_themes_livres", json!({})), json!([]));
    let contenu = noms(b.profil("alice"));
    for absent in ["themes", "scripts-desactives", "couvertures", "scripts"] {
        assert!(!contenu.iter().any(|n| n == absent), "{contenu:?}");
    }
    // Le profil ne garde que ce que le compte importe.
    let r = b.ok(&c, "importer_theme", json!({ "nom": "Le mien", "css": ":root { --cr-fond: #fff; }" }));
    assert_eq!(r["id"], json!("le-mien"));
    assert_eq!(noms(b.profil("alice").join("themes")), ["le-mien.css"]);
}

#[test]
fn rapports_au_nom_de_la_version_docker() {
    let b = Banc::nouveau();
    let c = b.admin();
    let mut flux = b.flux(&c);
    let id = b.bibliotheque(&c);
    let signature = format!("ComicRust Docker v{}", env!("CARGO_PKG_VERSION"));
    attendre(&mut flux, &format!("{signature} — analyse des dossiers"));

    let infos = b.ok(&c, "infos", json!({}));
    assert_eq!(
        (&infos["application"], &infos["version"]),
        (&json!("ComicRust Docker"), &json!(env!("CARGO_PKG_VERSION")))
    );
    let infos = b.ok(&c, "infos_diagnostic", json!({}));
    assert_eq!(
        (&infos["application"], &infos["version"]),
        (&json!("ComicRust Docker"), &json!(env!("CARGO_PKG_VERSION")))
    );

    let demande = json!({ "ids": [id], "champs": [{ "nom": "Series", "valeur": "Essai" }] });
    let requete = json!({ "tri": "serie", "sensTri": "asc", "debut": 0, "nombre": 10 });
    b.ok(&c, "noter_erreur_js", json!({ "erreur": { "message": "essai" } }));
    for (nom, args) in [
        ("texte_diagnostic", json!({})),
        ("appliquer_modifications", json!({ "demande": demande })),
        ("rapport_livres", json!({ "requete": requete, "titre": "" })),
        ("bilan_listes", json!({})),
        ("lire_plantage", json!({})),
    ] {
        let texte = b.ok(&c, nom, args).to_string();
        assert!(texte.contains(&signature), "{nom} : {texte}");
        for windows in ["Tauri", "WebView2", "webview2"] {
            assert!(!texte.contains(windows), "{nom} : {texte}");
        }
    }
}

#[test]
fn commande_refusee_pendant_une_analyse_repond_409() {
    let b = Banc::nouveau();
    let c = b.admin();
    let id = b.bibliotheque(&c);
    let profil = b.serveur.profil(&b.serveur.magasin.utilisateur("alice").unwrap()).unwrap();
    let modifier = json!({ "demande": { "ids": [id], "champs": [{ "nom": "Series", "valeur": "Essai" }] } });
    let refus = |cas: &[(&str, Value)]| {
        for (nom, args) in cas {
            let r = b.cmd(&c, nom, args.clone());
            assert_eq!(r.statut, 409, "{nom} : {}", r.texte());
        }
    };

    // Analyse retenue sur son premier événement.
    let (libere, attente) = std::sync::mpsc::channel::<()>();
    let attente = std::sync::Mutex::new(attente);
    let retenir = move |_| {
        let _ = attente.lock().unwrap().recv();
    };
    profil.services.biblio.lancer_scan(Arc::new(retenir)).unwrap();
    refus(&[
        ("appliquer_modifications", modifier.clone()),
        ("marquer_lecture", json!({ "ids": [id], "lu": true })),
        ("verifier_manquants", json!({})),
        ("retirer_livres", json!({ "ids": [id], "confirme": true })),
        ("relire_bibliotheque", json!({})),
        ("lancer_scan", json!({})),
    ]);
    drop(libere);
    let debut = Instant::now();
    while profil.services.biblio.analyse_en_cours() {
        assert!(debut.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(20));
    }

    let garde = profil.services.biblio.prendre_edition().unwrap();
    refus(&[
        ("appliquer_modifications", modifier.clone()),
        ("relire_bibliotheque", json!({})),
        ("lancer_scan", json!({})),
    ]);
    drop(garde);
    b.ok(&c, "appliquer_modifications", modifier);
}

#[test]
fn donnees_de_la_version_0_1_0_reprises_et_allegees() {
    let b = Banc::nouveau();
    let c = b.admin();
    let id = b.bibliotheque(&c);
    b.ok(&c, "marquer_lecture", json!({ "ids": [id], "lu": true }));
    let liste = json!({ "type": "lecture", "nom": "À lire", "livres": [id] });
    b.ok(&c, "creer_liste", json!({ "demande": liste }));
    b.ok(&c, "enregistrer_preferences_vue", json!({ "preferences": { "theme": "classique", "zoom": 140 } }));
    let etat = |b: &Banc, c: &str| {
        [
            b.ok(c, "lire_preferences_vue", json!({})),
            b.ok(c, "arbre_listes", json!({}))["listes"].clone(),
            b.ok(c, "detail_livre", json!({ "id": id })),
        ]
    };
    let avant = etat(&b, &c);

    // Ce que la 0.1.0 laisse dans un profil.
    let p = b.profil("alice");
    let ecrire = |chemin: &Path, texte: &str| {
        std::fs::create_dir_all(chemin.parent().unwrap()).unwrap();
        std::fs::write(chemin, texte).unwrap();
    };
    for nom in [format!("{id}.jpg"), format!("{id}-p3.jpg"), format!("{id}.jpg.4.tmp")] {
        ecrire(&p.join("couvertures").join(nom), "ancienne");
    }
    std::fs::create_dir_all(p.join("scripts-desactives/scripts")).unwrap();
    comicrust_tauri::themes::installer_themes_livres(&p.join("themes")).unwrap();
    let modifie = "/* @nom: Classique à moi */\n:root { --cr-fond: #123456; }\n";
    ecrire(&p.join("themes/classique.css"), modifie);
    ecrire(&p.join("themes/perso.css"), ":root { --cr-fond: #fff; }");

    // Un second profil avec des éléments inattendus et des liens : laissés.
    let q = PathBuf::from(b.chemin("data/profils/ffffffffffffffffffffffffffffffff"));
    ecrire(&q.join("couvertures/photo de famille.jpg"), "à garder");
    ecrire(&q.join("couvertures/a.jpg"), "ancienne");
    ecrire(&q.join("scripts-desactives/scripts/mon.py"), "à garder");
    ecrire(&PathBuf::from(b.chemin("dehors/couvertures/b.jpg")), "hors du profil");
    std::fs::create_dir_all(b.chemin("dehors/vide/scripts")).unwrap();
    comicrust_tauri::themes::installer_themes_livres(Path::new(&b.chemin("dehors/themes"))).unwrap();
    symlink(b.chemin("dehors/couvertures/b.jpg"), q.join("couvertures/lien.jpg")).unwrap();
    symlink(b.chemin("dehors/themes"), q.join("themes")).unwrap();
    let r = PathBuf::from(b.chemin("data/profils/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"));
    std::fs::create_dir(&r).unwrap();
    symlink(b.chemin("dehors/couvertures"), r.join("couvertures")).unwrap();
    symlink(b.chemin("dehors/vide"), r.join("scripts-desactives")).unwrap();
    symlink(b.chemin("dehors"), b.chemin("data/profils/lien")).unwrap();

    let b = b.relancer();
    let contenu = noms(&p);
    assert!(!contenu.iter().any(|n| n == "couvertures" || n == "scripts-desactives"), "{contenu:?}");
    assert_eq!(noms(p.join("themes")), ["classique.css", "perso.css"]);
    assert_eq!(std::fs::read_to_string(p.join("themes/classique.css")).unwrap(), modifie);
    assert_eq!(noms(q.join("couvertures")), ["lien.jpg", "photo de famille.jpg"]);
    assert!(q.join("scripts-desactives/scripts/mon.py").exists());
    assert!(r.join("couvertures").is_symlink() && r.join("scripts-desactives").is_symlink());
    assert_eq!(noms(b.chemin("dehors/couvertures")), ["b.jpg"]);
    assert_eq!(noms(b.chemin("dehors/themes")).len(), 3);
    assert!(Path::new(&b.chemin("dehors/vide/scripts")).exists());

    // Compte, bibliothèque, liste, lecture et préférences inchangés.
    let c = Banc::cookie(&b.connexion("alice", MDP));
    assert_eq!(b.ok(&c, "ouvrir_bibliotheque", json!({}))["nbLivres"], json!(1));
    assert_eq!(etat(&b, &c), avant);
    assert_eq!(page_de_la_couverture(&b.couverture(&c, &id)), 1);
    let themes = b.ok(&c, "lister_themes", json!({}));
    let nom = |id: &str| themes.as_array().unwrap().iter().find(|t| t["id"] == json!(id)).unwrap()["nom"].clone();
    assert_eq!((themes.as_array().unwrap().len(), nom("classique")), (4, json!("Classique à moi")));
}
