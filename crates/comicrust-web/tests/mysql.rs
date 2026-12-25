//! Base commune : base MySQL de ComicRack partagée par les comptes (`docs/docker/API.md`, section 11).
//!
//! Avec `COMICRUST_TEST_MYSQL`, chaque test crée sa propre base (`…_test_web_…`) et la supprime. Sans cette
//! variable, seuls les tests sans serveur MySQL s'exécutent.

#![cfg(unix)]

#[path = "mysql/analyses.rs"]
mod analyses;
#[path = "mysql/autonome.rs"]
mod autonome;
mod commun;
#[path = "mysql/ecriture.rs"]
mod ecriture;
#[path = "commun/horloge.rs"]
mod horloge;
#[path = "mysql/migration.rs"]
mod migration;
#[path = "mysql/muet.rs"]
mod muet;
#[path = "mysql/protection.rs"]
mod protection;
#[path = "mysql/scripts.rs"]
mod scripts;

use comicrust_core::db::{test_mysql_url, DbConfig};
use comicrust_web::base_commune::secret::{Destinataire, Secrets};
use comicrust_web::commandes::{autorisee, AUTORISEES, REFUSEES_COMMUNE};
use comicrust_web::config::Delais;
use commun::*;
use mysql::prelude::Queryable;
use serde_json::{json, Map, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Mot de passe du compte MySQL de test (reconnaissable), cherché partout où il ne doit pas être.
static SECRET: LazyLock<String> = LazyLock::new(|| {
    let url = std::env::var("COMICRUST_TEST_MYSQL").unwrap_or_default();
    let cfg = DbConfig::from_connection_string(&url).unwrap_or_default();
    Some(cfg.password).filter(|m| m.len() > 5).unwrap_or_else(|| "MotDePasseFictif42;x".into())
});

const A: &str = "aaaaaaaa-0000-0000-0000-000000000001";
const B: &str = "aaaaaaaa-0000-0000-0000-000000000002";
const ABSENT: &str = "aaaaaaaa-0000-0000-0000-000000000003";
const SANS: &str = "aaaaaaaa-0000-0000-0000-000000000004";
const FICHE_SEULE: &str = "aaaaaaaa-0000-0000-0000-000000000005";
const DEMONTE: &str = "aaaaaaaa-0000-0000-0000-000000000006";
const TOUS: [&str; 6] = [A, B, ABSENT, SANS, FICHE_SEULE, DEMONTE];

fn fiche(id: &str, fichier: &str, reste: &str) -> String {
    let fichier = if fichier.is_empty() { String::new() } else { format!(r#" File="{fichier}""#) };
    let n = &id[id.len() - 1..];
    format!(
        r#"<?xml version="1.0"?><ComicBook Id="{id}"{fichier}><Series>Série {n}</Series><Number>{n}</Number>{reste}<Inconnu>gardé tel quel</Inconnu></ComicBook>"#
    )
}

/// Relais TCP vers MySQL, qui se coupe : simule un serveur arrêté puis revenu.
struct Relais {
    port: u16,
    ouvert: Arc<AtomicBool>,
    /// Connexions acceptées et gardées, plus rien ne passe.
    muet: Arc<AtomicBool>,
}

impl Relais {
    fn nouveau(vers: String) -> Relais {
        let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = ecoute.local_addr().unwrap().port();
        let ouvert = Arc::new(AtomicBool::new(true));
        let muet = Arc::new(AtomicBool::new(false));
        let (o, m) = (ouvert.clone(), muet.clone());
        std::thread::spawn(move || {
            for client in ecoute.incoming().flatten() {
                if !o.load(Ordering::SeqCst) {
                    continue; // fermée aussitôt
                }
                let Ok(serveur) = TcpStream::connect(&vers) else { continue };
                for (mut de, mut a) in [(client.try_clone().unwrap(), serveur.try_clone().unwrap()), (serveur, client)]
                {
                    let (o, m) = (o.clone(), m.clone());
                    std::thread::spawn(move || {
                        de.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
                        let mut t = [0u8; 16384];
                        while o.load(Ordering::SeqCst) {
                            if m.load(Ordering::SeqCst) {
                                std::thread::sleep(Duration::from_millis(20));
                                continue;
                            }
                            match de.read(&mut t) {
                                Ok(0) => break,
                                Ok(n) if a.write_all(&t[..n]).is_err() => break,
                                Ok(_) => {}
                                Err(e)
                                    if matches!(
                                        e.kind(),
                                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                                    ) => {}
                                Err(_) => break,
                            }
                        }
                        let _ = de.shutdown(std::net::Shutdown::Both);
                        let _ = a.shutdown(std::net::Shutdown::Both);
                    });
                }
            }
        });
        Relais { port, ouvert, muet }
    }

    fn couper(&self) {
        self.ouvert.store(false, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(200));
    }

    fn retablir(&self) {
        self.ouvert.store(true, Ordering::SeqCst);
    }
}

type Contenu = (Vec<(String, Option<i64>, Option<String>)>, Vec<(String, i64, i64)>, Vec<String>, Vec<(String, u64)>);

/// Base ComicRack jetable. Le compte MySQL de test y a **tous** les droits : la lecture seule doit venir du
/// serveur ComicRust, pas des droits MySQL.
struct Comicrack {
    conn: mysql::Conn,
    utilisateur: String,
    /// Compte sans droit de créer une base (CI) : tests l'un après l'autre dans la base donnée.
    partagee: Option<MutexGuard<'static, ()>>,
    base: String,
    /// Base vide, pour les tables de ComicRust : jamais dans celle de ComicRack. Absente sans droit de la créer.
    neuve: Option<String>,
    relais: Relais,
}

impl Comicrack {
    fn nouveau() -> Option<Comicrack> {
        let url = test_mysql_url("COMICRUST_TEST_MYSQL absent : test MySQL ignoré")?;
        let cfg = DbConfig::from_connection_string(&url).unwrap();
        static NUMERO: AtomicU32 = AtomicU32::new(0);
        let n = NUMERO.fetch_add(1, Ordering::SeqCst);
        let base = format!("comicrust_test_web_{}_{n}", std::process::id());
        let opts = mysql::OptsBuilder::new()
            .ip_or_hostname(Some(cfg.host.clone()))
            .tcp_port(cfg.port)
            .user(Some(cfg.user.clone()))
            .pass(Some(cfg.password.clone()))
            .prefer_socket(false);
        let mut conn = mysql::Conn::new(opts).unwrap();
        static PARTAGEE: Mutex<()> = Mutex::new(());
        let creee = conn.query_drop(format!("CREATE DATABASE {base} CHARACTER SET utf8mb4")).is_ok();
        let partagee = (!creee).then(|| PARTAGEE.lock().unwrap_or_else(PoisonError::into_inner));
        let base = if creee { base } else { cfg.database.clone() };
        let neuve = creee.then(|| format!("{base}_neuve"));
        if let Some(n) = &neuve {
            conn.query_drop(format!("CREATE DATABASE {n} CHARACTER SET utf8mb4")).unwrap();
        }
        for sql in [
            format!("USE {base}"),
            "DROP TABLE IF EXISTS comics, changes".into(),
            "CREATE TABLE changes (id varchar(40) not null primary key, update_counter bigint default 0, delete_counter bigint default 0)".into(),
            "CREATE TABLE comics (id varchar(40) not null primary key, update_counter bigint default 0, data mediumtext)".into(),
            "INSERT INTO changes VALUES ('00000000-0000-0000-0000-000000000000', 1, 0)".into(),
        ] {
            conn.query_drop(sql).unwrap();
        }
        let mut c = Comicrack {
            conn,
            utilisateur: cfg.user,
            partagee,
            base,
            neuve,
            relais: Relais::nouveau(format!("{}:{}", cfg.host, cfg.port)),
        };
        let lu = "<PageCount>3</PageCount><CurrentPage>1</CurrentPage><LastPageRead>1</LastPageRead>\
                  <Opened>2026-12-01T10:00:00+01:00</Opened><OpenCount>4</OpenCount><Missing>true</Missing>";
        for (id, f, reste) in [
            (A, r"\\serveur\Partage\serie\A.cbz", lu),
            (B, r"\\SERVEUR\partage\Prive\b.cbz", "<PageCount>3</PageCount><Writer>Auteur Reserve</Writer>"),
            (ABSENT, r"\\SERVEUR\partage\Serie\absent.cbz", "<PageCount>3</PageCount>"),
            (SANS, r"Z:\Ailleurs\d.cbz", "<PageCount>3</PageCount>"),
            (FICHE_SEULE, "", ""),
            (DEMONTE, r"\\SERVEUR\archives\f.cbz", "<PageCount>3</PageCount>"),
        ] {
            c.conn.exec_drop("INSERT INTO comics VALUES (?, 1, ?)", (id, fiche(id, f, reste))).unwrap();
        }
        Some(c)
    }

    /// Écriture comme le fait ComicRack.
    fn ecrire(&mut self, id: &str, xml: &str) {
        self.conn.query_drop("UPDATE changes SET update_counter = update_counter + 1").unwrap();
        self.conn
            .exec_drop(
                "INSERT INTO comics SELECT ?, update_counter, ? FROM changes \
                 ON DUPLICATE KEY UPDATE update_counter = VALUES(update_counter), data = VALUES(data)",
                (id, xml),
            )
            .unwrap();
    }

    fn supprimer(&mut self, id: &str) {
        self.conn.exec_drop("DELETE FROM comics WHERE id = ?", (id,)).unwrap();
        self.conn.query_drop("UPDATE changes SET delete_counter = delete_counter + 1").unwrap();
    }

    /// Tout le contenu, tables et sommes de contrôle comprises.
    fn tout(&mut self) -> Contenu {
        let sommes: Vec<(String, Option<u64>)> = self.conn.query("CHECKSUM TABLE comics, changes EXTENDED").unwrap();
        (
            self.conn.query("SELECT * FROM comics ORDER BY id").unwrap(),
            self.conn.query("SELECT * FROM changes").unwrap(),
            self.conn.query("SHOW TABLES").unwrap(),
            sommes.into_iter().map(|(t, s)| (t, s.unwrap())).collect(),
        )
    }

    fn connexion(&self) -> Value {
        json!({ "serveur": "127.0.0.1", "port": self.relais.port, "utilisateur": self.utilisateur,
                "motDePasse": SECRET.as_str(), "base": self.base })
    }

    fn neuve(&self) -> &str {
        self.neuve.as_deref().expect("base neuve")
    }

    /// Connexion à la base vide.
    fn connexion_neuve(&self) -> Value {
        let mut c = self.connexion();
        c["base"] = json!(self.neuve());
        c
    }
}

impl Drop for Comicrack {
    fn drop(&mut self) {
        if let Some(n) = &self.neuve {
            let _ = self.conn.query_drop(format!("DROP DATABASE IF EXISTS {n}"));
        }
        let _ = match self.partagee {
            None => self.conn.query_drop(format!("DROP DATABASE IF EXISTS {}", self.base)),
            Some(_) => self.conn.query_drop("DROP TABLE IF EXISTS comics, changes"),
        };
    }
}

fn comicdb(listes: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<ComicDatabase xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><Books /><ComicLists>{listes}</ComicLists></ComicDatabase>
"#
    )
}

fn liste(id: &str, nom: &str, livres: &[&str]) -> String {
    let ids: String = livres.iter().map(|l| format!("<guid>{l}</guid>")).collect();
    format!(r#"<Item xsi:type="ComicIdListItem" Id="{id}" Name="{nom}"><BookIds>{ids}</BookIds></Item>"#)
}

fn intelligente(id: &str, nom: &str, critere: &str, operateur: u32, valeur: &str) -> String {
    format!(
        r#"<Item xsi:type="ComicSmartListItem" Id="{id}" Name="{nom}"><Matchers><ComicBookMatcher xsi:type="{critere}" MatchOperator="{operateur}"><MatchValue>{valeur}</MatchValue></ComicBookMatcher></Matchers></Item>"#
    )
}

fn listes_de_base() -> String {
    comicdb(
        &(r#"<Item xsi:type="ComicLibraryListItem" Id="LIB" Name="Bibliothèque" />"#.to_string()
            + &liste("L-MIXTE", "Mixte", &[B, A, SANS])
            + &format!(
                r#"<Item xsi:type="ComicListItemFolder" Id="D-PRIVE" Name="Dossier Reserve"><Items>{}</Items></Item>"#,
                liste("L-PRIVE", "Liste Reservee", &[B])
            )
            + &intelligente("L-CHEMIN", "Partage", "ComicBookDirectoryMatcher", 1, r"\\SERVEUR\partage")
            + &intelligente("L-LUS", "Commencés", "ComicBookReadPercentageMatcher", 1, "0")),
    )
}

/// Serveur, base ComicRack, administrateur sur sa session.
struct Decor {
    b: Banc,
    cr: Comicrack,
    admin: String,
}

const MOTS_RESERVES: [&str; 5] = ["Auteur Reserve", "Reserve", "Prive/", B, "SERVEUR"];

fn decor() -> Option<Decor> {
    let cr = Comicrack::nouveau()?;
    let b = Banc::nouveau();
    for d in ["bd/Serie", "bd/Prive", "bd/demonte", "bd/comicrack"] {
        std::fs::create_dir(b.chemin(d)).unwrap();
    }
    cbz(Path::new(&b.chemin("bd/Serie/a.cbz")));
    cbz(Path::new(&b.chemin("bd/Prive/b.cbz")));
    std::fs::write(b.chemin("bd/comicrack/ComicDb.xml"), listes_de_base()).unwrap();
    let admin = b.admin();
    Some(Decor { b, cr, admin })
}

/// Comme [`decor`], avec une base vide pour ComicRust (droit de créer une base).
fn decor_neuf() -> Option<Decor> {
    decor().filter(|d| d.cr.neuve.is_some())
}

impl Decor {
    fn lignes(&self) -> Value {
        json!([{ "base": r"\\SERVEUR\partage", "dossier": self.b.chemin("bd") },
               { "base": r"\\serveur\archives", "dossier": self.b.chemin("bd/demonte") }])
    }

    fn demande(&self, revision: u64) -> Value {
        json!({ "revision": revision, "cible": "comicrack", "connexion": self.cr.connexion(), "ecriture": false,
                "comicdb": self.b.chemin("bd/comicrack/ComicDb.xml"), "ouverteAuxComptes": true,
                "correspondances": self.lignes() })
    }

    fn regler(&self) -> Value {
        self.b.ok(&self.admin, "base_definir", self.demande(0))
    }

    fn choisir(&self, c: &str, source: &str, avancement: &str) {
        self.b.ok(c, "base_choisir", json!({ "source": source, "avancement": avancement }));
        self.b.ok(c, "ouvrir_bibliotheque", json!({}));
    }

    /// Réglage fait, administrateur sur la base commune.
    fn commun(avancement: &str) -> Option<Decor> {
        let d = decor()?;
        d.regler();
        d.choisir(&d.admin, "commune", avancement);
        Some(d)
    }

    /// Compte limité à `bd/Serie`, sur la base commune.
    fn lea(&self) -> String {
        let lea = self.b.compte_partage(&self.admin, "lea", &["bd/Serie"]);
        self.choisir(&lea, "commune", "aucun");
        lea
    }
}

fn requete(liste: Option<&str>) -> Value {
    json!({ "tri": "serie", "sensTri": "asc", "debut": 0, "nombre": 100, "liste": liste })
}

fn livres(b: &Banc, c: &str, liste: Option<&str>) -> Vec<Value> {
    b.ok(c, "lister_livres", json!({ "requete": requete(liste) }))["livres"].as_array().unwrap().clone()
}

fn ids(b: &Banc, c: &str, liste: Option<&str>) -> Vec<String> {
    livres(b, c, liste).iter().map(|l| l["id"].as_str().unwrap().to_string()).collect()
}

fn livre(b: &Banc, c: &str, id: &str) -> Value {
    b.ok(c, "detail_livre", json!({ "id": id }))
}

/// Répète jusqu'à ce que `f` soit vrai.
fn attendre_que(quoi: &str, mut f: impl FnMut() -> bool) {
    let debut = Instant::now();
    while !f() {
        assert!(debut.elapsed() < Duration::from_secs(30), "jamais : {quoi}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn mcp(b: &Banc, jeton: &str, nom: &str, args: Value) -> String {
    let outil = if nom == "lister_commandes" {
        json!({ "name": nom })
    } else {
        json!({ "name": "executer_commande", "arguments": { "nom": nom, "arguments": args } })
    };
    let corps = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": outil });
    let auth = format!("Bearer {jeton}");
    let entetes = [("Authorization", auth.as_str()), ("Content-Type", "application/json")];
    let r = b.requete("POST", "/mcp", &entetes, corps.to_string().as_bytes());
    assert_eq!(r.statut, 200);
    r.json()["result"]["content"][0]["text"].as_str().unwrap().to_string()
}

fn jeton(b: &Banc, c: &str) -> String {
    b.ok(c, "jeton_creer", json!({ "libelle": "t" }))["jeton"].as_str().unwrap().to_string()
}

// ───────────────────────────── Sans serveur MySQL ─────────────────────────────

/// Enregistre une base commune sur un port fermé, choisie par `alice` et `lea`, puis redémarre.
fn injoignable() -> (Banc, String, String) {
    let b = Banc::nouveau();
    let admin = b.admin();
    b.compte_partage(&admin, "lea", &["bd"]);
    let serveur = Path::new(&b.chemin("data/serveur")).to_path_buf();
    let secrets = Secrets { cle_data: serveur.join("cle"), ..Default::default() };
    let pour = Destinataire { serveur: "127.0.0.1", port: 1, utilisateur: "lecteur_reserve" };
    let reglage = json!({ "revision": 3, "reglage": {
        "serveur": "127.0.0.1", "port": 1, "utilisateur": "lecteur_reserve", "base": "comics_test",
        "chiffre": secrets.chiffrer(&SECRET, &pour).unwrap(), "comicdb": null, "ouverte_aux_comptes": true,
        "correspondances": [{ "base": r"\\SERVEUR\partage", "dossier": b.chemin("bd") }] } });
    std::fs::write(serveur.join("base-commune.json"), reglage.to_string()).unwrap();
    for c in ["alice", "lea"] {
        std::fs::create_dir_all(b.profil(c)).unwrap();
        std::fs::write(b.profil(c).join("bibliotheque.json"), r#"{"source":"commune"}"#).unwrap();
    }
    let b = b.relancer();
    let c = |id| Banc::cookie(&b.connexion(id, MDP));
    let (admin, lea) = (c("alice"), c("lea"));
    (b, admin, lea)
}

#[test]
fn serveur_mysql_injoignable_au_demarrage() {
    let (b, admin, lea) = injoignable();
    assert_eq!(b.get("/sante", "").statut, 200);
    for (c, detail) in [(&admin, true), (&lea, false)] {
        let s = b.get("/api/session", c).json();
        assert_eq!(s["capacites"]["base"]["source"], "commune");
        for nom in ["ouvrir_bibliotheque", "relire_bibliotheque", "lister_dossiers", "arbre_listes"] {
            let r = b.cmd(c, nom, json!({}));
            assert_eq!((r.statut, r.entete("retry-after")), (503, Some("30")), "{nom} : {}", r.texte());
            assert_eq!(r.texte().contains("lecteur_reserve"), detail, "{nom} : {}", r.texte());
            assert!(!r.texte().contains(SECRET.as_str()));
        }
        assert_eq!(b.statut(c, "lister_livres", json!({ "requete": requete(None) })), 503);
        let e = b.ok(c, "etat_base", json!({}));
        assert_eq!((&e["enLigne"], &e["source"]), (&json!(false), &json!("comicrack-mysql")));
        assert_eq!(e["message"].as_str().unwrap().contains("lecteur_reserve"), detail, "{e}");
        // Le reste de l'application fonctionne, rien n'est ouvert à la place.
        b.ok(c, "lire_preferences_vue", json!({}));
        assert_eq!(b.statut(c, "configurer_premier_demarrage", json!({ "choix": { "mode": "autonome" } })), 403);
    }
    assert!(!b.profil("lea").join("comicrust.db").exists(), "pas de repli sur SQLite");
    let l = b.ok(&admin, "base_lire", json!({}));
    assert_eq!((&l["etat"]["enLigne"], &l["motDePasse"], &l["cle"]), (&json!(false), &json!("saisi"), &json!("data")));
    assert_eq!(b.statut(&admin, "base_apercu_chemins", json!({})), 503);
    // Choix personnel possible, et repris par l'écran de premier démarrage.
    b.ok(&lea, "base_choisir", json!({ "source": "personnelle", "avancement": "aucun" }));
    assert_eq!(b.ok(&lea, "capacites", json!({}))["base"]["source"], json!(null));
    assert_eq!(b.ok(&lea, "ouvrir_bibliotheque", json!({}))["premierDemarrage"], json!(true));
    b.bibliotheque(&lea);
    assert_eq!(b.ok(&lea, "capacites", json!({}))["base"]["source"], "personnelle");
    // Base commune injoignable : le choix n'est pas enregistré.
    let r = b.cmd(&lea, "base_choisir", json!({ "source": "commune", "avancement": "aucun" }));
    assert_eq!((r.statut, r.texte().as_str()), (503, "Bibliothèque commune injoignable."));
    assert_eq!(b.ok(&lea, "capacites", json!({}))["base"]["source"], "personnelle");
    assert_eq!(b.ok(&lea, "ouvrir_bibliotheque", json!({}))["nbLivres"], 1);
}

#[test]
fn droits_et_mcp_des_commandes_de_la_base() {
    let b = Banc::nouveau();
    let admin = b.admin();
    let lea = b.compte(&admin, "lea");
    let jeton = jeton(&b, &admin);
    let commandes = [
        "base_lire",
        "base_tester",
        "base_definir",
        "base_retirer",
        "base_apercu_chemins",
        "base_proposer_chemins",
        "base_controler_comicdb",
        "migration_apercu",
        "migration_lancer",
        "migration_etat",
        "migration_annuler",
        "migration_reprendre",
        "migration_oublier",
        "migration_avancement",
        "migration_basculer",
    ];
    let liste = mcp(&b, &jeton, "lister_commandes", json!({}));
    assert!(!liste.contains("base_choisir") && !liste.contains("migration_"));
    for nom in commandes.iter().chain(&["base_choisir"]) {
        assert!(!liste.contains(nom));
        assert_eq!(mcp(&b, &jeton, nom, json!({})), "403 : la base commune ne se règle pas par MCP.", "{nom}");
        assert_eq!(b.cmd("", nom, json!({})).statut, 401);
        if *nom != "base_choisir" {
            assert_eq!(b.statut(&lea, nom, json!({})), 403, "{nom}");
        }
    }
    assert_eq!(b.ok(&admin, "migration_etat", json!({})), json!(null));
    assert_eq!(b.statut(&admin, "base_inconnue", json!({})), 404);
    assert_eq!(b.statut(&admin, "configurer_mysql", json!({})), 501);
    let choix = |s: &str, a: &str| json!({ "source": s, "avancement": a });
    assert_eq!(b.statut(&lea, "base_choisir", choix("commune", "aucun")), 409, "rien n'est réglé");
    assert_eq!(b.statut(&lea, "base_choisir", choix("commune", "comicrack")), 403);
    assert_eq!(b.statut(&lea, "base_choisir", choix("ailleurs", "aucun")), 400);
    let l = b.ok(&admin, "base_lire", json!({}));
    assert_eq!((&l["configuree"], &l["revision"], &l["connexion"]), (&json!(false), &json!(0), &json!(null)));
    let c = b.ok(&lea, "capacites", json!({}))["base"].clone();
    assert_eq!((&c["source"], &c["choix"]), (&json!(null), &json!(["personnelle"])));
    // Une erreur nomme le champ, jamais sa valeur.
    let demande = |mdp: Value, port: Value| {
        let c = json!({ "serveur": "127.0.0.1", "port": port, "utilisateur": "u", "motDePasse": mdp, "base": "b" });
        b.cmd(&admin, "base_tester", json!({ "cible": "comicrack", "connexion": c }))
    };
    for r in [
        demande(json!([SECRET.as_str()]), json!(1)),
        demande(json!(SECRET.as_str()), json!(SECRET.as_str())),
        demande(json!(SECRET.as_str()), json!(1)),
    ] {
        assert!(r.statut == 400 && !r.texte().contains(SECRET.as_str()), "{} {}", r.statut, r.texte());
    }
    let r = b.post("/api/cmd/base_tester", &admin, &json!(SECRET.as_str()));
    assert!(r.statut == 400 && !r.texte().contains(SECRET.as_str()));
    let entetes = [("Cookie", admin.as_str()), ("Content-Type", "application/json"), ("X-ComicRust", "1")];
    let r = b.requete("POST", "/api/cmd/base_tester", &entetes, format!("{{\"motDePasse\":\"{}\"", *SECRET).as_bytes());
    assert!(r.statut == 400 && !r.texte().contains(SECRET.as_str()), "{}", r.texte());
}

/// Aucune connexion MySQL ne s'ouvre sans cadre dans le serveur, et le code n'en compose qu'à un endroit.
#[test]
fn aucune_connexion_sans_cadre() {
    let _b = Banc::nouveau();
    let nue =
        DbConfig { host: "127.0.0.1".into(), port: 1, user: "u".into(), database: "test".into(), ..Default::default() };
    for e in [
        comicrust_core::db::test_connection(&nue).unwrap_err().to_string(),
        comicrust_core::db::ComicDatabase::load(&nue, None).unwrap_err().to_string(),
        comicrust_core::db::fetch_records(&nue, &["x".into()]).unwrap_err().to_string(),
        comicrust_core::db::delete_books(&nue, &["x".into()]).unwrap_err().to_string(),
        comicrust_core::store::Store::open(&comicrust_core::store::StoreConfig::MySql(nue.clone()))
            .err()
            .unwrap()
            .to_string(),
    ] {
        assert!(e.contains("aucun cadre défini"), "{e}");
    }
    fn parcourir(d: &Path, voir: &mut dyn FnMut(&Path, String)) {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                parcourir(&p, voir);
            } else if p.extension().is_some_and(|e| e == "rs") {
                voir(&p, std::fs::read_to_string(&p).unwrap());
            }
        }
    }
    let racine = Path::new(env!("CARGO_MANIFEST_DIR"));
    parcourir(&racine.join("src"), &mut |p, t| {
        let n = t.matches("DbConfig {").count() - t.matches("-> DbConfig {").count();
        let attendu = usize::from(p.ends_with("base_commune/mod.rs"));
        assert_eq!(n, attendu, "{} : connexion composée hors de `connexion`", p.display());
        assert!(!t.contains("from_connection_string"), "{}", p.display());
        // Toujours à partir de `connexion` ou d'`en_ecriture`, dans ce module seulement.
        let permis = p.parent().is_some_and(|d| d.ends_with("base_commune"));
        assert!(permis || !t.contains("StoreConfig::MySql"), "{}", p.display());
    });
    parcourir(&racine.join("../comicrust-core/src"), &mut |p, t| {
        if !p.ends_with("db/mod.rs") {
            assert!(!t.contains("Conn::new("), "{} : connexion MySQL hors de `connect`", p.display());
        }
    });
}

// ───────────────────────────── Réglage ─────────────────────────────

#[test]
fn reglage_test_apercu_et_proposition() {
    let Some(mut d) = decor() else { return };
    let avant = d.cr.tout();
    let (b, admin) = (&d.b, d.admin.as_str());
    let connexion = d.cr.connexion();
    let t = b.ok(admin, "base_tester", json!({ "cible": "comicrack", "connexion": connexion }));
    assert_eq!((&t["nbLivres"], &t["chemins"], &t["schema"]), (&json!(6), &json!("windows"), &json!("present")));
    assert_eq!(t["prefixes"][0]["livres"], 3, "{t}");
    let t = b.ok(admin, "base_tester", json!({ "cible": "autonome", "connexion": connexion }));
    assert_eq!((&t["nbLivres"], &t["schema"]), (&json!(0), &json!("comicrack")), "reconnue, et rien n'y est créé");

    let p = b.ok(admin, "base_proposer_chemins", json!({ "cible": "comicrack", "connexion": connexion }));
    assert!(p["restes"].as_array().unwrap().iter().any(|r| r["base"] == "Z:\\"), "{p}");
    let a = json!({ "cible": "comicrack", "connexion": connexion, "correspondances": d.lignes() });
    let a = b.ok(admin, "base_apercu_chemins", a);
    assert_eq!(
        (&a["total"], &a["sansFichier"], &a["couverts"], &a["sansCorrespondance"]),
        (&json!(6), &json!(1), &json!(4), &json!(1))
    );
    assert_eq!((&a["trouves"], &a["absents"], &a["complet"]), (&json!(2), &json!(1), &json!(false)));
    assert_eq!(b.statut(admin, "base_apercu_chemins", json!({ "correspondances": d.lignes() })), 409, "sans connexion");
    assert_eq!(b.ok(admin, "base_lire", json!({}))["configuree"], json!(false), "rien d'enregistré");

    // Refus : rien n'est enregistré.
    let avec = |champ: &str, v: Value| {
        let mut x = d.demande(0);
        x[champ] = v;
        let r = b.cmd(admin, "base_definir", x);
        assert!(!r.texte().contains(SECRET.as_str()), "{}", r.texte());
        r.statut
    };
    std::fs::write(b.chemin("bd/tronque.xml"), &listes_de_base()[..400]).unwrap();
    assert_eq!(avec("ecriture", json!(true)), 400, "non confirmée");
    assert_eq!(avec("revision", json!(7)), 409);
    assert_eq!(avec("comicdb", json!(b.chemin("dehors/ComicDb.xml"))), 403);
    assert_eq!(avec("comicdb", json!(b.chemin("bd/absent.xml"))), 400);
    assert_eq!(avec("comicdb", json!(b.chemin("bd/tronque.xml"))), 400);
    let ligne = |base: &str, d: &str| json!([{ "base": base, "dossier": b.chemin(d) }]);
    assert_eq!(avec("correspondances", ligne(r"\\SERVEUR\partage", "dehors")), 403);
    assert_eq!(avec("correspondances", ligne(r"\\SERVEUR", "bd")), 400);
    let mut mauvaise = connexion.clone();
    mauvaise["base"] = json!("information_schema");
    assert_eq!(avec("connexion", mauvaise), 400, "pas de table comics");
    assert_eq!(b.ok(admin, "base_lire", json!({}))["configuree"], json!(false));

    // Copie contrôlée dès son choix, sans rien enregistrer.
    let controler = |f: &str| b.cmd(admin, "base_controler_comicdb", json!({ "chemin": b.chemin(f) }));
    let c = controler("bd/comicrack/ComicDb.xml").json();
    assert!(c["listes"] == 6 && c["modifie"].is_string(), "{c}");
    let refus = ["bd/tronque.xml", "bd/absent.xml", "dehors/ComicDb.xml"].map(|f| controler(f).statut);
    assert_eq!(refus, [400, 400, 403]);

    let l = d.regler();
    assert_eq!(l["ecriturePossible"], json!(true));
    assert_eq!((&l["revision"], &l["motDePasse"], &l["ecriture"]), (&json!(1), &json!("saisi"), &json!(false)));
    assert_eq!((&l["etat"]["enLigne"], &l["etat"]["nbLivres"]), (&json!(true), &json!(6)));
    assert!(l["comicdb"]["modifie"].is_string() && l["comicdb"]["present"] == json!(true), "{l}");
    assert_eq!(l["connexion"].get("motDePasse"), None);
    let f = std::fs::metadata(b.chemin("data/serveur/base-commune.json")).unwrap();
    assert_eq!(f.permissions().mode() & 0o777, 0o600);
    // Mot de passe repris pour la même connexion, pas pour une autre.
    let mut suite = d.demande(1);
    suite["connexion"].as_object_mut().unwrap().remove("motDePasse");
    assert_eq!(b.ok(admin, "base_definir", suite.clone())["revision"], 2);
    suite["revision"] = json!(2);
    suite["connexion"]["utilisateur"] = json!("autre");
    assert_eq!(b.statut(admin, "base_definir", suite), 400);
    assert_eq!(b.statut(admin, "base_retirer", json!({ "revision": 1 })), 409);

    // Relu après un redémarrage.
    let Decor { b, cr, .. } = d;
    let b = b.relancer();
    let admin = Banc::cookie(&b.connexion("alice", MDP));
    assert_eq!(b.ok(&admin, "base_lire", json!({}))["etat"]["enLigne"], json!(true));
    d = Decor { b, cr, admin };
    d.choisir(&d.admin, "commune", "aucun");
    assert_eq!(ids(&d.b, &d.admin, None).len(), 6);
    assert_eq!(d.cr.tout(), avant, "base identique");
}

/// Fichier secret : prioritaire, relu à chaque connexion, pour un seul serveur.
#[test]
fn mot_de_passe_par_fichier_secret() {
    let Some(cr) = Comicrack::nouveau() else { return };
    let b = Banc::regle(Delais::default(), |r, c| {
        c.mysql_mot_de_passe_fichier = Some(r.join("secret-mysql"));
        c.mysql_serveur = std::fs::read_to_string(r.join("serveur-mysql")).ok();
    });
    std::fs::write(b.chemin("secret-mysql"), format!("{}\n", *SECRET)).unwrap();
    std::fs::write(b.chemin("serveur-mysql"), format!("127.0.0.1:{}", cr.relais.port)).unwrap();
    let admin = b.admin();
    let b = b.relancer();
    let admin = {
        let _ = admin;
        Banc::cookie(&b.connexion("alice", MDP))
    };
    let mut c = cr.connexion();
    let demande = |c: &Value, revision: u64| {
        json!({ "revision": revision, "cible": "comicrack", "connexion": c, "ecriture": false, "comicdb": null,
                "ouverteAuxComptes": false, "correspondances": [] })
    };
    assert_eq!(b.statut(&admin, "base_definir", demande(&c, 0)), 400, "saisi en plus du fichier");
    c.as_object_mut().unwrap().remove("motDePasse");
    let mut ailleurs = c.clone();
    ailleurs["serveur"] = json!("localhost");
    let r = b.cmd(&admin, "base_definir", demande(&ailleurs, 0));
    assert!(r.statut == 400 && r.texte().contains("n'est envoyé qu'au serveur"), "{}", r.texte());
    let l = b.ok(&admin, "base_definir", demande(&c, 0));
    assert_eq!((&l["motDePasse"], &l["cle"]), (&json!("fichier"), &json!(null)));
    assert_eq!(l["serveurImpose"], json!({ "serveur": "127.0.0.1", "port": cr.relais.port }));
    b.ok(&admin, "base_choisir", json!({ "source": "commune", "avancement": "aucun" }));
    b.ok(&admin, "ouvrir_bibliotheque", json!({}));
    // Fichier remplacé (mot de passe changé) : relu à la connexion suivante, sans redémarrer.
    let en_ligne = |c: &Value| c["enLigne"] == json!(true);
    std::fs::write(b.chemin("secret-mysql"), "MauvaisMotDePasse43").unwrap();
    cr.relais.couper();
    assert!(!en_ligne(&b.ok(&admin, "reessayer_base", json!({}))));
    cr.relais.retablir();
    let e = b.ok(&admin, "reessayer_base", json!({}));
    assert!(!en_ligne(&e) && !e.to_string().contains("Passe43"), "{e}");
    std::fs::write(b.chemin("secret-mysql"), SECRET.as_str()).unwrap();
    b.ok(&admin, "reessayer_base", json!({}));
    assert!(en_ligne(&b.ok(&admin, "reessayer_base", json!({}))));
    for f in ["data/serveur/base-commune.json", "data/comptes.json"] {
        let t = std::fs::read_to_string(b.chemin(f)).unwrap();
        assert!(!t.contains(SECRET.as_str()) && !t.contains("Passe43"));
    }
    assert!(!Path::new(&b.chemin("data/serveur/cle")).exists(), "pas de clé inutile");
}

// ───────────────────────────── Livres, listes, périmètre ─────────────────────────────

#[test]
fn etats_des_livres_et_perimetre() {
    let Some(d) = Decor::commun("aucun") else { return };
    let (b, admin) = (&d.b, d.admin.as_str());
    let lea = d.lea();
    assert_eq!(ids(b, admin, None), TOUS);
    let l = |id: &str| livre(b, admin, id);
    assert_eq!(l(A)["fichier"], json!(b.chemin("bd/Serie/a.cbz")), "nom réel du disque");
    assert_eq!(
        (&l(A)["fichierPresent"], &l(A)["manquant"]),
        (&json!(true), &json!(false)),
        "marque de ComicRack ignorée"
    );
    assert_eq!((&l(ABSENT)["manquant"], &l(ABSENT)["fichierPresent"]), (&json!(true), &json!(false)));
    assert_eq!((&l(DEMONTE)["manquant"], &l(DEMONTE)["fichierPresent"]), (&json!(false), &json!(false)));
    assert_eq!((&l(SANS)["sansCorrespondance"], &l(SANS)["fichier"]), (&json!(true), &json!(r"Z:\Ailleurs\d.cbz")));
    assert_eq!(l(A).get("sansCorrespondance"), None);
    let resume = livres(b, admin, None);
    assert_eq!(resume.iter().filter(|l| l["sansCorrespondance"] == json!(true)).count(), 1);
    for (id, ouvrir, couverture) in [(A, 200, 200), (ABSENT, 404, 404), (DEMONTE, 503, 404), (SANS, 403, 404)] {
        assert_eq!(b.statut(admin, "ouvrir_livre", json!({ "id": id })), ouvrir, "{id}");
        assert_eq!(b.statut(admin, "lire_pages", json!({ "id": id })), ouvrir, "{id}");
        assert_eq!(b.couverture(admin, id).statut, couverture, "{id}");
    }
    let sonde = |id: &str| b.ok(admin, "sonder_livre", json!({ "id": id }))["etat"].clone();
    assert_eq!(
        (sonde(A), sonde(ABSENT), sonde(DEMONTE)),
        (json!("present"), json!("introuvable"), json!("volumeInjoignable"))
    );
    // Listes, critères de chemin en forme de la base compris.
    assert_eq!(ids(b, admin, Some("L-MIXTE")), [B, A, SANS].map(String::from).to_vec().tap_trie());
    assert_eq!(ids(b, admin, Some("L-CHEMIN")), [A, B, ABSENT]);
    let etat = b.ok(admin, "etat_listes", json!({}));
    assert_eq!((&etat["modifiable"], &etat["comicrackLance"]), (&json!(false), &json!(false)));
    assert!(etat["chemin"].is_string() && etat["modifie"].is_string(), "{etat}");

    // Compte limité à bd/Serie.
    assert_eq!(ids(b, &lea, None), [A, ABSENT]);
    let arbre = b.ok(&lea, "arbre_listes", json!({}));
    let noms: Vec<&str> = arbre["listes"].as_array().unwrap().iter().map(|l| l["nom"].as_str().unwrap()).collect();
    assert_eq!(noms, ["Bibliothèque", "Mixte", "Partage"], "ni liste réservée, ni liste vide");
    assert!(arbre["etat"].get("chemin").is_none() && arbre["etat"]["modifie"].is_string());
    let jauges = b.cmd(&lea, "jauges_listes", json!({})).texte();
    assert!(jauges.contains("l-mixte") && !jauges.to_lowercase().contains("prive"), "{jauges}");
    let inconnue = |id: &str| b.cmd(&lea, "lister_livres", json!({ "requete": requete(Some(id)) }));
    let (r, n) = (inconnue("L-PRIVE"), inconnue("L-NEANT"));
    assert_eq!((r.statut, r.texte().replace("l-prive", "")), (n.statut, n.texte().replace("l-neant", "")));
    for id in [B, SANS, FICHE_SEULE, DEMONTE] {
        assert_eq!(b.statut(&lea, "detail_livre", json!({ "id": id })), 403, "{id}");
        assert_eq!(b.statut(&lea, "ouvrir_livre", json!({ "id": id })), 403, "{id}");
        assert_eq!(b.couverture(&lea, id).statut, 403);
    }
    assert_eq!(b.statut(&lea, "ouvrir_fichier", json!({ "chemin": b.chemin("bd/Prive/b.cbz") })), 403);

    // Lien qui sort du dossier de la ligne : jamais ouvert, même par un administrateur.
    std::fs::remove_file(b.chemin("bd/Serie/a.cbz")).unwrap();
    std::os::unix::fs::symlink(b.chemin("dehors/secret.cbz"), b.chemin("bd/Serie/a.cbz")).unwrap();
    for c in [admin, &lea] {
        assert!([403, 404].contains(&b.statut(c, "ouvrir_livre", json!({ "id": A }))));
        assert!([403, 404].contains(&b.couverture(c, A).statut));
    }
    // Revenu, puis fichier absent arrivé : la vérification le voit, pour tous les comptes.
    std::fs::remove_file(b.chemin("bd/Serie/a.cbz")).unwrap();
    cbz(Path::new(&b.chemin("bd/Serie/a.cbz")));
    cbz(Path::new(&b.chemin("bd/Serie/Absent.cbz")));
    assert_eq!(b.statut(&lea, "verifier_manquants", json!({})), 403);
    let v = b.ok(admin, "verifier_manquants", json!({}));
    assert_eq!((&v["presents"], &v["manquants"], &v["indetermines"]), (&json!(3), &json!(0), &json!(2)), "{v}");
    assert_eq!(v["injoignables"][0]["livres"], 1);
    attendre_que("livre retrouvé pour lea", || livre(b, &lea, ABSENT)["manquant"] == json!(false));
    assert_eq!(b.statut(&lea, "ouvrir_livre", json!({ "id": ABSENT })), 200);
}

trait Trie {
    fn tap_trie(self) -> Self;
}
impl Trie for Vec<String> {
    fn tap_trie(mut self) -> Self {
        self.sort();
        self
    }
}

/// Toutes les commandes du registre, avec des arguments valables, par chaque type de compte : la base reste
/// identique octet pour octet, rien de réservé ni de secret ne sort.
#[test]
fn aucune_commande_ne_change_la_base_ni_ne_trahit_un_secret() {
    let Some(mut d) = Decor::commun("comicrack") else { return };
    let lea = d.lea();
    let copieur = {
        let args = json!({ "identifiant": "bob", "motDePasse": MDP, "admin": true });
        d.b.ok(&d.admin, "compte_creer", args);
        Banc::cookie(&d.b.connexion("bob", MDP))
    };
    d.choisir(&copieur, "commune", "aucun");
    let avant = d.cr.tout();
    let comicdb = std::fs::read(d.b.chemin("bd/comicrack/ComicDb.xml")).unwrap();
    let b = &d.b;
    std::fs::write(
        b.chemin("bd/Serie/tout.cbl"),
        format!(r#"<?xml version="1.0"?><ReadingList><Name>x</Name><Books><Book Series="Série 1" Number="1"><Id>{A}</Id></Book></Books></ReadingList>"#),
    )
    .unwrap();
    let mut essais = 0;
    for (qui, c, sous) in
        [("alice", &d.admin, "extraction"), ("bob", &copieur, "extraction"), ("lea", &lea, "extraction/lea")]
    {
        let jeton = jeton(b, c);
        let restreint = qui == "lea";
        for (tour, livre) in [A, ABSENT].into_iter().enumerate() {
            let v = Valables {
                fichier: b.chemin("bd/Serie/a.cbz"),
                dossier: b.chemin("bd/Serie"),
                cbl: b.chemin("bd/Serie/tout.cbl"),
                extraction: b.chemin(sous),
                cible: "L-CHEMIN".into(),
                requete: requete(Some("L-MIXTE")),
            };
            for nom in AUTORISEES.iter().chain(comicrust_web::commandes::ECRITURE_BIBLIOTHEQUE) {
                let args: Map<String, Value> = autorisee(nom)
                    .map(|x| x.arguments.iter().map(|a| (camel(a), argument(&v, nom, a, "L-MIXTE", livre))).collect())
                    .unwrap_or_default();
                let args = Value::Object(args);
                let textes = if tour == 0 {
                    let r = b.cmd(c, nom, args.clone());
                    if REFUSEES_COMMUNE.contains(nom) {
                        assert_eq!(r.statut, 403, "{qui} {nom} : {}", r.texte());
                        assert_eq!(r.texte(), comicrust_core::db::LECTURE_SEULE);
                    }
                    assert!(r.statut < 500 || r.statut == 500 && !r.texte().contains("MySQL"), "{nom} {}", r.texte());
                    r.texte()
                } else {
                    mcp(b, &jeton, nom, args)
                };
                essais += 1;
                assert!(!textes.contains(SECRET.as_str()), "{qui} {nom}");
                if restreint {
                    for m in MOTS_RESERVES.iter().chain(&[d.cr.base.as_str(), d.cr.utilisateur.as_str()]) {
                        assert!(!textes.contains(m), "{qui} {nom} : {m} dans {textes}");
                    }
                }
            }
        }
    }
    assert!(essais > 500, "{essais}");
    // Lecture d'un livre jusqu'au bout.
    for c in [&d.admin, &copieur, &lea] {
        let o = b.ok(c, "ouvrir_livre", json!({ "id": A }));
        b.ok(c, "enregistrer_avancement", json!({ "jeton": o["jeton"], "page": 2, "termine": true }));
        b.ok(c, "fermer_livre", json!({ "jeton": o["jeton"] }));
        b.ok(c, "relire_bibliotheque", json!({}));
    }
    assert_eq!(std::fs::read(b.chemin("bd/comicrack/ComicDb.xml")).unwrap(), comicdb);
    // Aucun fichier de /data ne contient le mot de passe.
    let mut fichiers = 0;
    let mut a_voir = vec![Path::new(&b.chemin("data")).to_path_buf()];
    while let Some(p) = a_voir.pop() {
        for e in std::fs::read_dir(p).unwrap().flatten() {
            if e.path().is_dir() {
                a_voir.push(e.path());
            } else {
                fichiers += 1;
                let o = std::fs::read(e.path()).unwrap();
                assert!(!o.windows(SECRET.len()).any(|w| w == SECRET.as_bytes()), "{}", e.path().display());
            }
        }
    }
    assert!(fichiers > 5);
    assert_eq!(d.cr.tout(), avant, "base identique octet pour octet");
}

// ───────────────────────────── ComicRack ouvert, listes remplacées ─────────────────────────────

#[test]
fn modifications_de_comicrack_vues_par_tous_les_comptes() {
    let Some(mut d) = Decor::commun("aucun") else { return };
    let lea = d.lea();
    let mut flux = d.b.flux(&lea);
    let neuf = "aaaaaaaa-0000-0000-0000-000000000007";
    cbz(Path::new(&d.b.chemin("bd/Serie/neuf.cbz")));
    d.cr.ecrire(neuf, &fiche(neuf, r"\\SERVEUR\partage\serie\NEUF.cbz", ""));
    d.cr.ecrire(ABSENT, &fiche(ABSENT, r"\\SERVEUR\partage\Prive\b.cbz", ""));
    d.cr.supprimer(FICHE_SEULE);
    attendre(&mut flux, "event: bibliotheque-modifiee");
    let b = &d.b;
    attendre_que("vue de lea", || ids(b, &lea, None) == [A, neuf]);
    attendre_que("vue de l'administrateur", || !ids(b, &d.admin, None).contains(&FICHE_SEULE.to_string()));
    assert_eq!(livre(b, &lea, neuf)["fichier"], json!(b.chemin("bd/Serie/neuf.cbz")));
    assert_eq!(b.statut(&lea, "detail_livre", json!({ "id": ABSENT })), 403, "sorti de ses dossiers");

    // Copie de ComicDb.xml remplacée : d'abord incomplète, puis entière.
    let comicdb_xml = b.chemin("bd/comicrack/ComicDb.xml");
    let date = |c: &str| b.ok(c, "etat_listes", json!({}))["modifie"].clone();
    let ancienne = date(&lea);
    let nouvelle = comicdb(&liste("L-NEUVE", "Neuve", &[neuf, A]));
    std::thread::sleep(Duration::from_millis(1100));
    std::fs::write(&comicdb_xml, &nouvelle[..nouvelle.len() - 40]).unwrap();
    attendre_que("copie incomplète signalée", || b.ok(&d.admin, "etat_listes", json!({}))["erreur"].is_string());
    let e = b.ok(&lea, "etat_listes", json!({}));
    assert!(!e["erreur"].as_str().unwrap().contains("comicrack"), "{e}");
    assert_eq!(
        (date(&lea), ids(b, &lea, Some("L-MIXTE"))),
        (ancienne.clone(), vec![A.to_string()]),
        "dernière version gardée"
    );
    std::fs::remove_file(&comicdb_xml).unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    assert_eq!(ids(b, &lea, Some("L-MIXTE")), [A], "fichier absent un instant");
    std::fs::write(&comicdb_xml, &nouvelle).unwrap();
    attendre(&mut flux, "event: listes-modifiees");
    assert_eq!(ids(b, &lea, Some("L-NEUVE")), [A, neuf]);
    let e = b.ok(&lea, "etat_listes", json!({}));
    assert!(e.get("erreur").is_none() && e["modifie"] != ancienne, "{e}");
}

// ───────────────────────────── Avancement ─────────────────────────────

fn lire_jusqu_a(b: &Banc, c: &str, id: &str, page: u32) {
    let o = b.ok(c, "ouvrir_livre", json!({ "id": id }));
    b.ok(c, "enregistrer_avancement", json!({ "jeton": o["jeton"], "page": page, "termine": false }));
    b.ok(c, "fermer_livre", json!({ "jeton": o["jeton"] }));
}

#[test]
fn avancement_propre_a_chaque_compte() {
    let Some(mut d) = Decor::commun("comicrack") else { return };
    let lea = d.lea();
    let avant = d.cr.tout();
    let b = &d.b;
    let bob = {
        b.ok(&d.admin, "compte_creer", json!({ "identifiant": "bob", "motDePasse": MDP, "admin": true }));
        Banc::cookie(&b.connexion("bob", MDP))
    };
    let r = b.cmd(&bob, "base_choisir", json!({ "source": "commune", "avancement": "comicrack" }));
    assert_eq!(r.statut, 409, "{}", r.texte());
    d.choisir(&bob, "commune", "aucun");
    let page = |c: &str| livre(b, c, A)["pageLue"].clone();
    assert_eq!((page(&d.admin), page(&bob), page(&lea)), (json!(2), json!(null), json!(null)));
    assert_eq!(b.ok(&d.admin, "capacites", json!({}))["base"]["suitComicrack"], json!(true));
    assert_eq!(ids(b, &d.admin, Some("L-LUS")), [A], "liste intelligente selon le compte");
    assert!(ids(b, &bob, Some("L-LUS")).is_empty());
    assert_eq!(livre(b, &lea, A).get("derniereLecture"), None);

    // Lu ici : seul ce compte change.
    b.ok(&lea, "marquer_lecture", json!({ "ids": [A, ABSENT], "lu": true }));
    assert_eq!((&livre(b, &lea, A)["lu"], &livre(b, &bob, A)["lu"]), (&json!(true), &json!(false)));
    let r = b.ok(&lea, "annuler_derniere_action", json!({}));
    assert_eq!(r["ok"], json!(true), "{r}");
    assert_eq!(livre(b, &lea, A)["lu"], json!(false));
    lire_jusqu_a(b, &bob, A, 1);
    assert_eq!((page(&bob), page(&lea)), (json!(2), json!(null)));
    b.ok(&bob, "relire_bibliotheque", json!({}));
    assert_eq!(page(&bob), json!(2), "gardé");
    b.ok(&d.admin, "marquer_lecture", json!({ "ids": [A], "lu": false }));
    assert_eq!(page(&d.admin), json!(null), "non lu ici, bien que lu dans ComicRack");
    assert_eq!(d.cr.tout(), avant, "ComicRack ne voit rien");

    // Lu ensuite dans ComicRack : seul le compte qui le suit le voit.
    let xml = fiche(A, r"\\serveur\Partage\serie\A.cbz", "<PageCount>3</PageCount><CurrentPage>2</CurrentPage><LastPageRead>2</LastPageRead><Opened>2026-12-24T10:00:00+01:00</Opened>");
    d.cr.ecrire(A, &xml);
    let b = &d.b;
    let debut = Instant::now();
    while livre(b, &d.admin, A)["lu"] != json!(true) {
        if debut.elapsed() > Duration::from_secs(30) {
            // Échec rare et inexpliqué : de quoi en trouver la cause.
            let sql = "SELECT id, update_counter, data FROM comics WHERE id = ?";
            let ligne: Option<(String, i64, String)> = d.cr.conn.exec_first(sql, (A,)).unwrap();
            let changes: Vec<(i64, i64)> =
                d.cr.conn.query("SELECT update_counter, delete_counter FROM changes").unwrap();
            panic!(
                "lecture dans ComicRack jamais vue après {:?}\nlivre : {}\nbase : {}\ncapacités : {}\nMySQL : {changes:?} {ligne:?}\n\
                 date : {}",
                debut.elapsed(),
                livre(b, &d.admin, A),
                b.ok(&d.admin, "etat_base", json!({})),
                b.ok(&d.admin, "capacites", json!({}))["base"],
                comicrust_core::scanner::now_iso(),
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!((&livre(b, &lea, A)["lu"], &livre(b, &bob, A)["lu"]), (&json!(false), &json!(false)));

    // Déclaration rendue, puis reprise par un autre ; compte supprimé : place libérée.
    d.choisir(&d.admin, "commune", "aucun");
    d.choisir(&bob, "commune", "comicrack");
    assert_eq!(livre(b, &bob, A)["lu"], json!(true));
    b.ok(&d.admin, "compte_supprimer", json!({ "identifiant": "bob" }));
    d.choisir(&d.admin, "commune", "comicrack");
}

/// Base personnelle (données de la 0.2.0), base commune, et retour : rien n'est perdu d'un côté ni de l'autre.
#[test]
fn de_la_base_personnelle_a_la_commune_et_retour() {
    let Some(d) = decor() else { return };
    let (b, admin) = (&d.b, d.admin.as_str());
    b.bibliotheque(admin);
    let perso = ids(b, admin, None);
    assert_eq!(perso.len(), 3);
    let liste_perso =
        b.ok(admin, "creer_liste", json!({ "demande": { "type": "lecture", "nom": "À moi", "livres": perso } }));
    let id_liste = liste_perso["creee"].as_str().unwrap().to_string();
    let serie_a =
        livres(b, admin, None).into_iter().find(|l| l["fichier"].as_str().unwrap().ends_with("Serie/a.cbz")).unwrap();
    let id_perso = serie_a["id"].as_str().unwrap().to_string();
    lire_jusqu_a(b, admin, &id_perso, 1);
    let c = b.ok(admin, "capacites", json!({}))["base"].clone();
    assert_eq!(
        (&c["source"], &c["modifiable"], &c["choix"]),
        (&json!("personnelle"), &json!(true), &json!(["personnelle"]))
    );

    // Un profil de la 0.2.0 n'a pas le fichier de choix : il reste sur sa base.
    assert!(!b.profil("alice").join("bibliotheque.json").exists() || c["source"] == "personnelle");
    d.regler();
    assert_eq!(ids(b, admin, None), perso, "personne n'est basculé d'office");
    let ouvert = b.ok(admin, "ouvrir_livre", json!({ "id": id_perso }));
    let mut flux = b.flux(admin);
    d.choisir(admin, "commune", "personnelle");
    attendre(&mut flux, "event: bibliotheque-remplacee");
    let page = format!("/api/page/{}/0", ouvert["jeton"].as_str().unwrap());
    assert_eq!(b.get(&page, admin).statut, 404, "livre fermé");
    assert_eq!(ids(b, admin, None), TOUS);
    assert_eq!(livre(b, admin, A)["pageLue"], json!(2), "avancement repris par fichier");
    let c = b.ok(admin, "capacites", json!({}))["base"].clone();
    assert_eq!(
        (&c["source"], &c["cible"], &c["modifiable"], &c["analyse"]),
        (&json!("commune"), &json!("comicrack"), &json!(false), &json!(false))
    );
    assert!(c["motif"].is_string());
    let conf = b.ok(admin, "configuration_biblio", json!({}));
    assert_eq!(
        (&conf["mode"], &conf["baseSqlitePresente"]),
        (&json!("comicrack"), &json!(true)),
        "sa base personnelle"
    );
    b.ok(admin, "marquer_lecture", json!({ "ids": [A], "lu": true }));

    d.choisir(admin, "personnelle", "personnelle");
    assert_eq!(ids(b, admin, None), perso);
    assert_eq!(ids(b, admin, Some(&id_liste)).len(), 3, "listes gardées");
    assert_eq!(livre(b, admin, &id_perso)["lu"], json!(true), "avancement rendu");
    assert_eq!(b.ok(admin, "ajouter_dossier", json!({ "chemin": b.chemin("bd/Serie") })).as_array().unwrap().len(), 2);
    d.choisir(admin, "commune", "aucun");
    assert_eq!(livre(b, admin, A)["lu"], json!(true), "avancement commun gardé");

    // Fermée aux comptes, puis retirée.
    let lea = d.lea();
    let mut demande = d.demande(1);
    demande["ouverteAuxComptes"] = json!(false);
    b.ok(admin, "base_definir", demande);
    let r = b.cmd(&lea, "ouvrir_bibliotheque", json!({}));
    assert_eq!((r.statut, r.texte().as_str()), (403, "La bibliothèque commune n'est plus ouverte aux comptes."));
    assert_eq!(b.statut(&lea, "lister_livres", json!({ "requete": requete(None) })), 403);
    assert_eq!(b.ok(&lea, "configuration_biblio", json!({}))["baseSqlitePresente"], json!(false));
    let c = b.ok(&lea, "capacites", json!({}))["base"].clone();
    assert_eq!((&c["source"], &c["choix"]), (&json!("commune"), &json!(["personnelle"])));
    assert_eq!(b.statut(&lea, "base_choisir", json!({ "source": "commune", "avancement": "aucun" })), 403);
    assert_eq!(ids(b, admin, None), TOUS);
    b.ok(admin, "base_retirer", json!({ "revision": 2 }));
    for c in [admin, &lea] {
        assert_eq!(b.ok(c, "capacites", json!({}))["base"]["source"], json!(null));
        assert_eq!(b.ok(c, "ouvrir_bibliotheque", json!({}))["premierDemarrage"], json!(true));
    }
    let l = b.ok(admin, "base_lire", json!({}));
    assert_eq!((&l["configuree"], &l["revision"]), (&json!(false), &json!(3)));
    assert!(!std::fs::read_to_string(b.chemin("data/serveur/base-commune.json")).unwrap().contains("chiffre"));
    b.ok(admin, "configurer_premier_demarrage", json!({ "choix": { "mode": "autonome" } }));
    assert_eq!(ids(b, admin, None), perso, "base personnelle retrouvée");
    assert_eq!(b.ok(admin, "capacites", json!({}))["base"]["source"], "personnelle");
}

// ───────────────────────────── MySQL arrêté puis revenu ─────────────────────────────

#[test]
fn mysql_arrete_puis_revenu() {
    let Some(mut d) = Decor::commun("aucun") else { return };
    let lea = d.lea();
    let mut flux = d.b.flux(&lea);
    d.cr.relais.couper();
    attendre(&mut flux, "event: base-etat");
    {
        let b = &d.b;
        attendre_que("hors ligne", || b.ok(&d.admin, "etat_base", json!({}))["enLigne"] == json!(false));
        let e = b.ok(&lea, "etat_base", json!({}));
        assert_eq!(e["message"], "Bibliothèque commune injoignable.");
        // Consultation, pages, couvertures et avancement continuent.
        assert_eq!(b.ok(&lea, "ouvrir_bibliotheque", json!({}))["nbLivres"], 2);
        assert_eq!(ids(b, &lea, None), [A, ABSENT]);
        assert_eq!(b.couverture(&lea, A).statut, 200);
        lire_jusqu_a(b, &lea, A, 1);
        b.ok(&lea, "marquer_lecture", json!({ "ids": [ABSENT], "lu": true }));
        let t = Instant::now();
        let r = b.cmd(&lea, "relire_bibliotheque", json!({}));
        assert_eq!((r.statut, r.entete("retry-after")), (503, Some("30")));
        assert!(t.elapsed() < Duration::from_secs(2), "aussitôt");
    }
    // Pendant la coupure : ajout et suppression sans toucher aux compteurs, que seule la vérification complète voit.
    d.cr.conn.exec_drop("DELETE FROM comics WHERE id = ?", (ABSENT,)).unwrap();
    d.cr.ecrire(B, &fiche(B, r"\\SERVEUR\partage\Serie\a.cbz", ""));
    d.cr.relais.retablir();
    let b = &d.b;
    attendre_que("rattrapage", || ids(b, &lea, None) == [A, B]);
    assert_eq!(b.ok(&lea, "etat_base", json!({}))["enLigne"], json!(true));
    assert_eq!(livre(b, &lea, A)["pageLue"], json!(2), "lecture faite pendant la coupure");
}

/// Base jamais chargée au démarrage : le sondage la charge à son retour, et le dit.
#[test]
#[ignore = "attend 30 s le nouvel essai"]
fn base_revenue_apres_un_demarrage_sans_elle() {
    let Some(d) = Decor::commun("aucun") else { return };
    d.cr.relais.couper();
    let Decor { b, cr, .. } = d;
    let b = b.relancer();
    let admin = Banc::cookie(&b.connexion("alice", MDP));
    assert_eq!(b.statut(&admin, "ouvrir_bibliotheque", json!({})), 503);
    let mut flux = b.flux(&admin);
    cr.relais.retablir();
    attendre(&mut flux, "event: bibliotheque-remplacee");
    assert_eq!(ids(&b, &admin, None), TOUS);
}

/// Plusieurs comptes à la fois, pendant que ComicRack écrit et que la base est réglée de nouveau.
#[test]
fn plusieurs_comptes_en_meme_temps() {
    let Some(mut d) = Decor::commun("aucun") else { return };
    let lea = d.lea();
    let tom = d.b.compte_partage(&d.admin, "tom", &["bd/Prive"]);
    d.choisir(&tom, "commune", "aucun");
    let fini = AtomicBool::new(false);
    let connexion = d.demande(1);
    let (b, cr) = (&d.b, &mut d.cr);
    std::thread::scope(|s| {
        for (c, permis) in [(&lea, vec![A, ABSENT]), (&tom, vec![B])] {
            let fini = &fini;
            s.spawn(move || {
                let mut n = 0;
                while !fini.load(Ordering::SeqCst) || n < 10 {
                    let r = b.cmd(c, "lister_livres", json!({ "requete": requete(None) }));
                    if r.statut != 409 {
                        assert_eq!(r.statut, 200, "{}", r.texte());
                        for l in r.json()["livres"].as_array().unwrap() {
                            assert!(permis.contains(&l["id"].as_str().unwrap()), "{l}");
                        }
                    }
                    let r = b.cmd(c, "marquer_lecture", json!({ "ids": [permis[0]], "lu": n % 2 == 0 }));
                    assert!([200, 409].contains(&r.statut), "{} {}", r.statut, r.texte());
                    n += 1;
                }
            });
        }
        for i in 0..20 {
            cr.ecrire(
                A,
                &fiche(A, r"\\serveur\Partage\serie\A.cbz", &format!("<PageCount>3</PageCount><Writer>v{i}</Writer>")),
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        b.ok(&d.admin, "base_definir", connexion);
        std::thread::sleep(Duration::from_millis(500));
        fini.store(true, Ordering::SeqCst);
    });
    attendre_que("dernière version", || livre(b, &lea, A)["scenariste"] == "v19");
}

// ───────────────────────────── Mesure ─────────────────────────────

/// Mémoire du processus, en Mio.
fn memoire() -> u64 {
    let t = std::fs::read_to_string("/proc/self/status").unwrap();
    let l = t.lines().find(|l| l.starts_with("RssAnon:")).unwrap();
    l.split_whitespace().nth(1).unwrap().parse::<u64>().unwrap() / 1024
}

/// Le programme lui-même, à la place du serveur d'un banc : sa mémoire est mesurée à part.
struct Programme(std::process::Child);

impl Programme {
    fn demarrer(b: &mut Banc) -> Programme {
        let adresse = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let p = std::process::Command::new(env!("CARGO_BIN_EXE_comicrust-web"))
            .env("COMICRUST_DATA", b.chemin("data"))
            .env("COMICRUST_BIBLIOTHEQUES", b.chemin("bd"))
            .env("COMICRUST_EXTRACTION", b.chemin("extraction"))
            .env("COMICRUST_STATIQUE", b.chemin("web"))
            .env("COMICRUST_ECOUTE", adresse.to_string())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        b.adresse = adresse;
        attendre_que("programme démarré", || TcpStream::connect(adresse).is_ok());
        Programme(p)
    }

    /// Mémoire actuelle, et pic depuis l'appel précédent.
    fn memoire(&self) -> String {
        let t = std::fs::read_to_string(format!("/proc/{}/status", self.0.id())).unwrap();
        let mio = |nom: &str| {
            let l = t.lines().find(|l| l.starts_with(nom)).unwrap();
            l.split_whitespace().nth(1).unwrap().parse::<u64>().unwrap() / 1024
        };
        std::fs::write(format!("/proc/{}/clear_refs", self.0.id()), "5").unwrap();
        format!("{} Mio, pic {} Mio", mio("VmRSS:"), mio("VmHWM:"))
    }
}

impl Drop for Programme {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// `cargo test --release -p comicrust-web --test mysql mesure -- --ignored --nocapture`
#[test]
#[ignore = "mesure"]
fn mesure_20_000_livres_et_5_comptes() {
    let Some(mut d) = decor() else { return };
    let (n, dossiers) = (20_000, 2_000);
    d.cr.conn.query_drop("DELETE FROM comics").unwrap();
    for k in 0..dossiers {
        std::fs::create_dir(d.b.chemin(&format!("bd/Serie/D{k:04}"))).unwrap();
    }
    let pages: String = (0..30)
        .map(|i| format!(r#"<Page Image="{i}" ImageSize="512000" ImageWidth="1600" ImageHeight="2400" />"#))
        .collect();
    // Fiches plus lourdes : `MESURE_RESUME=150`.
    let resume = std::env::var("MESURE_RESUME").ok().and_then(|r| r.parse().ok()).unwrap_or(15);
    let mut octets = 0;
    for lot in (0..n).collect::<Vec<usize>>().chunks(500) {
        let lignes: Vec<(String, String)> = lot
            .iter()
            .map(|i| {
                let id = format!("bbbbbbbb-0000-0000-0000-{i:012}");
                std::fs::write(d.b.chemin(&format!("bd/Serie/D{:04}/Album {i:05}.cbz", i % dossiers)), b"").unwrap();
                let f = format!(r"\\SERVEUR\partage\serie\d{:04}\album {i:05}.cbz", i % dossiers);
                let reste = format!(
                    "<Volume>1</Volume><Year>{}</Year><Writer>Auteur {}</Writer><Summary>{}</Summary><PageCount>30</PageCount><Pages>{pages}</Pages>",
                    1950 + i % 70,
                    i % 300,
                    "Résumé de l'album. ".repeat(resume)
                );
                let x = fiche(&id, &f, &reste);
                octets += x.len();
                (id, x)
            })
            .collect();
        let mut tx = d.cr.conn.start_transaction(mysql::TxOpts::default()).unwrap();
        tx.exec_batch("INSERT INTO comics VALUES (?, 1, ?)", lignes).unwrap();
        tx.commit().unwrap();
    }
    println!("{n} fiches, {} Mio de XML", octets / 1024 / 1024);
    let chrono = |quoi: &str, f: &mut dyn FnMut()| {
        let t = Instant::now();
        f();
        println!("{quoi} : {:?}, mémoire {} Mio", t.elapsed(), memoire());
    };
    println!("au départ : {} Mio", memoire());
    chrono("base_definir", &mut || drop(d.regler()));
    chrono("administrateur : choix et chargement", &mut || d.choisir(&d.admin, "commune", "aucun"));
    chrono("administrateur : rechargement", &mut || drop(d.b.ok(&d.admin, "relire_bibliotheque", json!({}))));
    for c in ["un", "deux", "trois", "quatre"] {
        let c = d.b.compte_partage(&d.admin, c, &["bd/Serie"]);
        chrono("compte limité : choix et chargement", &mut || d.choisir(&c, "commune", "aucun"));
        assert_eq!(d.b.ok(&c, "ouvrir_bibliotheque", json!({}))["nbLivres"], n);
    }
    chrono("vérification des fichiers", &mut || drop(d.b.ok(&d.admin, "verifier_manquants", json!({}))));
    std::thread::sleep(Duration::from_secs(12));
    println!("au repos, 5 comptes : {} Mio", memoire());

    // La suite dans le vrai programme, seul dans son processus.
    d.b.serveur.fermer();
    let comptes = ["alice", "un", "deux", "trois", "quatre"];
    let cookies = |b: &Banc| comptes.map(|c| Banc::cookie(&b.connexion(c, MDP)));
    let ouvrir = |b: &Banc, c: &str| assert_eq!(b.ok(c, "ouvrir_bibliotheque", json!({}))["nbLivres"], n);

    let p = Programme::demarrer(&mut d.b);
    let ouverts = cookies(&d.b);
    for c in &ouverts {
        ouvrir(&d.b, c);
        println!("l'un après l'autre : {}", p.memoire());
    }
    // Trois fois : la mémoire ne doit pas grandir d'une fois à l'autre.
    for v in 2..5 {
        let mut flux: Vec<_> = ouverts.iter().map(|c| d.b.flux(c)).collect();
        p.memoire();
        let mut tx = d.cr.conn.start_transaction(mysql::TxOpts::default()).unwrap();
        tx.query_drop("UPDATE changes SET update_counter = update_counter + 1").unwrap();
        let sql = format!(
            "UPDATE comics SET data = REPLACE(data, '<Volume>{}<', '<Volume>{v}<'), \
             update_counter = (SELECT MAX(update_counter) FROM changes)",
            v - 1
        );
        tx.query_drop(sql).unwrap();
        tx.commit().unwrap();
        let t = Instant::now();
        for (c, f) in ouverts.iter().zip(&mut flux) {
            attendre(f, "event: bibliotheque-modifiee");
            assert_eq!(livre(&d.b, c, "bbbbbbbb-0000-0000-0000-000000019999")["volume"], json!(v));
        }
        println!("modification en masse vue par tous : {:?}, {}", t.elapsed(), p.memoire());
    }
    std::thread::sleep(Duration::from_secs(12));
    println!("au repos ensuite : {}", p.memoire());
    drop(p);

    let p = Programme::demarrer(&mut d.b);
    let ouverts = cookies(&d.b);
    let t = Instant::now();
    std::thread::scope(|s| ouverts.iter().for_each(|c| drop(s.spawn(|| ouvrir(&d.b, c)))));
    println!("tous ensemble au redémarrage : {:?}, {}", t.elapsed(), p.memoire());
}
