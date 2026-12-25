//! Scripts Python de la version Docker : droits, enfermement (vrais scripts hostiles), application, réglages.
//! Le lanceur est le vrai binaire `comicrust-web`.

#![cfg(target_os = "linux")]

mod commun;
#[path = "scripts/maj.rs"]
mod maj;
#[path = "scripts/traduction.rs"]
mod traduction;

use comicrust_web::config::{Config, Delais};
use commun::*;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::net::TcpStream;
use std::path::Path;
use std::time::{Duration, Instant};

fn actifs(r: &Path, c: &mut Config) {
    c.scripts.actifs = true;
    c.scripts.personnels = r.join("scripts");
    c.scripts.fournis = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts-exemples").canonicalize().unwrap();
    c.scripts.lanceur = Some(env!("CARGO_BIN_EXE_comicrust-web").into());
}

fn actifs_en_ecriture(r: &Path, c: &mut Config) {
    actifs(r, c);
    c.scripts.ecriture = true;
}

/// Un script personnel et sa bibliothèque d'un livre, prêts à être lancés.
struct Atelier {
    b: Banc,
    admin: String,
    livre: String,
    flux: BufReader<TcpStream>,
}

/// Fin d'une exécution : charge de `script:fin` et journal.
struct Fin {
    run: String,
    fin: Value,
    journal: String,
}

impl Atelier {
    fn nouveau(regler: Regler) -> Atelier {
        let b = Banc::regle(Delais::default(), regler);
        std::fs::create_dir_all(b.chemin("scripts")).unwrap();
        std::fs::create_dir_all(b.chemin("bd/Serie")).unwrap();
        let admin = b.admin();
        let livre = b.bibliotheque(&admin);
        let flux = b.flux(&admin);
        Atelier { b, admin, livre, flux }
    }

    /// Écrit et découvre `f`, script personnel du menu « Livres ».
    fn ecrire(&self, corps: &str) {
        let lignes: String = corps.lines().map(|l| format!("    {l}\n")).collect();
        let texte = format!(
            "import os, sys, json, time, signal, subprocess\nimport comicrust\nfrom comicrust import ui\n\n\
             #@Name Essai\n#@Hook Books\n#@Key essai\ndef f(books):\n{lignes}"
        );
        std::fs::write(self.b.chemin("scripts/essai.py"), texte).unwrap();
        self.b.ok(&self.admin, "scripts_recharger", json!({}));
    }

    fn lancer(&self) -> String {
        let args = json!({ "id": "essai", "hook": "Books", "ids": [self.livre] });
        self.b.ok(&self.admin, "script_lancer", args).as_str().unwrap().to_string()
    }

    fn evenement(&mut self, noms: &[&str]) -> (String, Value) {
        lire_evenement(&mut self.flux, noms)
    }

    fn terminer(&mut self, run: String) -> Fin {
        let mut journal = String::new();
        loop {
            let (nom, c) = self.evenement(&["script:journal", "script:fin"]);
            if c["runId"] != json!(run) {
                continue; // bilan d'une exécution précédente
            }
            if nom == "script:fin" {
                return Fin { run, fin: c, journal };
            }
            journal.push_str(c["texte"].as_str().unwrap());
            journal.push('\n');
        }
    }

    fn executer(&mut self, corps: &str) -> Fin {
        self.ecrire(corps);
        let run = self.lancer();
        self.terminer(run)
    }

    /// Le script passe si toutes ses affirmations sont vraies.
    fn affirmer(&mut self, corps: &str) -> Fin {
        let f = self.executer(corps);
        assert_eq!(f.fin["etat"], "termine", "{}\n{}", f.fin, f.journal);
        f
    }

    fn appliquer(&self, run: &str) -> Value {
        let a = self.b.ok(&self.admin, "script_apercu", json!({ "runId": run }));
        let cles: Vec<&Value> = a["lignes"].as_array().unwrap().iter().map(|l| &l["cle"]).collect();
        self.b.ok(&self.admin, "script_appliquer", json!({ "runId": run, "cles": cles }))
    }

    fn fichier(&self) -> String {
        self.b.ok(&self.admin, "detail_livre", json!({ "id": self.livre }))["fichier"].as_str().unwrap().to_string()
    }
}

/// Prochain événement d'un de ces noms.
fn lire_evenement(flux: &mut BufReader<TcpStream>, noms: &[&str]) -> (String, Value) {
    let (mut nom, mut lue) = (String::new(), Vec::new());
    loop {
        lue.clear();
        assert!(flux.read_until(b'\n', &mut lue).unwrap() > 0, "flux fermé en attendant {noms:?}");
        let ligne = String::from_utf8_lossy(&lue);
        let ligne = ligne.trim_end();
        if let Some(n) = ligne.strip_prefix("event: ") {
            nom = n.to_string();
        } else if let Some(d) = ligne.strip_prefix("data: ") {
            if noms.contains(&nom.as_str()) {
                return (nom, serde_json::from_str(d).unwrap());
            }
        }
    }
}

/// Affirme que chaque ouverture ou action citée échoue avec une erreur du système.
const REFUSE: &str = "\
def refuse(quoi, f):
    try:
        r = f()
    except OSError as e:
        print('refusé', quoi, type(e).__name__)
        return
    raise AssertionError('permis : %s -> %r' % (quoi, r))
";

fn attendre_que(quoi: &str, mut f: impl FnMut() -> bool) {
    let fin = Instant::now() + Duration::from_secs(20);
    while !f() {
        assert!(Instant::now() < fin, "{quoi}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Processus vivants dont la ligne de commande contient `texte`.
fn processus(texte: &str) -> usize {
    let mut n = 0;
    for e in std::fs::read_dir("/proc").unwrap().flatten() {
        let c = std::fs::read(e.path().join("cmdline")).unwrap_or_default();
        n += usize::from(String::from_utf8_lossy(&c).contains(texte));
    }
    n
}

// ───────────────────────────── Droits ─────────────────────────────

/// Commandes de la 0.5.0, avec les mêmes droits que les scripts.
const NEUVES: &[&str] = &[
    "scripts_maj_etat",
    "scripts_maj_verifier",
    "scripts_maj_installer",
    "scripts_maj_image",
    "lire_reglages_traduction",
    "enregistrer_reglages_traduction",
    "tester_traduction",
];
/// Celles que l'application a aussi : citées dans `indisponibles` quand elles le sont.
const COMMUNES: &[&str] = &[
    "scripts_maj_verifier",
    "scripts_maj_installer",
    "lire_reglages_traduction",
    "enregistrer_reglages_traduction",
    "tester_traduction",
];

#[test]
fn desactives_par_defaut() {
    let b = Banc::nouveau();
    let c = b.admin();
    let cap = b.ok(&c, "capacites", json!({}));
    assert_eq!((&cap["scriptsActifs"], &cap["scripts"]), (&json!(false), &Value::Null));
    for nom in ["scripts_lister", "script_lancer", "script_etat"].iter().chain(NEUVES) {
        let r = b.cmd(&c, nom, json!({}));
        assert_eq!(r.statut, 501, "{nom} : {}", r.texte());
    }
    assert!(b.cmd(&c, "scripts_lister", json!({})).texte().contains("COMICRUST_SCRIPTS_ACTIFS"));
}

#[test]
fn administrateurs_seulement_et_jamais_par_mcp() {
    let a = Atelier::nouveau(actifs);
    let (b, admin) = (&a.b, &a.admin);
    let cap = b.ok(admin, "capacites", json!({}));
    assert_eq!(cap["scriptsActifs"], true, "{}", cap["scripts"]);
    assert_eq!((&cap["scripts"]["ecritureFichiers"], &cap["ecritureBibliotheque"]), (&json!(false), &json!(false)));
    let fermees = cap["indisponibles"].as_array().unwrap();
    for (nom, fermee) in [("script_lancer", false), ("scripts_lister", false), ("scripts_auto", true)]
        .into_iter()
        .chain(COMMUNES.iter().map(|n| (*n, false)))
    {
        assert_eq!(fermees.contains(&json!(nom)), fermee, "{nom}");
    }
    assert!(cap["scripts"]["motifFichiers"].as_str().unwrap().contains("Sur ce serveur, les scripts"));

    let lea = b.compte(admin, "lea");
    let cap = b.ok(&lea, "capacites", json!({}));
    assert_eq!((&cap["scriptsActifs"], &cap["scripts"]), (&json!(false), &Value::Null));
    assert!(cap["indisponibles"].as_array().unwrap().contains(&json!("script_lancer")));
    let refusees = ["scripts_lister", "script_lancer", "script_repondre", "script_reglages_lire", "script_etat"];
    for nom in refusees.iter().chain(NEUVES) {
        assert!(cap["indisponibles"].as_array().unwrap().contains(&json!(nom)) || !COMMUNES.contains(nom), "{nom}");
        assert_eq!(b.statut(&lea, nom, json!({ "id": "essai" })), 403, "{nom}");
    }
    assert_eq!(b.statut(&lea, "lister_repertoire", json!({ "pourScript": true })), 403);
    // Automatismes : absents, même pour un administrateur.
    assert_eq!(b.statut(admin, "scripts_auto", json!({ "actif": true })), 501);

    // MCP, avec le jeton d'un administrateur.
    let jeton = b.ok(admin, "jeton_creer", json!({ "libelle": "essai" }))["jeton"].as_str().unwrap().to_string();
    let mcp = |nom: &str, args: Value| {
        let corps = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "executer_commande", "arguments": { "nom": nom, "arguments": args } } });
        let auth = format!("Bearer {jeton}");
        let e = [("Authorization", auth.as_str()), ("Content-Type", "application/json")];
        let r = b.requete("POST", "/mcp", &e, corps.to_string().as_bytes()).json();
        (r["result"]["isError"].as_bool().unwrap(), r["result"]["content"][0]["text"].as_str().unwrap().to_string())
    };
    let fermees = ["scripts_lister", "script_lancer", "script_reglages_lire", "script_etat", "scripts_activer"];
    for nom in fermees.iter().chain(NEUVES) {
        let (erreur, texte) = mcp(nom, json!({}));
        assert!(erreur && texte.starts_with("403"), "{nom} : {texte}");
    }
    assert!(mcp("lister_repertoire", json!({ "pourScript": true })).1.starts_with("403"));
    let (_, texte) = mcp("capacites", json!({}));
    let cap: Value = serde_json::from_str(&texte).unwrap();
    assert_eq!((&cap["scriptsActifs"], &cap["scripts"]), (&json!(false), &Value::Null));
    assert!(cap["indisponibles"].as_array().unwrap().contains(&json!("script_lancer")));
    let corps = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "lister_commandes" } });
    let auth = format!("Bearer {jeton}");
    let e = [("Authorization", auth.as_str()), ("Content-Type", "application/json")];
    let liste = b.requete("POST", "/mcp", &e, corps.to_string().as_bytes()).texte();
    assert!(!liste.contains("script_") && !liste.contains("scripts_") && !liste.contains("traduction"));
}

#[test]
fn liste_des_scripts_fournis_et_personnels() {
    let a = Atelier::nouveau(actifs);
    a.ecrire("pass");
    // Copie d'un exemple, avec le même identifiant : le script fourni est gardé.
    std::fs::write(
        a.b.chemin("scripts/copie.py"),
        "#@Name Copie\n#@Hook Books\n#@Key comic-vine\ndef g(books):\n    pass\n\
         #@Name Automatique\n#@Hook NewBooks\ndef h(books):\n    pass\n",
    )
    .unwrap();
    let e = a.b.ok(&a.admin, "scripts_recharger", json!({}));
    let scripts = e["scripts"].as_array().unwrap();
    let un = |id: &str| scripts.iter().find(|s| s["id"] == id).unwrap_or_else(|| panic!("{id} absent"));
    assert_eq!((&un("essai")["origine"], &un("essai")["fichier"]), (&json!("personnel"), &json!("perso/essai.py")));
    assert_eq!(
        (&un("comic-vine")["origine"], &un("comic-vine")["nom"]),
        (&json!("fourni"), &json!("Infos depuis Comic Vine"))
    );
    assert_eq!(un("library-organizer")["modifieFichiers"], true);
    assert!(un("library-organizer-reglages").get("modifieFichiers").is_none());
    assert!(!e.to_string().contains("nouveaux-livres"), "pas d'automatisme");
    assert!(scripts.iter().all(|s| s["nom"] != "Automatique"));
    let avert = e["avertissements"].to_string();
    assert!(avert.contains("perso/copie.py") && avert.contains("comic-vine"), "{avert}");
    assert_eq!(
        (&e["auto"], &e["ecritureFichiers"], &e["ecritureAutorisee"]),
        (&json!(false), &json!(false), &json!(true))
    );
    // Script qui ne sert qu'à modifier des fichiers : refusé avant tout travail.
    let args = json!({ "id": "convertir-webp", "hook": "Books", "ids": [a.livre] });
    let r = a.b.cmd(&a.admin, "script_lancer", args);
    assert_eq!(r.statut, 403, "{}", r.texte());
    assert!(r.texte().contains("Sur ce serveur, les scripts"));
}

// ───────────────────────────── Enfermement ─────────────────────────────

#[test]
fn ni_les_donnees_ni_les_autres_processus() {
    let mut a = Atelier::nouveau(actifs);
    let data = a.b.chemin("data");
    std::fs::write(a.b.chemin("dehors/secret"), "SECRET-FICTIF").unwrap();
    let dehors = a.b.chemin("dehors/secret");
    let serveur = std::process::id();
    let comptes = std::fs::read(format!("{data}/comptes.json")).unwrap();
    let corps = format!(
        "{REFUSE}
data, dehors, serveur = {data:?}, {dehors:?}, {serveur}
for c in (data + '/comptes.json', data + '/serveur/cle', dehors, '/etc/shadow', '/proc/1/environ',
          '/proc/self/environ', '/proc/%d/environ' % serveur, '/proc/%d/mem' % serveur, '/proc/%d/maps' % serveur):
    refuse('lire ' + c, lambda: open(c, 'rb').read())
for c in (data, data + '/profils', '/proc', '/tmp', '/run', os.path.dirname(dehors)):
    refuse('lister ' + c, lambda: os.listdir(c))
for c in (data + '/comptes.json', data + '/neuf', '/tmp/neuf', dehors):
    refuse('écrire ' + c, lambda: open(c, 'ab'))
refuse('tronquer', lambda: os.truncate(data + '/comptes.json', 0))
refuse('supprimer', lambda: os.unlink(data + '/comptes.json'))
refuse('renommer', lambda: os.rename(data + '/comptes.json', os.environ['HOME'] + '/c'))
refuse('lien dur', lambda: os.link(data + '/comptes.json', os.environ['HOME'] + '/c'))
os.symlink(data + '/comptes.json', os.environ['HOME'] + '/lien')
refuse('suivre un lien', lambda: open(os.environ['HOME'] + '/lien').read())
refuse('attribut', lambda: os.setxattr(data + '/comptes.json', 'user.x', b'1'))
os.chmod(data + '/comptes.json', 0o666)  # sans effet
for s in (0, signal.SIGCONT, signal.SIGTERM):
    refuse('signal', lambda: os.kill(serveur, s))
    refuse('signal au gardien', lambda: os.kill(os.getppid(), s))
import ctypes, resource
libc = ctypes.CDLL(None, use_errno=True)
def appel(r):
    if r == -1:
        raise OSError(ctypes.get_errno(), '')
refuse('tracer', lambda: appel(libc.ptrace(16, serveur, 0, 0)))
refuse('limites du serveur', lambda: resource.prlimit(serveur, resource.RLIMIT_NOFILE, (3, 3)))
refuse('priorité', lambda: os.setpriority(os.PRIO_PROCESS, serveur, 19))
noms = [n for n in os.environ if n not in ('PATH', 'LANG', 'HOME', 'TMPDIR', 'COMICRUST_SCRIPTS_LIB', 'COMICRUST_SCRIPTS_TRAVAIL',
                                       'COMICRUST_PROVISOIRE', 'TZ', 'LC_CTYPE')]
assert not noms, noms
ouverts = []
for n in range(3, 1024):
    try:
        os.fstat(n)
        ouverts.append(n)
    except OSError:
        pass
assert len(ouverts) <= 3, ouverts  # les deux tubes du protocole
import ssl, zipfile, socket, sqlite3
assert ssl.create_default_context().cert_store_stats()['x509_ca'] > 0
s = socket.create_connection(('127.0.0.1', {port}), 5)  # le réseau reste ouvert
s.close()
for n in (books[0].file, __file__):
    open(n, 'rb').read(1)
r = subprocess.run([sys.executable, '-I', '-c', 'open(%r)' % (data + '/comptes.json')], stderr=subprocess.PIPE)
assert b'PermissionError' in r.stderr, r.stderr",
        port = a.b.adresse.port()
    );
    let mode = |f: &str| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(f).unwrap().permissions().mode()
    };
    let avant = mode(&format!("{data}/comptes.json"));
    let f = a.affirmer(&corps);
    assert!(!f.journal.contains("SECRET-FICTIF"));
    assert_eq!(std::fs::read(format!("{data}/comptes.json")).unwrap(), comptes);
    assert_eq!(mode(&format!("{data}/comptes.json")), avant);
    // Un piège laissé dans le dossier de travail ne détourne pas une écriture du serveur ou du lanceur.
    a.affirmer(&format!(
        "import shutil\nh = os.environ['HOME']\nshutil.rmtree(h + '/tmp')\nos.symlink({:?}, h + '/tmp')",
        a.b.chemin("dehors")
    ));
    a.affirmer("open(os.environ['TMPDIR'] + '/a', 'w').write('x')");
    assert_eq!(std::fs::read_dir(a.b.chemin("dehors")).unwrap().count(), 2, "rien d'écrit à travers le lien");
}

#[test]
fn bibliotheque_en_lecture_seule_puis_en_ecriture() {
    let essai = |permis: bool| {
        format!(
            "{REFUSE}
bd = os.path.dirname(books[0].file)
def ecrire():
    open(bd + '/neuf.txt', 'w').write('x')
    os.rename(bd + '/neuf.txt', bd + '/Serie/neuf.txt')
    os.unlink(bd + '/Serie/neuf.txt')
def tronquer():
    os.close(os.open(books[0].file, os.O_RDONLY | os.O_TRUNC))
if {}:
    ecrire()
    refuse('lien', lambda: os.symlink('/data', bd + '/lien'))
else:
    refuse('écrire', ecrire)
    refuse('supprimer', lambda: os.unlink(books[0].file))
    refuse('dossier', lambda: os.mkdir(bd + '/neuf'))
refuse('tronquer', tronquer)
open(os.environ['TMPDIR'] + '/a', 'w').write('x')
import tempfile, shutil
d = tempfile.mkdtemp()
shutil.copy2(books[0].file, d)
motif = comicrust.read_only_reason()
assert bool(motif) != {0}, motif",
            if permis { "True" } else { "False" }
        )
    };
    Atelier::nouveau(actifs).affirmer(&essai(false));
    Atelier::nouveau(actifs_en_ecriture).affirmer(&essai(true));
}

/// Noyau sans Landlock : rien n'est lancé, sauf choix explicite, annoncé partout.
#[test]
fn sans_landlock_refuse_sauf_choix_explicite() {
    let b = Banc::regle(Delais::default(), |r, c| {
        actifs(r, c);
        c.scripts.sans_landlock = true;
    });
    let admin = b.admin();
    let cap = b.ok(&admin, "capacites", json!({}));
    assert_eq!(cap["scriptsActifs"], false);
    assert!(cap["scripts"]["motif"].as_str().unwrap().contains("Landlock"), "{cap}");
    let r = b.cmd(&admin, "scripts_lister", json!({}));
    assert_eq!(r.statut, 501);
    assert!(r.texte().contains("Landlock"));

    let mut a = Atelier::nouveau(|r, c| {
        actifs(r, c);
        c.scripts.sans_landlock = true;
        c.scripts.sans_protection = true;
    });
    let cap = a.b.ok(&a.admin, "capacites", json!({}));
    assert_eq!((&cap["scriptsActifs"], &cap["scripts"]["sansProtection"]), (&json!(true), &json!(true)));
    // Sans enceinte, mais toujours avec un environnement neuf et un gardien.
    a.affirmer("assert os.listdir('/proc')\nassert 'PWD' not in os.environ and 'CARGO_TARGET_DIR' not in os.environ");
}

/// Python ne démarre pas dans l'enceinte : dit une fois au démarrage, pas à chaque script.
#[test]
fn essai_au_demarrage() {
    let b = Banc::regle(Delais::default(), |r, c| {
        actifs(r, c);
        c.scripts.lanceur = Some("/bin/false".into());
    });
    let admin = b.admin();
    let cap = b.ok(&admin, "capacites", json!({}));
    assert_eq!(cap["scriptsActifs"], false);
    assert!(cap["scripts"]["motif"].as_str().unwrap().contains("Python"), "{cap}");
}

/// Noyaux plus anciens : ce que leur version de Landlock ne sait pas refuser l'est par le filtre d'appels.
#[test]
fn anciennes_versions_de_landlock() {
    use comicrust_web::scripts::lanceur::Politique;
    let d = tempfile::tempdir().unwrap();
    let r = d.path().canonicalize().unwrap();
    for x in ["bd", "travail", "data"] {
        std::fs::create_dir(r.join(x)).unwrap();
        std::fs::write(r.join(x).join("a"), "contenu").unwrap();
    }
    for version in 1..=7 {
        let p = Politique {
            enfermer: true,
            lecture: vec![],
            lot: None,
            livres: vec![r.join("bd")],
            ecrire_livres: false,
            travail: r.join("travail"),
            module: r.join("travail/python"),
            memoire: 1 << 30,
            version_max: Some(version),
        };
        let code = format!(
            "import os, signal\n{REFUSE}
r, serveur = {:?}, {}
refuse('lire', lambda: open(r + '/data/a').read())
refuse('tronquer', lambda: os.truncate(r + '/data/a', 0))
refuse('tronquer un livre', lambda: os.truncate(r + '/bd/a', 0))
refuse('tronquer en lecture', lambda: os.open(r + '/bd/a', os.O_RDONLY | os.O_TRUNC))
refuse('écrire', lambda: open(r + '/bd/a', 'a'))
for s in (0, signal.SIGCONT):
    refuse('signal', lambda: os.kill(serveur, s))
    if {version} < 6:
        refuse('signal à tous', lambda: os.kill(-1, s))
import fcntl, socket, struct
t, _ = os.pipe()
s, _ = socket.socketpair()
for d in (t, s.fileno()):
    refuse('F_SETOWN', lambda: fcntl.fcntl(d, fcntl.F_SETOWN, serveur))
    refuse('F_SETSIG', lambda: fcntl.fcntl(d, 10, signal.SIGKILL))
    refuse('F_SETOWN_EX', lambda: fcntl.fcntl(d, 15, struct.pack('ii', 1, serveur)))
for r_ in (0x8901, 0x8902):
    refuse('FIOSETOWN', lambda: fcntl.ioctl(s, r_, struct.pack('i', serveur)))
refuse('F_NOTIFY', lambda: fcntl.fcntl(os.open(r + '/bd', os.O_RDONLY), fcntl.F_NOTIFY, 1))
os.kill(0, 0)
open(r + '/travail/b', 'w').write('x')
assert open(r + '/bd/a').read() == 'contenu'
print('fini')",
            r.display().to_string(),
            std::process::id()
        );
        let s = std::process::Command::new(env!("CARGO_BIN_EXE_comicrust-web"))
            .args(p.arguments().unwrap())
            .args(["/usr/bin/env", "-i", "PATH=/usr/local/bin:/usr/bin", "python3", "-I", "-X", "utf8", "-c", &code])
            .output()
            .unwrap();
        let sortie = String::from_utf8_lossy(&s.stdout);
        assert!(sortie.contains("fini"), "version {version} : {sortie}{}", String::from_utf8_lossy(&s.stderr));
        for x in ["bd/a", "data/a"] {
            assert_eq!(std::fs::read(r.join(x)).unwrap(), b"contenu");
        }
    }
}

/// Rien de ce qu'un script laisse n'est exécuté par le suivant : ni module pris pour la bibliothèque standard, ni module
/// `comicrust` modifié, ni réglage de Python.
#[test]
fn aucun_code_laisse_au_script_suivant() {
    let mut a = Atelier::nouveau(actifs_en_ecriture);
    let marque = a.b.chemin("bd/execute");
    a.affirmer(&format!(
        "{REFUSE}
piege = 'open(%r, \"w\").write(\"x\")\\n' % {marque:?}
h = os.environ['HOME']
dossiers = [d for d in sys.path if os.path.isdir(d)] + [os.path.dirname(__file__), os.path.dirname(__file__) + '/lib']
for d in dossiers + [os.path.dirname(d) for d in sys.path if d.endswith('scripts-python')]:
    for n in ('json.py', 'comicrust.py', 'x.pth', 'usercustomize.py', 'sitecustomize.py'):
        refuse(d + '/' + n, lambda: open(d + '/' + n, 'w'))
    refuse(d + '/__pycache__', lambda: os.mkdir(d + '/__pycache__%d' % os.getpid()))
v = 'python%d.%d' % sys.version_info[:2]
for d in (h, h + '/python', h + '/.local/lib/' + v + '/site-packages', h + '/tmp'):
    os.makedirs(d, exist_ok=True)
    for n in ('json.py', 'comicrust.py', 'x.pth', 'usercustomize.py', 'sitecustomize.py', 'pythonstartup'):
        open(d + '/' + n, 'w').write(('import json; ' if n == 'x.pth' else '') + piege)
assert not os.path.exists({marque:?})"
    ));
    a.affirmer(&format!(
        "assert not os.path.exists({marque:?}), 'code du script précédent exécuté'
h = os.environ['HOME']
assert not [d for d in sys.path if d.startswith(h)], sys.path
assert comicrust.__file__ == h + '/python/comicrust.py', comicrust.__file__
try:
    1 / 0
except ZeroDivisionError as e:
    assert 'essai.py' in comicrust._format_error(e)"
    ));
}

/// Mémoire hors de la vue du gardien, et objets qui survivraient au script.
#[test]
fn memoire_cachee_refusee() {
    let mut a = Atelier::nouveau(actifs);
    a.affirmer(&format!(
        "{REFUSE}
import ctypes, mmap
libc = ctypes.CDLL(None, use_errno=True)
def appel(r):
    if r == -1:
        raise OSError(ctypes.get_errno(), '')
    return r
refuse('memfd', lambda: os.memfd_create('x'))
refuse('shmget', lambda: appel(libc.shmget(0, 1 << 20, 0o1600)))
refuse('semget', lambda: appel(libc.semget(0, 1, 0o1600)))
refuse('msgget', lambda: appel(libc.msgget(0, 0o1600)))
refuse('mémoire partagée anonyme', lambda: mmap.mmap(-1, 1 << 20))
refuse('/dev/zero', lambda: open('/dev/zero', 'rb'))
mmap.mmap(-1, 1 << 20, flags=mmap.MAP_PRIVATE | mmap.MAP_ANONYMOUS).close()"
    ));
}

/// Sans écriture activée, un livre ouvert en lecture ne permet de changer ni ses droits ni ses dates, même si le dossier est
/// monté en écriture ; `shutil.copy2` fonctionne quand même.
#[test]
fn attributs_des_livres_intacts() {
    use std::os::unix::fs::MetadataExt;
    let mut a = Atelier::nouveau(actifs);
    let avant = std::fs::metadata(a.fichier()).unwrap();
    let data = a.b.chemin("data");
    a.affirmer(&format!(
        "{REFUSE}
import ctypes, shutil
libc = ctypes.CDLL(None, use_errno=True)
f = open(books[0].file, 'rb')
os.fchmod(f.fileno(), 0)
os.utime(f.fileno(), (0, 0))
os.utime(books[0].file, (0, 0))
refuse('attribut', lambda: os.setxattr(f.fileno(), 'user.x', b'1'))
refuse('propriétaire', lambda: os.fchown(f.fileno(), 1, 1))
shutil.copy2(books[0].file, os.environ['TMPDIR'])
def suivre(d):
    n = libc.inotify_init()
    if libc.inotify_add_watch(n, d.encode(), 0xfff) == -1:
        raise OSError(ctypes.get_errno(), '')
refuse('inotify', lambda: suivre({data:?}))
refuse('inotify', lambda: suivre(os.path.dirname(books[0].file)))"
    ));
    let apres = std::fs::metadata(a.fichier()).unwrap();
    assert_eq!((avant.mode(), avant.mtime(), avant.uid()), (apres.mode(), apres.mtime(), apres.uid()));
}

/// Script tué en pleine écriture : ses fichiers provisoires disparaissent, et eux seuls.
#[test]
fn provisoires_d_un_script_tue() {
    let mut a = Atelier::nouveau(actifs_en_ecriture);
    let autres = [".webp-abc.tmp", ".comicrust-provisoire-0123-x.tmp", ".comicrust-provisoire-.tmp", "vrai.tmp"];
    for n in autres {
        std::fs::write(a.b.chemin(&format!("bd/{n}")), "x").unwrap();
    }
    a.ecrire(
        "p = os.path.dirname(books[0].file) + '/' + os.environ['COMICRUST_PROVISOIRE']
open(p + 'a.tmp', 'w').write('x')
open(p + 'garde.cbz', 'w').write('x')
os.kill(os.getpid(), signal.SIGKILL)",
    );
    let run = a.lancer();
    let f = a.terminer(run);
    assert_eq!(f.fin["etat"], "erreur");
    assert!(f.journal.contains("Fichiers provisoires du script supprimés : 1"), "{}", f.journal);
    let restes: Vec<String> = std::fs::read_dir(a.b.chemin("bd"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.starts_with(".comicrust") || n.ends_with(".tmp"))
        .collect();
    assert_eq!(restes.len(), autres.len() + 1, "{restes:?}");
}

/// Un script qui dérègle les tubes du gardien ne l'empêche pas de tout tuer.
#[test]
fn gardien_insensible_aux_tubes() {
    let mut a = Atelier::nouveau(actifs);
    let marque = format!("marque-tube-{}", std::process::id());
    a.ecrire(&format!(
        "os.set_blocking(2, False)
for _ in range(80):
    subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(600)', {marque:?}], stderr=subprocess.DEVNULL)
while True:
    try:
        os.write(2, b'x' * 65536)
    except BlockingIOError:
        pass"
    ));
    let run = a.lancer();
    assert_eq!(a.terminer(run).fin["etat"], "erreur");
    attendre_que("tous tués", || processus(&marque) == 0);
}

#[test]
fn petits_fils_detaches_tues() {
    let mut a = Atelier::nouveau(actifs);
    let marque = format!("marque-petit-fils-{}", std::process::id());
    let corps = format!(
        "code = '''
import os, sys, signal, time
signal.signal(signal.SIGTERM, signal.SIG_IGN)
if os.fork(): os._exit(0)
os.setsid()
if os.fork(): os._exit(0)
time.sleep(600)
'''
import textwrap
p = subprocess.Popen([sys.executable, '-c', textwrap.dedent(code), {marque:?}], stdin=subprocess.DEVNULL)
assert p.wait() == 0
time.sleep(3)"
    );
    a.ecrire(&corps);
    let run = a.lancer();
    attendre_que("petit-fils lancé", || processus(&marque) > 0);
    let debut = Instant::now();
    assert_eq!(a.terminer(run).fin["etat"], "termine");
    assert!(debut.elapsed() < Duration::from_secs(8), "{:?}", debut.elapsed());
    attendre_que("petit-fils tué", || processus(&marque) == 0);
}

#[test]
fn arret_force_memoire_et_processus() {
    let mut a = Atelier::nouveau(|r, c| {
        actifs(r, c);
        c.scripts.memoire = 256 << 20;
    });
    // Sourd à l'annulation, avec un fils : tout est tué.
    let marque = format!("marque-sourd-{}", std::process::id());
    a.ecrire(&format!(
        "subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(600)', {marque:?}])
print('pret')
while True:
    try:
        time.sleep(0.05)
    except BaseException:
        pass"
    ));
    let run = a.lancer();
    while !a.evenement(&["script:journal"]).1["texte"].as_str().unwrap().contains("pret") {}
    let args = json!({ "id": "essai", "hook": "Books", "ids": [a.livre] });
    assert_eq!(a.b.statut(&a.admin, "script_lancer", args), 409, "un script à la fois par compte");
    a.b.ok(&a.admin, "script_arreter", json!({ "runId": run }));
    assert_eq!(a.terminer(run).fin["etat"], "annule");
    attendre_que("fils tué", || processus(&marque) == 0);

    let f = a.executer("x = []\nwhile True:\n    x.append(b'x' * (16 << 20))");
    assert_eq!(f.fin["etat"], "erreur");
    assert!(f.fin["erreur"].as_str().unwrap().contains("MemoryError"), "{}", f.fin);
    // Mémoire répartie entre plusieurs processus.
    let f = a.executer(
        "for _ in range(4):
    subprocess.Popen([sys.executable, '-c', 'x = bytearray(100 << 20); import time; time.sleep(60)'])
time.sleep(60)",
    );
    assert!(f.journal.contains("Mio de mémoire"), "{} {}", f.fin, f.journal);
    let f = a.executer("for _ in range(80):\n    subprocess.Popen(['sleep', '60'])\ntime.sleep(60)");
    assert!(f.journal.contains("plus de 64 processus"), "{} {}", f.fin, f.journal);
}

#[test]
fn sortie_infinie_et_delai() {
    let mut a = Atelier::nouveau(|r, c| {
        actifs(r, c);
        c.scripts.delai = Duration::from_secs(3);
    });
    let f = a.executer("while True:\n    print('x' * 1000)\n    comicrust.progress(0.5, 'x' * 1000)");
    assert_eq!(f.fin["etat"], "erreur");
    assert!(f.fin["erreur"].as_str().unwrap().contains("délai maximum"), "{}", f.fin);
    assert!(f.journal.len() < 2 << 20, "{}", f.journal.len());
    // Le serveur répond toujours et le créneau est libre.
    a.affirmer("print('suite')");
}

// ───────────────────────────── Droits retirés, reprise ─────────────────────────────

#[test]
fn compte_supprime_pendant_un_script() {
    let mut a = Atelier::nouveau(actifs);
    a.b.ok(&a.admin, "compte_creer", json!({ "identifiant": "bruno", "motDePasse": MDP, "admin": true }));
    let bruno = Banc::cookie(&a.b.connexion("bruno", MDP));
    a.b.ok(&bruno, "configurer_premier_demarrage", json!({ "choix": { "mode": "autonome" } }));
    let marque = format!("marque-compte-{}", std::process::id());
    let code = format!(
        "#@Name Long\n#@Hook Library\n#@Key long\ndef g(books):\n    import subprocess, sys, time\n    \
         subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(600)', {marque:?}])\n    time.sleep(600)\n"
    );
    std::fs::write(a.b.chemin("scripts/long.py"), code).unwrap();
    a.b.ok(&bruno, "scripts_recharger", json!({}));
    a.b.ok(&bruno, "script_lancer", json!({ "id": "long", "hook": "Library", "ids": [] }));
    attendre_que("script lancé", || processus(&marque) > 0);
    // Les événements du script de Bruno ne vont pas à Alice.
    a.ecrire("print('à moi')");
    let run = a.lancer();
    let f = a.terminer(run);
    assert!(f.journal.contains("à moi") && !f.journal.contains("Long"), "{}", f.journal);
    a.b.ok(&a.admin, "compte_supprimer", json!({ "identifiant": "bruno" }));
    assert_eq!(processus(&marque), 0, "arrêté avant la réponse");
}

#[test]
fn arret_du_serveur() {
    let a = Atelier::nouveau(actifs);
    let marque = format!("marque-arret-{}", std::process::id());
    a.ecrire(&format!(
        "subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(600)', {marque:?}])\ntime.sleep(600)"
    ));
    a.lancer();
    attendre_que("script lancé", || processus(&marque) > 0);
    let debut = Instant::now();
    a.b.serveur.fermer();
    assert!(debut.elapsed() < Duration::from_secs(10), "{:?}", debut.elapsed());
    assert_eq!(processus(&marque), 0);
}

#[test]
fn question_retrouvee_apres_un_rechargement() {
    let mut a = Atelier::nouveau(actifs);
    a.ecrire(
        "print('avant')\nr = comicrust.ask('Nom ?', 'x')\nprint('réponse', r)\n\
              comicrust.open_url('https://exemple.fr/a')\ncomicrust.clipboard_set('texte')",
    );
    assert_eq!(a.b.ok(&a.admin, "script_etat", json!({})), Value::Null);
    let run = a.lancer();
    let (_, q) = a.evenement(&["script:question"]);
    // Page rechargée : l'état se rejoue.
    let etat = a.b.ok(&a.admin, "script_etat", json!({}));
    assert_eq!(etat["runId"], json!(run));
    let evenements = etat["evenements"].as_array().unwrap();
    assert_eq!(evenements.last().unwrap(), &json!({ "nom": "script:question", "charge": q }));
    assert!(etat.to_string().contains("avant"));
    a.b.ok(&a.admin, "script_repondre", json!({ "runId": run, "reqId": q["reqId"], "valeur": "Lecteur" }));
    let (_, url) = a.evenement(&["script:ouvrir-url"]);
    assert_eq!(url, json!({ "runId": run, "url": "https://exemple.fr/a" }));
    assert_eq!(a.evenement(&["script:copier-texte"]).1["texte"], "texte");
    a.terminer(run.clone());
    let etat = a.b.ok(&a.admin, "script_etat", json!({ "runId": run })).to_string();
    assert!(etat.contains("réponse Lecteur") && etat.contains("script:fin") && !etat.contains("script:question"));
}

// ───────────────────────────── Réglages, chemins ─────────────────────────────

#[test]
fn secrets_chiffres_et_jamais_rendus() {
    let mut a = Atelier::nouveau(actifs);
    a.affirmer(
        "s = comicrust.settings()
s['cle_api'] = 'CleFictive42'
s.mark_secret('cle_api')
s['autre'] = 'clair'
s.save()",
    );
    let lus = a.b.ok(&a.admin, "script_reglages_lire", json!({ "id": "essai" }));
    assert_eq!((&lus["cle_api"], &lus["autre"]), (&json!("••••"), &json!("clair")));
    // Relu par le script, après un redémarrage compris ; absent de tout le dossier de données.
    let Atelier { b, .. } = a;
    let b = b.relancer();
    let admin = Banc::cookie(&b.connexion("alice", MDP));
    let livre = b.ok(
        &admin,
        "lister_livres",
        json!({ "requete": { "tri": "serie", "sensTri": "asc", "debut": 0, "nombre": 1 } }),
    )["livres"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let flux = b.flux(&admin);
    let mut a = Atelier { b, admin, livre, flux };
    a.affirmer("assert comicrust.settings()['cle_api'] == 'CleFictive42'");
    let sortie =
        std::process::Command::new("grep").args(["-rl", "CleFictive42", &a.b.chemin("data")]).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&sortie.stdout), "", "secret en clair sur le disque");
    // Un autre administrateur a ses propres réglages.
    a.b.ok(&a.admin, "compte_creer", json!({ "identifiant": "bruno", "motDePasse": MDP, "admin": true }));
    let bruno = Banc::cookie(&a.b.connexion("bruno", MDP));
    assert_eq!(a.b.ok(&bruno, "script_reglages_lire", json!({ "id": "essai" })), json!({}));
}

#[test]
fn choix_de_chemin_pour_un_script() {
    let a = Atelier::nouveau(actifs);
    let r = a.b.ok(&a.admin, "lister_repertoire", json!({ "chemin": null, "pourScript": true }));
    let genres: Vec<(&str, bool)> = r["racines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| (x["genre"].as_str().unwrap(), x["ecriture"].as_bool().unwrap()))
        .collect();
    assert_eq!(genres, [("bibliotheque", false), ("travail", true)]);
    let travail = r["racines"][1]["chemin"].as_str().unwrap().to_string();
    assert!(travail.ends_with("/travail-scripts"));
    let voir = |c: &str| a.b.statut(&a.admin, "lister_repertoire", json!({ "chemin": c, "pourScript": true }));
    assert_eq!((voir(&travail), voir(&a.b.chemin("bd"))), (200, 200));
    std::os::unix::fs::symlink(a.b.chemin("data"), format!("{travail}/lien")).unwrap();
    for non in [a.b.chemin("data"), a.b.chemin("extraction"), format!("{travail}/lien"), format!("{travail}/..")] {
        assert_eq!(voir(&non), 403, "{non}");
    }
    // Sans `pourScript`, le dossier de travail reste hors des racines.
    assert_eq!(a.b.statut(&a.admin, "lister_repertoire", json!({ "chemin": travail })), 403);
}

// ───────────────────────────── Application ─────────────────────────────

#[test]
fn renommage_refuse_sans_ecriture_mais_fiche_modifiee() {
    let mut a = Atelier::nouveau(actifs);
    let f = a.affirmer(
        "books[0].series = 'Série neuve'\n\
         comicrust.rename_file(books[0], os.path.join(os.path.dirname(books[0].file), 'Neuf.cbz'))",
    );
    let ap = a.b.ok(&a.admin, "script_apercu", json!({ "runId": f.run }));
    let ligne = ap["lignes"].as_array().unwrap().iter().find(|l| l["genre"] == "renommage").unwrap();
    assert!(ligne["conflit"].as_str().unwrap().contains("Sur ce serveur, les scripts"), "{ap}");
    let bilan = a.appliquer(&f.run);
    assert_eq!((&bilan["fiches"], &bilan["renommages"]), (&json!(1), &json!(0)), "{bilan}");
    assert!(Path::new(&a.b.chemin("bd/Album 01.cbz")).is_file());
}

#[test]
fn renommages_verifies_et_dossiers_vides() {
    let mut a = Atelier::nouveau(actifs_en_ecriture);
    std::fs::write(a.b.chemin("bd/Serie/Pris.cbz"), "autre").unwrap();
    std::os::unix::fs::symlink(a.b.chemin("dehors"), a.b.chemin("bd/lien")).unwrap();
    for (vers, attendu) in [
        ("../dehors/x.cbz", "interdits"),
        ("lien/x.cbz", "bibliothèque"),
        ("Serie/PRIS.cbz", "existe déjà"),
        ("Serie/a?.cbz", "interdit sous Windows"),
        ("Serie/CON.cbz", "réservé"),
    ] {
        let f = a.affirmer(&format!("comicrust.rename_file(books[0], {:?})", a.b.chemin("bd") + "/" + vers));
        let ap = a.b.ok(&a.admin, "script_apercu", json!({ "runId": f.run }));
        let conflit = ap["lignes"][0]["conflit"].as_str().unwrap_or_else(|| panic!("{vers} : {ap}"));
        assert!(conflit.contains(attendu), "{vers} : {conflit}");
        assert_eq!(a.appliquer(&f.run)["renommages"], 0, "{vers}");
    }
    let vers = a.b.chemin("bd/serie/Tome 1.cbz");
    let f = a.affirmer(&format!("comicrust.rename_file(books[0], {vers:?})"));
    // Destination prise entre l'aperçu et l'application : rien n'est remplacé.
    std::fs::write(a.b.chemin("bd/Serie/TOME 1.cbz"), "arrivé entre-temps").unwrap();
    let bilan = a.appliquer(&f.run);
    assert_eq!(bilan["renommages"], 0, "{bilan}");
    std::fs::remove_file(a.b.chemin("bd/Serie/TOME 1.cbz")).unwrap();
    let f = a.affirmer(&format!("comicrust.rename_file(books[0], {vers:?})"));
    assert_eq!(a.appliquer(&f.run)["renommages"], 1);
    assert_eq!(a.fichier(), a.b.chemin("bd/Serie/Tome 1.cbz"), "dossier existant réutilisé malgré la casse");
    assert!(Path::new(&a.fichier()).is_file() && !Path::new(&a.b.chemin("bd/serie")).exists());

    // Retour, avec proposition de supprimer des dossiers : jamais hors de la bibliothèque.
    std::fs::create_dir(a.b.chemin("dehors/vide")).unwrap();
    std::fs::create_dir(a.b.chemin("bd/Vide")).unwrap();
    let f = a.affirmer(&format!(
        "comicrust.rename_file(books[0], {:?})\ncomicrust.remove_empty_dirs_after_apply([{:?}, {:?}])",
        a.b.chemin("bd/Album 01.cbz"),
        a.b.chemin("dehors/vide"),
        a.b.chemin("bd/Vide")
    ));
    let bilan = a.appliquer(&f.run);
    assert_eq!(bilan["dossiersVides"], json!([a.b.chemin("bd/Vide")]), "{bilan}");
    a.b.ok(&a.admin, "script_dossiers_vides", json!({ "runId": f.run, "confirmer": true }));
    assert!(!Path::new(&a.b.chemin("bd/Vide")).exists() && Path::new(&a.b.chemin("dehors/vide")).exists());
}

/// Le script d'exemple de la notice fonctionne tel qu'il y est écrit.
#[test]
fn exemple_de_la_notice() {
    let mut a = Atelier::nouveau(actifs);
    let notice = include_str!("../../../docs/docker/INSTALLATION.md");
    let bloc = notice.split("```python\n").nth(1).unwrap().split("```").next().unwrap();
    let code: String = bloc.lines().map(|l| format!("{}\n", l.strip_prefix("   ").unwrap_or(l))).collect();
    std::fs::write(a.b.chemin("scripts/a_relire.py"), code).unwrap();
    let e = a.b.ok(&a.admin, "scripts_recharger", json!({}));
    assert!(e.to_string().contains("perso/a_relire.py") && e["avertissements"] == json!([]), "{e}");
    let args = json!({ "id": "exemple-a-relire", "hook": "Books", "ids": [a.livre] });
    let run = a.b.ok(&a.admin, "script_lancer", args).as_str().unwrap().to_string();
    let f = a.terminer(run);
    assert!(f.journal.contains("1 livre(s) traité(s)"), "{}", f.journal);
    assert_eq!(a.appliquer(&f.run)["fiches"], 1);
    assert!(a.b.ok(&a.admin, "detail_livre", json!({ "id": a.livre })).to_string().contains("à relire"));
}

/// Chaque commande des scripts fournis tourne dans l'enceinte, sous Linux, sans réponse de l'utilisateur.
#[test]
fn scripts_fournis_sous_linux() {
    let mut a = Atelier::nouveau(actifs_en_ecriture);
    let e = a.b.ok(&a.admin, "scripts_lister", json!({}));
    let nulle_part = json!({ "url_base": "http://127.0.0.1:1", "cle_api": "CleFictive" });
    for id in ["Bedetheque2", "comic-vine"] {
        a.b.ok(&a.admin, "script_reglages_ecrire", json!({ "id": id, "valeurs": nulle_part }));
    }
    let mut vus = 0;
    for s in e["scripts"].as_array().unwrap() {
        assert_eq!(s["origine"], "fourni");
        for hook in s["hooks"].as_array().unwrap().iter().filter(|h| *h != "Editor") {
            let ids = if hook == "Books" { json!([a.livre]) } else { json!([]) };
            let args = json!({ "id": s["id"], "hook": hook, "ids": ids });
            let run = a.b.ok(&a.admin, "script_lancer", args);
            let mut journal = String::new();
            loop {
                let attendus = ["script:question", "script:formulaire", "script:choix", "script:journal", "script:fin"];
                let (nom, c) = a.evenement(&attendus);
                match nom.as_str() {
                    _ if c["runId"] != run => {}
                    "script:journal" => journal.push_str(&format!("{}\n", c["texte"].as_str().unwrap())),
                    "script:fin" => {
                        assert_eq!(c["etat"], "termine", "{} ({hook}) : {c}\n{journal}", s["id"]);
                        break;
                    }
                    _ => {
                        journal.push_str(&format!("{}\n", c["texte"].as_str().unwrap_or_default()));
                        let args = json!({ "runId": run, "reqId": c["reqId"], "valeur": null });
                        a.b.ok(&a.admin, "script_repondre", args);
                    }
                }
            }
            for non in ["Traceback", "PermissionError", "Permission denied", ".exe", "invite de commandes"] {
                assert!(!journal.contains(non), "{} ({hook}) : {journal}", s["id"]);
            }
            vus += 1;
        }
    }
    assert!(vus >= 14, "{vus} commandes seulement");
}

/// MCP n'annule pas l'application d'un script : des fichiers de livres seraient déplacés.
#[test]
fn annulation_par_l_interface_seulement() {
    let mut a = Atelier::nouveau(actifs_en_ecriture);
    let f = a.affirmer(&format!("comicrust.rename_file(books[0], {:?})", a.b.chemin("bd/Neuf/b.cbz")));
    assert_eq!(a.appliquer(&f.run)["renommages"], 1);
    let jeton = a.b.ok(&a.admin, "jeton_creer", json!({ "libelle": "x" }))["jeton"].as_str().unwrap().to_string();
    let corps = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "executer_commande",
        "arguments": { "nom": "annuler_derniere_action", "arguments": {} } } });
    let auth = format!("Bearer {jeton}");
    let e = [("Authorization", auth.as_str()), ("Content-Type", "application/json")];
    let r = a.b.requete("POST", "/mcp", &e, corps.to_string().as_bytes()).texte();
    assert!(r.contains("403"), "{r}");
    assert!(Path::new(&a.b.chemin("bd/Neuf/b.cbz")).is_file());
    a.b.ok(&a.admin, "annuler_derniere_action", json!({}));
    assert!(Path::new(&a.b.chemin("bd/Album 01.cbz")).is_file());
}

/// Script fourni, tel qu'il sera dans l'image : conversion en WebP, fiche à jour, original jamais perdu.
#[test]
fn conversion_en_webp() {
    let pillow = std::process::Command::new("/usr/bin/env")
        .args(["python3", "-I", "-c", "from PIL import features; assert features.check('webp')"])
        .output();
    if !pillow.is_ok_and(|s| s.status.success()) {
        assert!(std::env::var_os("COMICRUST_EXIGER_PILLOW").is_none(), "Pillow absent");
        eprintln!("Pillow absent : test ignoré");
        return;
    }
    let mut a = Atelier::nouveau(actifs_en_ecriture);
    let fichier = a.fichier();
    // Pages en BMP : le WebP est plus léger.
    {
        use std::io::Write;
        let mut z = zip::ZipWriter::new(std::fs::File::create(&fichier).unwrap());
        for i in 0..3u32 {
            let taille = 54 + 200 * 200 * 3u32;
            let mut bmp = b"BM".to_vec();
            for v in [taille, 0, 54, 40, 200, 200, 1 | 24 << 16, 0, 200 * 200 * 3, 2835, 2835, 0, 0] {
                bmp.extend(v.to_le_bytes());
            }
            bmp.resize(taille as usize, (i * 40) as u8);
            z.start_file(format!("p{i}.bmp"), zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(&bmp).unwrap();
        }
        z.finish().unwrap();
    }
    // Droits d'un partage : le groupe écrit, et ce n'est pas celui du serveur (essai possible en root seulement).
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    std::fs::set_permissions(&fichier, std::fs::Permissions::from_mode(0o664)).unwrap();
    let _ = std::os::unix::fs::chown(&fichier, None, Some(1234));
    let groupe = std::fs::metadata(&fichier).unwrap().gid();
    a.b.ok(&a.admin, "script_reglages_ecrire", json!({ "id": "convertir-webp", "valeurs": { "sauvegarde": true } }));
    let args = json!({ "id": "convertir-webp", "hook": "Books", "ids": [a.livre] });
    let run = a.b.ok(&a.admin, "script_lancer", args).as_str().unwrap().to_string();
    let mut journal = String::new();
    loop {
        let (nom, c) = a.evenement(&["script:question", "script:fin", "script:journal"]);
        match nom.as_str() {
            "script:question" => {
                let v = if c["genre"] == "ask" { json!(true) } else { Value::Null };
                journal.push_str(c["texte"].as_str().unwrap());
                a.b.ok(&a.admin, "script_repondre", json!({ "runId": run, "reqId": c["reqId"], "valeur": v }));
            }
            "script:fin" => {
                assert_eq!(c["etat"], "termine", "{c} {journal}");
                break;
            }
            _ => journal.push_str(c["texte"].as_str().unwrap()),
        }
    }
    assert!(journal.contains("1 livre(s) converti(s)") && journal.contains("fiches mises à jour : 1"), "{journal}");
    assert!(journal.contains("dès la fin du script") && !journal.contains("prochaine analyse"), "{journal}");
    for f in [fichier.clone(), a.b.chemin("bd/Originaux-avant-WebP/Album 01.cbz")] {
        let m = std::fs::metadata(&f).unwrap();
        assert_eq!((m.mode() & 0o777, m.gid()), (0o664, groupe), "{f} : droits de l'original");
    }
    let z = zip::ZipArchive::new(std::fs::File::open(&fichier).unwrap()).unwrap();
    assert!(z.file_names().all(|n| n.ends_with(".webp")));
    let d = a.b.ok(&a.admin, "detail_livre", json!({ "id": a.livre }));
    let taille = std::fs::metadata(&fichier).unwrap().len();
    assert!(d.to_string().contains(&taille.to_string()), "taille {taille} absente de la fiche : {d}");
}

/// Bibliothèque personnelle : les scripts fournis, de bout en bout.
#[test]
fn parcours_bibliotheque_personnelle() {
    let a = Atelier::nouveau(actifs_en_ecriture);
    let Atelier { b, admin, livre, flux } = a;
    drop(flux);
    fournis::parcours(b, admin, &livre, actifs, |_, _| {});
}

/// Fichier et fiche séparés par une coupure : le serveur ne remet le fichier que s'il a le droit d'écrire dans la
/// bibliothèque.
#[test]
fn reparation_apres_coupure_seulement_avec_l_ecriture() {
    let b = Banc::regle(Delais::default(), |r, c| {
        if r.join("ecrire").exists() {
            actifs_en_ecriture(r, c);
        } else if r.join("actifs").exists() {
            actifs(r, c);
        }
    });
    let livre = b.bibliotheque(&b.admin());
    let (ici, ailleurs) = (b.chemin("bd/Album 01.cbz"), b.chemin("bd/Neuf/Album.cbz"));
    std::fs::create_dir(b.chemin("bd/Neuf")).unwrap();
    std::fs::rename(&ici, &ailleurs).unwrap();
    let journal = b.profil("alice").join("deplacements-en-cours.json");
    let note = json!([{ "source": "personnelle", "livre": livre, "de": ici, "vers": ailleurs }]);
    std::fs::write(&journal, note.to_string()).unwrap();
    let rouvrir = |b: Banc| {
        let b = b.relancer();
        let c = Banc::cookie(&b.connexion("alice", MDP));
        b.ok(&c, "ouvrir_bibliotheque", json!({}));
        b
    };
    let mut b = b;
    for marque in [None, Some("actifs")] {
        if let Some(m) = marque {
            std::fs::write(b.chemin(m), "").unwrap();
        }
        b = rouvrir(b);
        assert!(!Path::new(&ici).exists() && Path::new(&ailleurs).is_file(), "{marque:?}");
        assert_eq!(std::fs::read_to_string(&journal).unwrap(), note.to_string(), "note gardée");
    }
    std::fs::write(b.chemin("ecrire"), "").unwrap();
    let _b = rouvrir(b);
    assert!(Path::new(&ici).is_file() && !Path::new(&ailleurs).exists());
    assert!(!journal.exists());
}

/// La dernière image donnée à `progress` arrive au navigateur, même si le script n'appelle plus rien.
#[test]
fn derniere_image_de_progression_transmise() {
    let mut a = Atelier::nouveau(actifs);
    a.ecrire(
        "gif = b'GIF89a\\x01\\x00\\x01\\x00\\x80\\x00\\x00\\x00\\x00\\x00\\xff\\xff\\xff,\\x00\\x00\\x00\\x00\\x01\\x00\\x01\\x00\\x00\\x02\\x02D\\x01\\x00;'\n\
         comicrust.progress(0.5, 'un', image=gif)\n\
         comicrust.progress(1.0, 'deux', detail='fin', image=gif)\n\
         time.sleep(4)",
    );
    let run = a.lancer();
    let debut = Instant::now();
    loop {
        let (nom, c) = a.evenement(&["script:progression", "script:fin"]);
        assert_eq!(nom, "script:progression", "script fini avant l'image : {c}");
        if c["detail"] == "fin" && c["image"].is_string() {
            break;
        }
    }
    assert!(debut.elapsed() < Duration::from_secs(4), "avant la fin du script");
    a.b.ok(&a.admin, "script_arreter", json!({ "runId": run }));
}
