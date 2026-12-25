//! Appels du noyau qui enferment un script : Landlock (fichiers, signaux) et filtre d'appels système
//! (ce que Landlock ne couvre pas). Appelés par [`super::lanceur`] dans un processus à un seul fil, juste avant de
//! le remplacer par Python.
//!
//! Appels directs : la bibliothèque standard ne les offre pas, et l'enfermement doit échouer franchement plutôt que
//! « au mieux » si une protection manque.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

/// Droits de Landlock sur les fichiers (`linux/landlock.h`).
pub mod droits {
    pub const EXECUTER: u64 = 1 << 0;
    pub const ECRIRE_FICHIER: u64 = 1 << 1;
    pub const LIRE_FICHIER: u64 = 1 << 2;
    pub const LIRE_DOSSIER: u64 = 1 << 3;
    pub const RETIRER_DOSSIER: u64 = 1 << 4;
    pub const RETIRER_FICHIER: u64 = 1 << 5;
    pub const CREER_DOSSIER: u64 = 1 << 7;
    pub const CREER_FICHIER: u64 = 1 << 8;
    pub const CREER_PRISE: u64 = 1 << 9;
    pub const CREER_TUBE: u64 = 1 << 10;
    pub const CREER_LIEN: u64 = 1 << 12;
    /// Déplacer d'un dossier à l'autre (version 2).
    pub const DEPLACER: u64 = 1 << 13;
    /// Tronquer (version 3).
    pub const TRONQUER: u64 = 1 << 14;
    const PERIPHERIQUES: u64 = 1 << 15;

    pub const LIRE: u64 = LIRE_FICHIER | LIRE_DOSSIER;
    /// Écriture dans la bibliothèque : ni lien symbolique, ni fichier spécial.
    pub const MODIFIER: u64 =
        LIRE | ECRIRE_FICHIER | RETIRER_DOSSIER | RETIRER_FICHIER | CREER_DOSSIER | CREER_FICHIER | DEPLACER | TRONQUER;
    pub const TOUT: u64 = MODIFIER | CREER_PRISE | CREER_TUBE | CREER_LIEN;
    /// Applicables à un fichier (et pas seulement à un dossier).
    pub(super) const D_UN_FICHIER: u64 = EXECUTER | ECRIRE_FICHIER | LIRE_FICHIER | TRONQUER | PERIPHERIQUES;

    /// Droits que cette version du noyau sait refuser.
    pub(super) fn geres(version: i32) -> u64 {
        let bits = match version {
            1 => 13,
            2 => 14,
            3 | 4 => 15,
            _ => 16,
        };
        (1 << bits) - 1
    }
}

/// Première version de Landlock qui sait empêcher un script d'envoyer un signal hors de son enceinte.
pub const VERSION_SIGNAUX: i32 = 6;
const VERSION_TRONQUER: i32 = 3;

const CREER_VERSION: u32 = 1;
const REGLE_CHEMIN: i32 = 1;
const PORTEE_PRISES_ABSTRAITES: u64 = 1 << 0;
const PORTEE_SIGNAUX: u64 = 1 << 1;

#[repr(C)]
struct AttributsEnsemble {
    fichiers: u64,
    reseau: u64,
    portees: u64,
}

#[repr(C, packed)]
struct AttributsChemin {
    permis: u64,
    parent: i32,
}

fn resultat(r: libc::c_long) -> io::Result<libc::c_long> {
    if r < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(r)
    }
}

/// Version de Landlock offerte par le noyau, ou le motif de son absence.
pub fn version_landlock() -> Result<i32, String> {
    // SAFETY : forme documentée « demande de version », aucun pointeur lu.
    let r = unsafe {
        libc::syscall(libc::SYS_landlock_create_ruleset, std::ptr::null::<AttributsEnsemble>(), 0usize, CREER_VERSION)
    };
    resultat(r).map(|v| v as i32).map_err(|e| match e.raw_os_error() {
        Some(libc::EOPNOTSUPP) => {
            "la protection Landlock est désactivée au démarrage du noyau de l'hôte (« landlock » \
                                   absent de /sys/kernel/security/lsm)"
                .into()
        }
        Some(libc::ENOSYS) => "le noyau de l'hôte n'a pas la protection Landlock (Linux 5.13 ou plus récent), ou une \
                               version ancienne de Docker la bloque (il faut Docker 20.10.18 ou plus récent)"
            .into(),
        Some(libc::EPERM) => "Docker bloque la protection Landlock (il faut Docker 20.10.18 ou plus récent)".into(),
        _ => format!("protection Landlock indisponible : {e}"),
    })
}

/// Ensemble de règles Landlock en préparation : tout ce qui n'est pas permis est refusé.
pub struct Enceinte {
    ensemble: OwnedFd,
    version: i32,
}

impl Enceinte {
    pub fn nouvelle(version: i32) -> io::Result<Enceinte> {
        let portees = if version >= VERSION_SIGNAUX { PORTEE_PRISES_ABSTRAITES | PORTEE_SIGNAUX } else { 0 };
        // Le réseau n'est pas géré, donc reste ouvert : c'est voulu.
        let a = AttributsEnsemble { fichiers: droits::geres(version), reseau: 0, portees };
        // SAFETY : `a` vit pendant l'appel ; un noyau ancien accepte des champs de fin à zéro.
        let r = unsafe {
            libc::syscall(libc::SYS_landlock_create_ruleset, &a, std::mem::size_of::<AttributsEnsemble>(), 0u32)
        };
        let fd = resultat(r)? as i32;
        // SAFETY : descripteur neuf, à nous seuls.
        Ok(Enceinte { ensemble: unsafe { OwnedFd::from_raw_fd(fd) }, version })
    }

    /// Permet `permis` sous `chemin`. Un chemin absent est ignoré.
    pub fn permettre(&self, chemin: &Path, permis: u64) -> io::Result<()> {
        let ouvert = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_PATH | libc::O_CLOEXEC).open(chemin);
        let f = match ouvert {
            Ok(f) => f,
            Err(e) if [io::ErrorKind::NotFound, io::ErrorKind::PermissionDenied].contains(&e.kind()) => return Ok(()),
            Err(e) => return Err(e),
        };
        let mut permis = permis & droits::geres(self.version);
        if !f.metadata()?.is_dir() {
            permis &= droits::D_UN_FICHIER;
        }
        let a = AttributsChemin { permis, parent: f.as_raw_fd() };
        // SAFETY : `a` et `f` vivent pendant l'appel.
        let r =
            unsafe { libc::syscall(libc::SYS_landlock_add_rule, self.ensemble.as_raw_fd(), REGLE_CHEMIN, &a, 0u32) };
        resultat(r).map(drop)
    }

    /// Enferme ce fil et tout ce qu'il lancera, sans retour.
    pub fn fermer(self) -> io::Result<()> {
        // SAFETY : aucun pointeur.
        let r = unsafe { libc::syscall(libc::SYS_landlock_restrict_self, self.ensemble.as_raw_fd(), 0u32) };
        resultat(r).map(drop)
    }
}

/// Plus aucun gain de droits par `execve` (exigé par Landlock et par le filtre).
pub fn sans_nouveaux_droits() -> io::Result<()> {
    // SAFETY : aucun pointeur.
    resultat(unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) } as libc::c_long).map(drop)
}

// ───────────────────────────── Filtre d'appels système ─────────────────────────────

const CHARGER: u16 = 0x20; // BPF_LD | BPF_W | BPF_ABS
const SI_EGAL: u16 = 0x15; // BPF_JMP | BPF_JEQ | BPF_K
const SI_SUPERIEUR: u16 = 0x35; // BPF_JMP | BPF_JGE | BPF_K
const SI_BITS: u16 = 0x45; // BPF_JMP | BPF_JSET | BPF_K
const RENDRE: u16 = 0x06; // BPF_RET | BPF_K

const PERMIS: u32 = 0x7fff_0000;
const TUER: u32 = 0x8000_0000;
const ERREUR: u32 = 0x0005_0000;

#[cfg(target_arch = "x86_64")]
const ARCHITECTURE: u32 = 0xC000_003E;
#[cfg(target_arch = "aarch64")]
const ARCHITECTURE: u32 = 0xC000_00B7;

/// Condition sur un argument entier (32 bits bas, seuls lus par le noyau pour un `int`).
enum Si {
    /// L'argument diffère de cette valeur.
    Differe(u32, u32),
    /// L'argument est cette valeur.
    Egale(u32, u32),
    /// Au moins un de ces bits est levé.
    Bits(u32, u32),
    /// Aucun de ces bits n'est levé.
    SansBits(u32, u32),
}

fn instruction(code: u16, vrai: u8, faux: u8, k: u32) -> libc::sock_filter {
    libc::sock_filter { code, jt: vrai, jf: faux, k }
}

struct Filtre(Vec<libc::sock_filter>);

impl Filtre {
    fn nouveau() -> Filtre {
        // struct seccomp_data { int nr; __u32 arch; __u64 instruction_pointer; __u64 args[6]; }
        Filtre(vec![
            instruction(CHARGER, 0, 0, 4),
            instruction(SI_EGAL, 1, 0, ARCHITECTURE),
            instruction(RENDRE, 0, 0, TUER),
            instruction(CHARGER, 0, 0, 0),
            // Appels « x32 » : mêmes fonctions sous d'autres numéros.
            instruction(SI_SUPERIEUR, 0, 1, 0x4000_0000),
            instruction(RENDRE, 0, 0, ERREUR | libc::ENOSYS as u32),
        ])
    }

    /// `appel` rend `code` (0 : réussi, sans effet) quand toutes les conditions sont vraies.
    fn refuser(&mut self, appel: libc::c_long, code: i32, conditions: &[Si]) {
        let mut corps = Vec::new();
        for (i, c) in conditions.iter().enumerate() {
            // Depuis le test de cette condition jusqu'après le `RENDRE` final.
            let sortie = (2 * (conditions.len() - 1 - i) + 1) as u8;
            let (arg, test) = match c {
                Si::Differe(a, v) => (a, instruction(SI_EGAL, sortie, 0, *v)),
                Si::Egale(a, v) => (a, instruction(SI_EGAL, 0, sortie, *v)),
                Si::Bits(a, v) => (a, instruction(SI_BITS, 0, sortie, *v)),
                Si::SansBits(a, v) => (a, instruction(SI_BITS, sortie, 0, *v)),
            };
            corps.push(instruction(CHARGER, 0, 0, 16 + 8 * arg));
            corps.push(test);
        }
        corps.push(instruction(RENDRE, 0, 0, ERREUR | code as u32));
        self.0.push(instruction(CHARGER, 0, 0, 0));
        self.0.push(instruction(SI_EGAL, 0, corps.len() as u8, appel as u32));
        self.0.extend(corps);
    }

    fn installer(mut self) -> io::Result<()> {
        self.0.push(instruction(RENDRE, 0, 0, PERMIS));
        let programme = libc::sock_fprog { len: self.0.len() as u16, filter: self.0.as_mut_ptr() };
        const MODE_FILTRE: libc::c_ulong = 2;
        // SAFETY : `programme` et ses instructions vivent pendant l'appel ; le noyau en fait une copie.
        let r = unsafe { libc::prctl(libc::PR_SET_SECCOMP, MODE_FILTRE, &programme) };
        resultat(r as libc::c_long).map(drop)
    }
}

/// Interdit ce que Landlock laisse passer : droits et attributs des fichiers par leur chemin, réglages des autres
/// processus du même utilisateur, signaux indirects, mémoire qui échappe à la surveillance, et, sur un noyau ancien, signaux
/// et troncature. `modifier` : le script peut écrire dans la bibliothèque.
pub fn filtrer_appels(version: i32, modifier: bool) -> io::Result<()> {
    const SETXATTRAT: libc::c_long = 463;
    let mut f = Filtre::nouveau();
    let non = libc::EPERM;
    for appel in [
        libc::SYS_ptrace,
        libc::SYS_process_vm_readv,
        libc::SYS_process_vm_writev,
        libc::SYS_process_madvise,
        libc::SYS_pidfd_getfd,
        libc::SYS_kcmp,
        libc::SYS_setxattr,
        libc::SYS_lsetxattr,
        SETXATTRAT,
        libc::SYS_removexattr,
        libc::SYS_lremovexattr,
        libc::SYS_fchownat,
        libc::SYS_open_by_handle_at,
        libc::SYS_unshare,
        libc::SYS_setns,
        libc::SYS_bpf,
        libc::SYS_perf_event_open,
        libc::SYS_userfaultfd,
        libc::SYS_add_key,
        libc::SYS_request_key,
        libc::SYS_keyctl,
        libc::SYS_setpriority,
        libc::SYS_ioprio_set,
        libc::SYS_migrate_pages,
        libc::SYS_move_pages,
        libc::SYS_process_mrelease,
        // Mémoire et objets qui n'appartiennent à aucun processus, et peuvent lui survivre.
        libc::SYS_memfd_create,
        libc::SYS_memfd_secret,
        libc::SYS_shmget,
        libc::SYS_semget,
        libc::SYS_msgget,
        libc::SYS_mq_open,
        // Noms et activité de dossiers interdits.
        libc::SYS_inotify_add_watch,
        libc::SYS_fanotify_init,
        libc::SYS_fanotify_mark,
    ] {
        f.refuser(appel, non, &[]);
    }
    // La bibliothèque C se passe de ceux-ci ; leurs arguments ne peuvent pas être contrôlés.
    for appel in [libc::SYS_openat2, libc::SYS_io_uring_setup] {
        f.refuser(appel, libc::ENOSYS, &[]);
    }
    // Droits d'un fichier : sans effet, sans erreur (`shutil.copy` s'en sert).
    f.refuser(libc::SYS_fchmodat, 0, &[]);
    f.refuser(libc::SYS_fchmodat2, 0, &[]);
    for appel in [
        libc::SYS_prlimit64,
        libc::SYS_sched_setaffinity,
        libc::SYS_sched_setscheduler,
        libc::SYS_sched_setparam,
        libc::SYS_sched_setattr,
    ] {
        f.refuser(appel, non, &[Si::Differe(0, 0)]);
    }
    // Signal envoyé par le noyau à un processus choisi (Landlock n'en contrôle le destinataire qu'à la version 6).
    const F_SETSIG: i32 = 10;
    const F_SETOWN_EX: i32 = 15;
    for commande in [libc::F_SETOWN, F_SETSIG, F_SETOWN_EX, libc::F_NOTIFY] {
        f.refuser(libc::SYS_fcntl, non, &[Si::Egale(1, commande as u32)]);
    }
    const FIOSETOWN: u32 = 0x8901;
    const SIOCSPGRP: u32 = 0x8902;
    for commande in [FIOSETOWN, SIOCSPGRP] {
        f.refuser(libc::SYS_ioctl, non, &[Si::Egale(1, commande)]);
    }
    // Mémoire partagée anonyme : libérée de la vue d'un processus, elle resterait occupée.
    const PARTAGEE: u32 = libc::MAP_SHARED as u32;
    f.refuser(libc::SYS_mmap, non, &[Si::Bits(3, PARTAGEE), Si::Bits(3, libc::MAP_ANONYMOUS as u32)]);
    if !modifier {
        // Un fichier ouvert en lecture suffit pour ces appels. Droits et dates : sans effet, sans erreur.
        for appel in [libc::SYS_fchmod, libc::SYS_utimensat] {
            f.refuser(appel, 0, &[]);
        }
        #[cfg(target_arch = "x86_64")]
        for appel in [libc::SYS_utime, libc::SYS_utimes, libc::SYS_futimesat] {
            f.refuser(appel, 0, &[]);
        }
        for appel in [libc::SYS_fsetxattr, libc::SYS_fremovexattr, libc::SYS_fchown] {
            f.refuser(appel, non, &[]);
        }
    }
    // Ouvrir en lecture en tronquant : avant la version 3, Landlock n'y voit qu'une lecture.
    let tronque = |arg| [Si::Bits(arg, libc::O_TRUNC as u32), Si::SansBits(arg, libc::O_ACCMODE as u32)];
    f.refuser(libc::SYS_openat, non, &tronque(2));
    #[cfg(target_arch = "x86_64")]
    {
        f.refuser(libc::SYS_open, non, &tronque(1));
        f.refuser(libc::SYS_chmod, 0, &[]);
        f.refuser(libc::SYS_chown, non, &[]);
        f.refuser(libc::SYS_lchown, non, &[]);
    }
    if version < VERSION_TRONQUER {
        f.refuser(libc::SYS_truncate, non, &[]);
    }
    if version < VERSION_SIGNAUX {
        f.refuser(libc::SYS_kill, non, &[Si::Differe(0, 0)]);
        for appel in [
            libc::SYS_tkill,
            libc::SYS_tgkill,
            libc::SYS_rt_sigqueueinfo,
            libc::SYS_rt_tgsigqueueinfo,
            libc::SYS_pidfd_send_signal,
        ] {
            f.refuser(appel, non, &[]);
        }
    }
    f.installer()
}
