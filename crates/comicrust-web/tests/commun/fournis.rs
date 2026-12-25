//! Parcours complet des scripts fournis dans le serveur, contre de faux sites locaux et des livres factices.

use super::*;
use std::net::TcpListener;
use std::sync::Mutex;

/// Faux bedetheque.com et fausse API Comic Vine sur une même adresse. Rend l'adresse et les requêtes reçues.
fn faux_sites() -> (String, Arc<Mutex<Vec<String>>>) {
    let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", ecoute.local_addr().unwrap());
    let recues = Arc::new(Mutex::new(Vec::new()));
    let (b, r) = (base.clone(), recues.clone());
    std::thread::spawn(move || {
        for flux in ecoute.incoming() {
            let Ok(mut flux) = flux else { continue };
            let mut l = BufReader::new(flux.try_clone().unwrap());
            let (mut requete, mut h) = (String::new(), String::new());
            let _ = l.read_line(&mut requete);
            while h.trim() != "" || h.is_empty() {
                h.clear();
                if l.read_line(&mut h).unwrap_or(0) == 0 {
                    break;
                }
            }
            let cible = requete.split_whitespace().nth(1).unwrap_or("/").to_string();
            r.lock().unwrap().push(cible.clone());
            let (statut, corps) = match reponse(&cible) {
                Some(c) => ("200 OK", c.replace("https://www.bedetheque.com", &b)),
                None => ("404 Not Found", String::new()),
            };
            let _ = write!(
                flux,
                "HTTP/1.1 {statut}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{corps}",
                corps.len()
            );
        }
    });
    (base, recues)
}

fn reponse(cible: &str) -> Option<String> {
    let c = cible.to_lowercase();
    let cv = |r: Value| Some(json!({ "error": "OK", "status_code": 1, "results": r }).to_string());
    if let Some(api) = c.strip_prefix("/api/") {
        return match api.split('?').next().unwrap() {
            "volumes/" => cv(json!([{ "id": 7, "name": "Sargo", "start_year": "2012", "count_of_issues": 54,
                "publisher": { "name": "Image" }, "site_detail_url": "https://exemple.fr/4050-7/" }])),
            "issues/" => cv(json!([{ "id": 8, "issue_number": "1", "name": "Un", "cover_date": "2012-03-31",
                "volume": { "id": 7 } }])),
            "issue/4000-8/" => cv(json!({ "id": 8, "issue_number": "1", "name": "Un", "cover_date": "2012-03-31",
                "description": "<p>Essai.</p>", "person_credits": [],
                "character_credits": [{ "name": "Alana" }, { "name": "Marko" }],
                "site_detail_url": "https://exemple.fr/4000-8/", "volume": { "id": 7, "name": "Sargo" } })),
            _ => cv(json!([])),
        };
    }
    let page = match c.as_str() {
        "/" => "accueil.html",
        "/bandes_dessinees_b.html" => "lettre_b.html",
        "/serie-59-bd-blacksad__10000.html" | "/serie-500-bd-blacksad__10000.html" => "serie_blacksad.html",
        "/bd-blacksad-tome-1-quelque-part-entre-les-ombres-21.html" => "album_blacksad_1.html",
        "/ajax/resume/album/21" => "resume_21.html",
        _ => return None,
    };
    let dossier = Path::new(env!("CARGO_MANIFEST_DIR")).join("../comicrust-core/tests/fixtures/bedetheque");
    Some(std::fs::read_to_string(dossier.join(page)).unwrap())
}

/// CBZ de trois pages BMP, que le WebP allège.
fn cbz_bmp(chemin: &str) {
    let mut z = zip::ZipWriter::new(std::fs::File::create(chemin).unwrap());
    for i in 0..3u8 {
        let mut o = std::io::Cursor::new(Vec::new());
        let page = image::RgbImage::from_pixel(120, 160, image::Rgb([i * 40, 20, 90]));
        // Pas d'encodeur BMP ici : en-tête à la main.
        let taille = 54 + page.as_raw().len() as u32;
        o.write_all(b"BM").unwrap();
        for v in [taille, 0, 54, 40, 120, 160, 1 | 24 << 16, 0, taille - 54, 2835, 2835, 0, 0] {
            o.write_all(&v.to_le_bytes()).unwrap();
        }
        o.write_all(page.as_raw()).unwrap();
        z.start_file(format!("p{i}.bmp"), zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(&o.into_inner()).unwrap();
    }
    z.finish().unwrap();
}

fn noms(chemin: &str) -> Vec<String> {
    let z = zip::ZipArchive::new(std::fs::File::open(chemin).unwrap()).unwrap();
    z.file_names().map(str::to_string).collect()
}

struct Joueur<'a> {
    b: &'a Banc,
    c: &'a str,
}

impl Joueur<'_> {
    fn regler(&self, id: &str, valeurs: Value) {
        self.b.ok(self.c, "script_reglages_ecrire", json!({ "id": id, "valeurs": valeurs }));
    }

    /// Lance, répond « oui » aux confirmations et la valeur par défaut au reste, attend la fin. Rend l'exécution et
    /// tous ses événements en texte.
    fn jouer(&self, id: &str, hook: &str, ids: Value) -> (String, String) {
        let args = json!({ "id": id, "hook": hook, "ids": ids });
        let run = self.b.ok(self.c, "script_lancer", args).as_str().unwrap().to_string();
        let (debut, mut repondue) = (Instant::now(), None);
        loop {
            assert!(debut.elapsed() < Duration::from_secs(60), "{id} : jamais fini");
            let etat = self.b.ok(self.c, "script_etat", json!({ "runId": run }));
            for e in etat["evenements"].as_array().unwrap() {
                let c = &e["charge"];
                match e["nom"].as_str().unwrap() {
                    "script:fin" => {
                        assert_eq!(c["etat"], "termine", "{id} : {etat}");
                        return (run, etat.to_string());
                    }
                    "script:question" | "script:formulaire" | "script:choix"
                        if repondue != Some(c["reqId"].clone()) =>
                    {
                        repondue = Some(c["reqId"].clone());
                        let oui = c["question"]["type"] == "confirmation";
                        let v = if oui { json!(true) } else { Value::Null };
                        let args = json!({ "runId": run, "reqId": c["reqId"], "valeur": v });
                        self.b.ok(self.c, "script_repondre", args);
                    }
                    _ => {}
                }
            }
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    /// Applique tout l'aperçu, qui ne doit rien avoir de refusé.
    fn appliquer(&self, run: &str) -> Value {
        let a = self.b.ok(self.c, "script_apercu", json!({ "runId": run }));
        assert_eq!((&a["conflits"], &a["lectureSeule"]), (&json!([]), &json!(false)), "{a}");
        let cles: Vec<&Value> = a["lignes"].as_array().unwrap().iter().map(|l| &l["cle"]).collect();
        let bilan = self.b.ok(self.c, "script_appliquer", json!({ "runId": run, "cles": cles }));
        assert_eq!(bilan["erreurs"], json!([]), "{bilan}");
        bilan
    }

    fn fiche(&self, id: &str) -> String {
        self.b.ok(self.c, "lire_fiches", json!({ "ids": [id] })).to_string()
    }

    fn fichier(&self, id: &str) -> String {
        self.b.ok(self.c, "detail_livre", json!({ "id": id }))["fichier"].as_str().unwrap().to_string()
    }

    fn modifier(&self, id: &str, champs: &[(&str, &str)]) {
        let champs: Vec<Value> = champs.iter().map(|(n, v)| json!({ "nom": n, "valeur": v })).collect();
        let r = self.b.ok(self.c, "appliquer_modifications", json!({ "demande": { "ids": [id], "champs": champs } }));
        assert_eq!(r["complet"], true, "{r}");
    }
}

/// Scripts fournis sur le livre `id`, écriture dans les fichiers permise, puis serveur relancé avec `sans_ecriture`.
/// `controler` reçoit le banc et le fichier actuel du livre après chaque application.
pub fn parcours(b: Banc, c: String, id: &str, sans_ecriture: Regler, mut controler: impl FnMut(&Banc, &str)) {
    let (site, recues) = faux_sites();
    let depart = {
        let j = Joueur { b: &b, c: &c };
        let depart = j.fichier(id);
        cbz_bmp(&depart);

        j.modifier(id, &[("Series", "Blacksad"), ("Number", "1")]);
        j.regler("Bedetheque2", json!({ "url_base": site, "TIMEOUTS": "0" }));
        let (run, _) = j.jouer("Bedetheque2", "Books", json!([id]));
        assert_eq!(j.appliquer(&run)["fiches"], 1);
        let f = j.fiche(id);
        for x in ["Juan Díaz Canales", "Dargaud", "2-205-04969-8", "Quelque Part Entre Les Ombres"] {
            assert!(f.contains(x), "Bedetheque, {x} : {f}");
        }
        controler(&b, &depart);

        // Comic Vine, avec écriture de ComicInfo.xml dans le livre.
        j.modifier(id, &[("Series", "Sargo"), ("Number", "1"), ("Year", "2012")]);
        j.regler(
            "comic-vine",
            json!({ "url_base": format!("{site}/api/"), "api_key": "CleFictive42", "delai": 0, "ecrire_fichier": true }),
        );
        let (run, tout) = j.jouer("comic-vine", "Books", json!([id]));
        assert!(!tout.contains("CleFictive42"), "clé montrée : {tout}");
        let bilan = j.appliquer(&run);
        assert_eq!((&bilan["fiches"], &bilan["comicinfo"]), (&json!(1), &json!(1)), "{bilan}");
        assert!(j.fiche(id).contains("Alana, Marko"));
        assert!(noms(&depart).contains(&"ComicInfo.xml".to_string()));
        assert!(recues.lock().unwrap().iter().any(|r| r.contains("CleFictive42")), "clé envoyée au site");
        controler(&b, &depart);

        // Library Organizer : rangement, puis annulation par le script.
        let profil = json!({ "Name": "P", "BaseFolder": b.chemin("bd"), "Mode": "Move",
            "FolderTemplate": "Range\\{<publisher>}\\{<series>}", "FileTemplate": "{<series>}{ #<number2>}" });
        j.regler("library-organizer-quick", json!({ "profils": { "P": profil }, "derniers": ["P"] }));
        let (run, _) = j.jouer("library-organizer-quick", "Books", json!([id]));
        assert_eq!(j.appliquer(&run)["renommages"], 1);
        let range = b.chemin("bd/Range/Dargaud/Sargo/Sargo #01.cbz");
        assert_eq!(j.fichier(id), range);
        assert!(Path::new(&range).is_file() && !Path::new(&depart).exists());
        controler(&b, &range);
        let (run, _) = j.jouer("library-organizer-annuler", "Library", json!([]));
        assert_eq!(j.appliquer(&run)["renommages"], 1);
        assert_eq!(j.fichier(id), depart);
        assert!(Path::new(&depart).is_file() && !Path::new(&range).exists());
        controler(&b, &depart);

        if pillow() {
            let (_, tout) = j.jouer("convertir-webp", "Books", json!([id]));
            assert!(tout.contains("3 page(s) converties") && tout.contains("fiches mises à jour : 1"), "{tout}");
            let n = noms(&depart);
            assert_eq!(n.iter().filter(|n| n.ends_with(".webp")).count(), 3, "{n:?}");
            assert!(n.contains(&"ComicInfo.xml".to_string()), "infos gardées : {n:?}");
            controler(&b, &depart);
        }
        depart
    };

    // Même bibliothèque, écriture désactivée : refus avant tout travail, fiches toujours modifiables.
    let avant = std::fs::read(&depart).unwrap();
    let b = Banc { regler: sans_ecriture, ..b }.relancer();
    let c = Banc::cookie(&b.connexion("alice", MDP));
    b.ok(&c, "ouvrir_bibliotheque", json!({}));
    let j = Joueur { b: &b, c: &c };
    for s in ["library-organizer-quick", "convertir-webp", "ranger-fichiers"] {
        let r = b.cmd(&c, "script_lancer", json!({ "id": s, "hook": "Books", "ids": [id] }));
        assert_eq!(r.statut, 403, "{s} : {}", r.texte());
        assert!(r.texte().contains("n'ont pas le droit de modifier les fichiers"), "{}", r.texte());
    }
    j.modifier(id, &[("Series", "Blacksad"), ("Number", "1"), ("Writer", ""), ("Title", "")]);
    let (run, _) = j.jouer("Bedetheque2", "Books", json!([id]));
    assert_eq!(j.appliquer(&run)["fiches"], 1);
    assert!(j.fiche(id).contains("Juan Díaz Canales"));
    assert_eq!(std::fs::read(&depart).unwrap(), avant, "fichier intact");
    controler(&b, &depart);
}

/// Pillow présent pour le Python du serveur ? Exigé en CI.
fn pillow() -> bool {
    let essai = "from PIL import features; assert features.check('webp')";
    let oui = std::process::Command::new("python3").args(["-I", "-c", essai]).output();
    let oui = oui.is_ok_and(|s| s.status.success());
    assert!(oui || std::env::var_os("COMICRUST_EXIGER_PILLOW").is_none(), "Pillow absent");
    oui
}
