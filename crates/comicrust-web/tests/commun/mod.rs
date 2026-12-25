//! Banc d'essai commun aux tests d'intégration.
#![allow(dead_code)]

pub mod faux;
pub mod fournis;

use comicrust_web::config::{Config, Delais};
use comicrust_web::http::{self, Serveur};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const MDP: &str = "mot-de-passe-de-test";

/// Changement de configuration propre à un test, gardé au redémarrage.
pub type Regler = fn(&Path, &mut Config);

pub struct Banc {
    pub regler: Regler,
    pub dossier: tempfile::TempDir,
    pub adresse: SocketAddr,
    pub serveur: Arc<Serveur>,
    pub execution: tokio::runtime::Runtime,
}

pub struct Reponse {
    pub statut: u16,
    pub entetes: Vec<(String, String)>,
    pub corps: Vec<u8>,
}

impl Reponse {
    pub fn entete(&self, nom: &str) -> Option<&str> {
        self.entetes.iter().find(|(n, _)| n.eq_ignore_ascii_case(nom)).map(|(_, v)| v.as_str())
    }
    pub fn texte(&self) -> String {
        String::from_utf8_lossy(&self.corps).into_owned()
    }
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.corps).unwrap_or_else(|_| panic!("pas du JSON : {}", self.texte()))
    }
}

pub fn png(teinte: u8) -> Vec<u8> {
    let mut octets = Vec::new();
    image::RgbImage::from_pixel(40, 60, image::Rgb([teinte, 40, 90]))
        .write_to(&mut std::io::Cursor::new(&mut octets), image::ImageFormat::Png)
        .unwrap();
    octets
}

pub fn cbz(chemin: &Path) {
    let mut z = zip::ZipWriter::new(std::fs::File::create(chemin).unwrap());
    for i in 1..=3u8 {
        z.start_file(format!("p{i}.png"), zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(&png(i * 50)).unwrap();
    }
    z.finish().unwrap();
}

/// Envoie la requête et rend le flux, réponse non lue.
pub fn envoyer(adresse: SocketAddr, methode: &str, chemin: &str, entetes: &[(&str, &str)], corps: &[u8]) -> TcpStream {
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

pub fn lire_entetes(l: &mut BufReader<TcpStream>) -> (u16, Vec<(String, String)>) {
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

pub fn dechunker(mut o: &[u8]) -> Vec<u8> {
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
    pub fn nouveau() -> Banc {
        Self::avec(Delais::default())
    }

    pub fn avec(delais: Delais) -> Banc {
        Self::regle(delais, |_, _| {})
    }

    pub fn regle(delais: Delais, regler: Regler) -> Banc {
        let dossier = tempfile::tempdir().unwrap();
        let r = dossier.path().canonicalize().unwrap();
        for d in ["bd", "extraction", "dehors", "web"] {
            std::fs::create_dir(r.join(d)).unwrap();
        }
        cbz(&r.join("bd/Album 01.cbz"));
        cbz(&r.join("dehors/secret.cbz"));
        std::fs::write(r.join("web/index.html"), "<p>accueil ComicRust</p>").unwrap();
        let (adresse, serveur, execution) = Self::demarrer(&r, delais, regler);
        Banc { regler, dossier, adresse, serveur, execution }
    }

    pub fn demarrer(r: &Path, delais: Delais, regler: Regler) -> (SocketAddr, Arc<Serveur>, tokio::runtime::Runtime) {
        let mut config = Config {
            data: r.join("data"),
            ecoute: String::new(),
            bibliotheques: vec![r.join("bd")],
            extraction: r.join("extraction"),
            url_publique: None,
            mysql_mot_de_passe_fichier: None,
            mysql_serveur: None,
            cle_fichier: None,
            scripts: Default::default(),
            statique: r.join("web"),
            delais,
        };
        regler(r, &mut config);
        let serveur = Serveur::nouveau(config).unwrap();
        let execution = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        let prise = execution.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
        let adresse = prise.local_addr().unwrap();
        execution.spawn(http::servir(prise, http::routeur(serveur.clone()), delais, std::future::pending()));
        (adresse, serveur, execution)
    }

    /// Arrête le serveur puis en démarre un autre sur les mêmes données (les sessions sont perdues).
    pub fn relancer(self) -> Banc {
        let Banc { regler, dossier, serveur, execution, .. } = self;
        serveur.fermer();
        execution.shutdown_timeout(Duration::from_secs(5));
        drop(serveur);
        let (adresse, serveur, execution) =
            Self::demarrer(&dossier.path().canonicalize().unwrap(), Delais::default(), regler);
        Banc { regler, dossier, adresse, serveur, execution }
    }

    /// Dossier de profil du compte.
    pub fn profil(&self, identifiant: &str) -> PathBuf {
        let cle = self.serveur.magasin.utilisateur(identifiant).unwrap().profil;
        self.chemin(&format!("data/profils/{cle}")).into()
    }

    /// Crée un compte ordinaire, qui voit toute la bibliothèque, et ouvre sa session.
    pub fn compte(&self, admin: &str, identifiant: &str) -> String {
        self.compte_partage(admin, identifiant, &["bd"])
    }

    /// Crée un compte limité à ces dossiers (relatifs au banc) et ouvre sa session.
    pub fn compte_partage(&self, admin: &str, identifiant: &str, dossiers: &[&str]) -> String {
        let dossiers: Vec<String> = dossiers.iter().map(|d| self.chemin(d)).collect();
        let args = json!({ "identifiant": identifiant, "motDePasse": MDP, "admin": false, "dossiers": dossiers });
        self.ok(admin, "compte_creer", args);
        Self::cookie(&self.connexion(identifiant, MDP))
    }

    pub fn couverture(&self, cookie: &str, id: &str) -> Reponse {
        self.get(&format!("/api/couverture/{id}"), cookie)
    }

    pub fn chemin(&self, relatif: &str) -> String {
        self.dossier.path().canonicalize().unwrap().join(relatif).display().to_string()
    }

    pub fn requete(&self, methode: &str, chemin: &str, entetes: &[(&str, &str)], corps: &[u8]) -> Reponse {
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

    pub fn get(&self, chemin: &str, cookie: &str) -> Reponse {
        self.requete("GET", chemin, &[("Cookie", cookie)], b"")
    }

    pub fn post(&self, chemin: &str, cookie: &str, corps: &Value) -> Reponse {
        let entetes = [("Cookie", cookie), ("Content-Type", "application/json"), ("X-ComicRust", "1")];
        self.requete("POST", chemin, &entetes, corps.to_string().as_bytes())
    }

    pub fn cmd(&self, cookie: &str, nom: &str, args: Value) -> Reponse {
        self.post(&format!("/api/cmd/{nom}"), cookie, &args)
    }

    /// Commande qui doit réussir.
    pub fn ok(&self, cookie: &str, nom: &str, args: Value) -> Value {
        let r = self.cmd(cookie, nom, args);
        assert_eq!(r.statut, 200, "{nom} : {}", r.texte());
        r.json()
    }

    pub fn statut(&self, cookie: &str, nom: &str, args: Value) -> u16 {
        self.cmd(cookie, nom, args).statut
    }

    pub fn cookie(r: &Reponse) -> String {
        r.entete("set-cookie").expect("cookie").split(';').next().unwrap().to_string()
    }

    pub fn premier(&self, identifiant: &str, mdp: &str) -> Reponse {
        let code = self.serveur.code_installation().unwrap_or_default();
        let corps = json!({ "identifiant": identifiant, "motDePasse": mdp, "codeInstallation": code });
        self.post("/api/premier-compte", "", &corps)
    }

    pub fn admin(&self) -> String {
        let r = self.premier("alice", MDP);
        assert_eq!(r.statut, 200, "{}", r.texte());
        Self::cookie(&r)
    }

    pub fn connexion(&self, id: &str, mdp: &str) -> Reponse {
        self.post("/api/connexion", "", &json!({ "identifiant": id, "motDePasse": mdp }))
    }

    /// Ouvre un flux d'événements déjà abonné.
    pub fn flux(&self, cookie: &str) -> BufReader<TcpStream> {
        let t = envoyer(self.adresse, "GET", "/api/evenements", &[("Cookie", cookie)], b"");
        let mut l = BufReader::new(t);
        let (statut, entetes) = lire_entetes(&mut l);
        assert_eq!(statut, 200);
        assert!(entetes.iter().any(|(n, v)| n == "x-accel-buffering" && v == "no"));
        attendre(&mut l, ": ping");
        l
    }

    /// Configure la bibliothèque du compte, analyse et rend l'identifiant du livre.
    pub fn bibliotheque(&self, c: &str) -> String {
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
pub fn chercher(l: &mut BufReader<TcpStream>, motif: &str) -> bool {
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

pub fn attendre(l: &mut BufReader<TcpStream>, motif: &str) {
    assert!(chercher(l, motif), "« {motif} » jamais reçu");
}

/// Valeurs correctes pour le compte qui sert à balayer les commandes.
pub struct Valables {
    pub fichier: String,
    pub dossier: String,
    pub cbl: String,
    pub extraction: String,
    /// Liste cible d'un déplacement.
    pub cible: String,
    pub requete: Value,
}

/// Arguments valables pour chaque nom d'argument du registre. Un nom inconnu fait échouer le test : une
/// commande nouvelle doit être balayée elle aussi.
pub fn argument(d: &Valables, commande: &str, nom: &str, liste: &str, livre: &str) -> Value {
    let livre_attendu = ["detail_livre", "ouvrir_livre", "lire_pages", "sonder_livre", "proposer_fichier"];
    match nom {
        "id" if livre_attendu.contains(&commande) => json!(livre),
        "id" if commande.ends_with("_theme") => json!("classique"),
        "id" | "glissee" => json!(liste),
        "cible" => json!(d.cible),
        "ids" | "livres" => json!([livre]),
        "chemin" => match commande {
            "ajouter_dossier" | "retirer_dossier" => json!(d.dossier),
            "analyser_cbl" | "importer_cbl" => json!(d.cbl),
            "exporter_cbl" => json!(format!("{}/export.cbl", d.extraction)),
            _ => json!(d.fichier),
        },
        "fichier" => json!(d.fichier),
        "dossier" if commande == "extraire_pages" => json!(d.extraction),
        "dossier" => json!(d.dossier),
        "requete" => d.requete.clone(),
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

/// `type_critere` → `typeCritere`.
pub fn camel(a: &str) -> String {
    let mut mots = a.split('_');
    let debut = mots.next().unwrap().to_string();
    mots.fold(debut, |s, m| s + &m[..1].to_uppercase() + &m[1..])
}
