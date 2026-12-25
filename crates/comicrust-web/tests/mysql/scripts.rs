//! Scripts Python sur la base ComicRack : fiche et fichier modifiés ensemble, chemin écrit en forme de la base.

use super::*;
use comicrust_web::config::Config;

fn regler(r: &Path, c: &mut Config) {
    c.scripts.actifs = true;
    c.scripts.ecriture = true;
    c.scripts.personnels = r.join("scripts");
    c.scripts.fournis = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts-exemples").canonicalize().unwrap();
    c.scripts.lanceur = Some(env!("CARGO_BIN_EXE_comicrust-web").into());
}

fn regler_sans_ecriture(r: &Path, c: &mut Config) {
    regler(r, c);
    c.scripts.ecriture = false;
}

/// Comme [`Decor::commun`], scripts activés, écriture des fiches au choix.
fn decor_scripts(ecriture: bool) -> Option<Decor> {
    let cr = Comicrack::nouveau()?;
    let b = Banc::regle(Delais::default(), regler);
    for d in ["bd/Serie", "bd/Prive", "bd/demonte", "bd/comicrack", "scripts"] {
        std::fs::create_dir(b.chemin(d)).unwrap();
    }
    cbz(Path::new(&b.chemin("bd/Serie/a.cbz")));
    std::fs::write(b.chemin("bd/comicrack/ComicDb.xml"), listes_de_base()).unwrap();
    let admin = b.admin();
    let d = Decor { b, cr, admin };
    let mut v = d.demande(0);
    if ecriture {
        (v["ecriture"], v["confirmerEcriture"]) = (json!(true), json!(true));
    }
    d.b.ok(&d.admin, "base_definir", v);
    d.choisir(&d.admin, "commune", "aucun");
    Some(d)
}

impl Decor {
    /// Lance ce corps de script sur le livre `A` et attend sa fin.
    fn script(&self, corps: &str) -> String {
        let texte = format!("import comicrust, os\n#@Name Essai\n#@Hook Books\n#@Key essai\ndef f(books):\n    b = books[0]\n    {corps}\n");
        std::fs::write(self.b.chemin("scripts/essai.py"), texte).unwrap();
        self.b.ok(&self.admin, "scripts_recharger", json!({}));
        let args = json!({ "id": "essai", "hook": "Books", "ids": [A] });
        let run = self.b.ok(&self.admin, "script_lancer", args).as_str().unwrap().to_string();
        attendre_que("script fini", || {
            let e = self.b.ok(&self.admin, "script_etat", json!({ "runId": run })).to_string();
            assert!(!e.contains("Traceback"), "{e}");
            e.contains("script:fin")
        });
        run
    }

    fn appliquer(&self, run: &str) -> Value {
        let a = self.b.ok(&self.admin, "script_apercu", json!({ "runId": run }));
        let cles: Vec<&Value> = a["lignes"].as_array().unwrap().iter().map(|l| &l["cle"]).collect();
        self.b.ok(&self.admin, "script_appliquer", json!({ "runId": run, "cles": cles }))
    }

    fn xml(&mut self) -> String {
        self.cr.conn.exec_first("SELECT data FROM comics WHERE id = ?", (A,)).unwrap().unwrap()
    }
}

#[test]
fn fiche_et_fichier_dans_la_base_comicrack() {
    let Some(mut d) = decor_scripts(true) else { return };
    let vers = d.b.chemin("bd/Neuf/Tome 1.cbz");
    let run = d.script(&format!("b.notes = 'vu par le script'; comicrust.rename_file(b, {vers:?})"));
    let bilan = d.appliquer(&run);
    assert_eq!((&bilan["fiches"], &bilan["renommages"]), (&json!(1), &json!(1)), "{bilan}");
    let xml = d.xml();
    assert!(xml.contains("vu par le script") && xml.contains(r"\\SERVEUR\partage\Neuf\Tome 1.cbz"), "{xml}");
    assert!(!xml.contains("/bd/"), "forme du conteneur écrite dans la base : {xml}");
    assert!(Path::new(&vers).is_file() && !Path::new(&d.b.chemin("bd/Serie/a.cbz")).exists());
    d.b.ok(&d.admin, "annuler_derniere_action", json!({}));
    assert!(Path::new(&d.b.chemin("bd/Serie/a.cbz")).is_file());
    assert!(!d.xml().contains("vu par le script"));

    // Fichier réécrit sur place par le script : la fiche suit.
    d.script("open(b.file, 'ab').write(b'x' * 1000)");
    let taille = std::fs::metadata(d.b.chemin("bd/Serie/a.cbz")).unwrap().len();
    assert!(d.xml().contains(&format!("<FileSize>{taille}</FileSize>")), "{}", d.xml());

    // Changé dans ComicRack entre l'aperçu et l'application : rien n'est écrasé.
    let run = d.script("b.notes = 'du script'; b.genre = 'Essai'");
    d.b.ok(&d.admin, "script_apercu", json!({ "runId": run }));
    let demande = json!({ "ids": [A], "champs": [{ "nom": "Notes", "valeur": "d'ailleurs" }] });
    d.b.ok(&d.admin, "appliquer_modifications", json!({ "demande": demande }));
    let bilan = d.appliquer(&run);
    assert!(bilan["erreurs"].to_string().contains("modifié depuis l'aperçu"), "{bilan}");
    let xml = d.xml();
    assert!(xml.contains("ailleurs") && !xml.contains("du script") && xml.contains("<Genre>Essai</Genre>"), "{xml}");
}

#[test]
fn base_en_lecture_seule_annoncee_et_refusee() {
    let Some(mut d) = decor_scripts(false) else { return };
    let avant = d.xml();
    let run = d.script("b.notes = 'x'; assert comicrust.read_only_reason()");
    let e = d.b.ok(&d.admin, "scripts_lister", json!({}));
    assert_eq!((&e["ecritureAutorisee"], &e["ecritureFichiers"]), (&json!(false), &json!(false)));
    assert!(e["motifLectureSeule"].is_string() && e["motifFichiers"].is_string(), "{e}");
    let a = d.b.ok(&d.admin, "script_apercu", json!({ "runId": run }));
    assert_eq!(a["lectureSeule"], true);
    let r = d.b.cmd(&d.admin, "script_appliquer", json!({ "runId": run, "cles": [a["lignes"][0]["cle"]] }));
    assert_eq!(r.statut, 403, "{}", r.texte());
    // Le script lui-même n'a pas pu écrire dans la bibliothèque.
    d.script("try:\n        open(b.file, 'ab')\n    except PermissionError:\n        pass\n    else:\n        raise SystemExit(1)");
    assert_eq!(d.xml(), avant);
}

/// La base refuse après le déplacement : le fichier revient à sa place. Fiche changée par ComicRack entre l'aperçu et
/// l'application : le fichier ne bouge pas.
#[test]
fn fichier_et_fiche_restent_d_accord() {
    let Some(mut d) = decor_scripts(true) else { return };
    let (de, vers) = (d.b.chemin("bd/Serie/a.cbz"), d.b.chemin("bd/Neuf/b.cbz"));
    let refus = "CREATE TRIGGER refus BEFORE UPDATE ON comics FOR EACH ROW \
                 IF NEW.data LIKE '%Neuf%' THEN SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'refus fictif'; END IF";
    if d.cr.conn.query_drop(refus).is_err() {
        return eprintln!("compte MySQL de test sans droit de créer un déclencheur : test ignoré");
    }
    let avant = d.cr.tout();
    let en_place = |d: &Decor, quoi: &str| {
        assert!(Path::new(&de).is_file(), "{quoi} : fichier perdu");
        assert!(!Path::new(&d.b.chemin("bd/Neuf")).exists(), "{quoi} : dossier créé laissé");
        assert_eq!(livre(&d.b, &d.admin, A)["fichier"], json!(de), "{quoi}");
    };
    let run = d.script(&format!("comicrust.rename_file(b, {vers:?})"));
    let bilan = d.appliquer(&run);
    assert_eq!(bilan["renommages"], 0);
    assert!(bilan["erreurs"].to_string().contains("refus fictif"), "{bilan}");
    en_place(&d, "refus de la base");
    assert_eq!(d.cr.tout(), avant);
    d.cr.conn.query_drop("DROP TRIGGER refus").unwrap();

    let run = d.script(&format!("b.notes = 'du script'; comicrust.rename_file(b, {vers:?})"));
    let a = d.b.ok(&d.admin, "script_apercu", json!({ "runId": run }));
    assert_eq!(a["lignes"].as_array().unwrap().len(), 2);
    let neuve = d.xml().replace("<Number>1<", "<Number>77<");
    d.cr.ecrire(A, &neuve);
    let avant = d.cr.tout();
    let cles: Vec<&Value> = a["lignes"].as_array().unwrap().iter().map(|l| &l["cle"]).collect();
    let bilan = d.b.ok(&d.admin, "script_appliquer", json!({ "runId": run, "cles": cles }));
    assert_eq!((&bilan["fiches"], &bilan["renommages"]), (&json!(0), &json!(0)), "{bilan}");
    en_place(&d, "fiche changée");
    assert_eq!(d.cr.tout(), avant, "ce que ComicRack a écrit est intact");
}

/// Base de ComicRack : les scripts fournis, de bout en bout. À chaque étape, la base ne contient que des chemins Windows, et
/// l'avancement de ComicRack est intact.
#[test]
fn parcours_base_comicrack() {
    let Some(d) = decor_scripts(true) else { return };
    let Decor { b, mut cr, admin } = d;
    fournis::parcours(b, admin, A, regler_sans_ecriture, |b, fichier| {
        let xml: String = cr.conn.exec_first("SELECT data FROM comics WHERE id = ?", (A,)).unwrap().unwrap();
        let relatif = Path::new(fichier).strip_prefix(b.chemin("bd")).unwrap().to_str().unwrap().replace('/', "\\");
        let voulu = format!(r"\\serveur\partage\{relatif}").to_lowercase();
        assert!(xml.to_lowercase().contains(&voulu), "{voulu} : {xml}");
        assert!(xml.contains("<OpenCount>4</OpenCount>") && xml.contains("<Inconnu>gardé tel quel</Inconnu>"), "{xml}");
        let autres: u64 = cr.conn.query_first("SELECT COUNT(*) FROM comics WHERE update_counter > 1").unwrap().unwrap();
        assert!(autres <= 1, "autres fiches touchées");
        assert_eq!(cr.conn.query_first::<u64, _>("SELECT COUNT(*) FROM comics").unwrap(), Some(6));
    });
}

/// Base MySQL de ComicRust.
#[test]
fn parcours_base_comicrust() {
    let Some(d) = decor_scripts(false).filter(|d| d.cr.neuve.is_some()) else { return };
    d.b.ok(&d.admin, "base_definir", d.demande_autonome(1));
    d.choisir(&d.admin, "commune", "aucun");
    d.b.ok(&d.admin, "ajouter_dossier", json!({ "chemin": d.b.chemin("bd/Serie") }));
    autonome::analyser(&d.b, &d.admin);
    let id = ids(&d.b, &d.admin, None).remove(0);
    let Decor { b, cr: _cr, admin } = d;
    fournis::parcours(b, admin, &id, regler_sans_ecriture, |_, _| {});
}
