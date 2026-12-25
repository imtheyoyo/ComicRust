//! Lanceur des scripts : `comicrust-web` se relance lui-même, deux fois (aucun code délicat entre `fork` et `exec`).
//!
//! 1. **Gardien** ([`GARDIEN`]) : lancé par le serveur, jamais enfermé, il ne lit rien du script. Il adopte tous les
//!    processus du script, même détachés, surveille leur nombre et leur mémoire, et les tue tous quand Python se
//!    termine, quand le serveur le demande (`SIGTERM`) ou disparaît.
//! 2. **Enfermé** ([`ENFERME`]) : pose les limites, les règles du noyau ([`super::noyau`]),
//!    puis se remplace par Python.

use super::noyau::{self, droits, Enceinte};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// Premier argument du gardien, suivi de la [`Politique`] en JSON, de Python et de ses arguments.
pub const GARDIEN: &str = "--lancer-script";
const ENFERME: &str = "--script-enferme";

/// Processus d'un script, fils compris.
const PROCESSUS_MAX: usize = 64;
const FICHIERS_OUVERTS: u64 = 1024;
const TAILLE_FICHIER: u64 = 8 << 30;
/// Dernier recours : le noyau compte ici tous les fils de l'utilisateur, serveur compris.
const FILS_UTILISATEUR: u64 = 4096;
const SURVEILLANCE: Duration = Duration::from_millis(200);
/// Codes de sortie du lanceur lui-même.
const ECHEC: i32 = 126;
const LIMITE: i32 = 125;

/// Ce qu'un script a le droit de faire. Aucun secret : visible dans la liste des processus.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Politique {
    /// Faux : `COMICRUST_SCRIPTS_SANS_PROTECTION=1`.
    pub enfermer: bool,
    /// Lecture et exécution, en plus du système.
    pub lecture: Vec<PathBuf>,
    /// Lot de scripts mis à jour, dans `/data` : ce dossier précis, lecture seule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lot: Option<PathBuf>,
    /// Bibliothèques.
    pub livres: Vec<PathBuf>,
    pub ecrire_livres: bool,
    /// Dossier de travail du compte.
    pub travail: PathBuf,
    /// Dossier du module `comicrust.py`, en lecture seule.
    pub module: PathBuf,
    /// Mémoire en octets.
    pub memoire: u64,
    /// Se comporter comme une version plus ancienne de Landlock (essais).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_max: Option<i32>,
}

impl Politique {
    /// Dossier temporaire, vidé à chaque lancement.
    pub fn temporaire(&self) -> PathBuf {
        self.travail.join("tmp")
    }

    /// Arguments du lanceur, avant Python et les siens.
    pub fn arguments(&self) -> Result<Vec<OsString>, String> {
        let json = serde_json::to_string(self).map_err(|e| e.to_string())?;
        Ok(vec![GARDIEN.into(), json.into()])
    }
}

/// Partie du système utile à Python : programmes, bibliothèques, certificats, noms de domaine, fuseaux.
const SYSTEME: &[&str] = &["/usr", "/lib", "/lib64", "/bin", "/opt", "/etc/alternatives"];
const REGLAGES_SYSTEME: &[&str] = &[
    "/etc/ld.so.cache",
    "/etc/ssl",
    "/etc/ca-certificates",
    "/etc/resolv.conf",
    "/etc/hosts",
    "/etc/host.conf",
    "/etc/gai.conf",
    "/etc/nsswitch.conf",
    "/etc/services",
    "/etc/protocols",
    "/etc/passwd",
    "/etc/group",
    "/etc/localtime",
    "/etc/timezone",
    "/etc/mime.types",
    "/dev/random",
    "/dev/urandom",
];

/// À appeler au tout début de `main` : si ce processus est un lanceur, ne revient pas.
pub fn si_lanceur() {
    let mut args = std::env::args_os().skip(1);
    let premier = args.next();
    let role = premier.as_deref().and_then(|a| a.to_str()).unwrap_or_default();
    if role != GARDIEN && role != ENFERME {
        return;
    }
    let politique = args
        .next()
        .and_then(|a| a.into_string().ok())
        .ok_or_else(|| "politique absente".to_string())
        .and_then(|a| serde_json::from_str::<Politique>(&a).map(|p| (p, a)).map_err(|e| e.to_string()));
    let commande: Vec<OsString> = args.collect();
    let r = match politique {
        Err(e) => Err(e),
        Ok(_) if commande.is_empty() => Err("commande absente".into()),
        Ok((p, texte)) if role == GARDIEN => garder(&p, &texte, &commande),
        Ok((p, _)) => Err(enfermer(&p, &commande)),
    };
    std::process::exit(r.unwrap_or_else(|e| {
        eprintln!("Lanceur de scripts : {e}");
        ECHEC
    }))
}

// ───────────────────────────── Enfermé ─────────────────────────────

fn limiter(quoi: libc::__rlimit_resource_t, valeur: u64) -> Result<(), String> {
    let mut r = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY : `r` vit pendant les deux appels.
    let ok = unsafe {
        libc::getrlimit(quoi, &mut r) == 0 && {
            let v = valeur.min(r.rlim_max);
            r = libc::rlimit { rlim_cur: v, rlim_max: v };
            libc::setrlimit(quoi, &r) == 0
        }
    };
    if ok {
        Ok(())
    } else {
        Err(format!("limite refusée : {}", std::io::Error::last_os_error()))
    }
}

/// Enferme ce processus puis le remplace par Python. Ne rend la main qu'en cas d'échec, rendu en texte.
fn enfermer(p: &Politique, commande: &[OsString]) -> String {
    match preparer(p) {
        Ok(()) => {
            let e = Command::new(&commande[0]).args(&commande[1..]).exec();
            format!("Python impossible à lancer ({}) : {e}", commande[0].to_string_lossy())
        }
        Err(e) => e,
    }
}

fn preparer(p: &Politique) -> Result<(), String> {
    let gardien = std::os::unix::process::parent_id();
    // SAFETY : aucun pointeur. Le script disparaît avec son gardien, et a sa propre session.
    unsafe {
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
        libc::setsid();
        // Rien d'autre que les trois flux ne passe à Python.
        libc::syscall(libc::SYS_close_range, 3u32, u32::MAX, libc::CLOSE_RANGE_CLOEXEC);
    }
    if std::os::unix::process::parent_id() != gardien {
        return Err("gardien disparu".into());
    }
    limiter(libc::RLIMIT_CORE, 0)?;
    limiter(libc::RLIMIT_AS, p.memoire)?;
    limiter(libc::RLIMIT_FSIZE, TAILLE_FICHIER)?;
    limiter(libc::RLIMIT_NOFILE, FICHIERS_OUVERTS)?;
    limiter(libc::RLIMIT_NPROC, FILS_UTILISATEUR)?;
    let fermeture = |e: std::io::Error| format!("enfermement impossible : {e}");
    noyau::sans_nouveaux_droits().map_err(fermeture)?;
    let mut version = 0;
    if p.enfermer {
        version = noyau::version_landlock()?.min(p.version_max.unwrap_or(i32::MAX));
        let e = Enceinte::nouvelle(version).map_err(fermeture)?;
        let regles = SYSTEME
            .iter()
            .map(|c| (Path::new(*c), droits::LIRE | droits::EXECUTER))
            .chain(REGLAGES_SYSTEME.iter().map(|c| (Path::new(*c), droits::LIRE)))
            .chain([(Path::new("/dev/null"), droits::LIRE_FICHIER | droits::ECRIRE_FICHIER | droits::TRONQUER)])
            .chain(p.lecture.iter().map(|c| (c.as_path(), droits::LIRE | droits::EXECUTER)))
            .chain(
                p.livres.iter().map(|c| (c.as_path(), if p.ecrire_livres { droits::MODIFIER } else { droits::LIRE })),
            )
            .chain([(p.module.as_path(), droits::LIRE)])
            .chain(p.lot.iter().map(|c| (c.as_path(), droits::LIRE)))
            .chain([(p.travail.as_path(), droits::TOUT)]);
        // Debian range des réglages de Python dans /etc/python3.x.
        let python = std::fs::read_dir("/etc").into_iter().flatten().flatten().map(|e| e.path());
        let python: Vec<PathBuf> =
            python.filter(|c| c.file_name().is_some_and(|n| n.to_string_lossy().starts_with("python"))).collect();
        let regles = regles.chain(python.iter().map(|c| (c.as_path(), droits::LIRE)));
        for (chemin, permis) in regles {
            e.permettre(chemin, permis).map_err(|e| format!("enfermement impossible ({}) : {e}", chemin.display()))?;
        }
        e.fermer().map_err(fermeture)?;
    }
    // Déjà enfermé : un lien laissé là par un script précédent ne mène nulle part.
    let tmp = p.temporaire();
    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::remove_file(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| format!("dossier temporaire du script : {e}"))?;
    if p.enfermer {
        noyau::filtrer_appels(version, p.ecrire_livres).map_err(fermeture)?;
    }
    Ok(())
}

// ───────────────────────────── Gardien ─────────────────────────────

/// Lance le script et attend sa fin. Rend le code de sortie à reprendre.
fn garder(p: &Politique, texte: &str, commande: &[OsString]) -> Result<i32, String> {
    // Ensemble de signaux attendus par `sigtimedwait`, donc bloqués. Python repart sans signal bloqué : la
    // bibliothèque standard remet le masque à zéro dans un processus fils.
    // SAFETY : structures locales initialisées par les appels, valides pendant ceux-ci.
    let signaux = unsafe {
        let mut s: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut s);
        for n in [libc::SIGCHLD, libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::sigaddset(&mut s, n);
        }
        libc::sigprocmask(libc::SIG_BLOCK, &s, std::ptr::null_mut());
        // Tout processus du script dont le parent se termine est adopté ici.
        if libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) != 0 {
            return Err(format!("adoption des processus refusée : {}", std::io::Error::last_os_error()));
        }
        s
    };
    let serveur = std::os::unix::process::parent_id();
    let moi = std::env::current_exe().map_err(|e| e.to_string())?;
    let fils = Command::new(moi)
        .arg(ENFERME)
        .arg(texte)
        .args(commande)
        .spawn()
        .map_err(|e| format!("processus du script impossible à créer : {e}"))?;
    let principal = fils.id() as i32;
    let mut code = None;
    let mut message = None;
    let mut mesure = Instant::now();
    while code.is_none() {
        let attente = libc::timespec { tv_sec: 0, tv_nsec: SURVEILLANCE.subsec_nanos() as libc::c_long };
        // SAFETY : `signaux` et `attente` vivent pendant l'appel ; aucune information demandée.
        let recu = unsafe { libc::sigtimedwait(&signaux, std::ptr::null_mut(), &attente) };
        if [libc::SIGTERM, libc::SIGINT, libc::SIGHUP].contains(&recu) || std::os::unix::process::parent_id() != serveur
        {
            code = Some(128 + libc::SIGTERM);
        }
        while let Some((pid, statut)) = recuperer() {
            if pid == principal {
                let s = std::process::ExitStatus::from_raw(statut);
                code = Some(s.code().unwrap_or_else(|| 128 + s.signal().unwrap_or_default()));
            }
        }
        if code.is_none() && mesure.elapsed() >= SURVEILLANCE {
            mesure = Instant::now();
            let vivants = descendance();
            let memoire: u64 = vivants.iter().map(|pid| memoire_de(*pid)).sum();
            if vivants.len() > PROCESSUS_MAX {
                message = Some(format!("Script arrêté : plus de {PROCESSUS_MAX} processus."));
                code = Some(LIMITE);
            } else if memoire > p.memoire {
                message = Some(format!("Script arrêté : plus de {} Mio de mémoire.", p.memoire >> 20));
                code = Some(LIMITE);
            }
        }
    }
    tout_tuer();
    if let Some(m) = message {
        // Après coup, et sans `eprintln!`, qui panique si l'écriture échoue : le script a pu dérégler ce tube.
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), "{m}");
    }
    Ok(code.unwrap_or(ECHEC))
}

/// Un processus terminé, s'il y en a un.
fn recuperer() -> Option<(i32, i32)> {
    let mut statut = 0;
    // SAFETY : `statut` vit pendant l'appel.
    let pid = unsafe { libc::waitpid(-1, &mut statut, libc::WNOHANG) };
    (pid > 0).then_some((pid, statut))
}

/// Processus vivants descendant de celui-ci.
fn descendance() -> Vec<i32> {
    let mut enfants: HashMap<i32, Vec<i32>> = HashMap::new();
    for e in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<i32>().ok()) else { continue };
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
        // « pid (nom, qui peut contenir n'importe quoi) état parent … »
        let Some((_, suite)) = stat.rsplit_once(')') else { continue };
        let mut champs = suite.split_whitespace();
        if champs.next() == Some("Z") {
            continue;
        }
        if let Some(parent) = champs.next().and_then(|p| p.parse().ok()) {
            enfants.entry(parent).or_default().push(pid);
        }
    }
    let (mut vus, mut pile) = (HashSet::new(), vec![std::process::id() as i32]);
    while let Some(p) = pile.pop() {
        for e in enfants.remove(&p).unwrap_or_default() {
            if vus.insert(e) {
                pile.push(e);
            }
        }
    }
    vus.into_iter().collect()
}

/// Mémoire occupée, en octets, partie mise en réserve sur le disque comprise.
fn memoire_de(pid: i32) -> u64 {
    let etat = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    let ko = |nom: &str| -> u64 {
        let ligne = etat.lines().find_map(|l| l.strip_prefix(nom));
        ligne.and_then(|l| l.split_whitespace().next()?.parse().ok()).unwrap_or(0)
    };
    (ko("VmRSS:") + ko("VmSwap:")) << 10
}

/// Tue tous les processus du script, y compris ceux qui naissent pendant ce temps.
fn tout_tuer() {
    let fin = Instant::now() + Duration::from_secs(4);
    loop {
        let vivants = descendance();
        for signal in [libc::SIGSTOP, libc::SIGKILL] {
            for pid in &vivants {
                // SAFETY : descendants de ce processus, qui seul les récupère : leur numéro est encore le leur.
                unsafe { libc::kill(*pid, signal) };
            }
        }
        while recuperer().is_some() {}
        if vivants.is_empty() || Instant::now() >= fin {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
