//! Pile d'appels **symbolisable après coup** pour le rapport de plantage (`plantage.rs`).
//!
//! La version publiée est compilée sans symboles dans l'exécutable : `std::backtrace` n'y trouve
//! aucun nom de fonction (`<unknown>` partout, recette tauri-v1.0.7). Le rapport donne donc aussi,
//! pour chaque trame, l'adresse **relative au module** qui la contient
//! (`ComicRust-Tauri.exe+0x1a2b3c`, `ntdll.dll+0x9f1e0`) : elle ne dépend pas de l'adresse de
//! chargement (ASLR) et se symbolise avec le PDB publié à côté de la release
//! (`ComicRust-Tauri-<tag>-symboles-pdb.zip`, voir `docs/tauri/ipc-fenetre.md` § Plantage).
//!
//! - Windows : adresses de la pile par `RtlCaptureStackBackTrace`, modules chargés par ToolHelp
//!   (`CreateToolhelp32Snapshot` + `Module32FirstW/NextW` : base, taille, nom du fichier) ;
//! - Linux (tests, développement) : `backtrace()` de la glibc, modules lus dans `/proc/self/maps` ;
//! - ailleurs : rien (le rapport garde la pile de `std::backtrace`).
//!
//! Les adresses écrites sont celles **de l'appel** (adresse de retour − 1), pour que
//! l'outil de symbolisation donne la ligne de l'appel et non la suivante. Seul le **nom du
//! fichier** du module est écrit (jamais son chemin : pas de dossier personnel dans le rapport).

/// Trames gardées au plus.
pub const MAX_TRAMES: usize = 64;

/// Module chargé : plage d'adresses `[debut, fin)` et nom du fichier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    pub nom: String,
    /// Adresse de chargement (base de l'image).
    pub debut: usize,
    pub fin: usize,
}

/// Identifiant de la compilation : version et commit court (variable `COMICRUST_COMMIT` posée
/// par `build.rs` d'après `GITHUB_SHA` en CI, ou `git rev-parse`), à défaut la version seule.
pub fn identifiant_build() -> String {
    identifiant(env!("CARGO_PKG_VERSION"), option_env!("COMICRUST_COMMIT"))
}

fn identifiant(version: &str, commit: Option<&str>) -> String {
    match commit.map(str::trim).filter(|c| !c.is_empty()) {
        Some(c) => format!("{version} ({c})"),
        None => version.to_string(),
    }
}

/// `module+0xRVA` pour une adresse (celle de l'appel), ou l'adresse brute hors de tout module.
pub fn trame_relative(adresse: usize, modules: &[Module]) -> String {
    match modules.iter().find(|m| adresse >= m.debut && adresse < m.fin) {
        Some(m) => format!("{}+0x{:x}", m.nom, adresse - m.debut),
        None => format!("0x{adresse:x}"),
    }
}

/// Lignes du rapport : `  0: ComicRust-Tauri.exe+0x1a2b3c`, une par adresse de retour (l'adresse
/// écrite est celle de l'appel : retour − 1).
pub fn formater(retours: &[usize], modules: &[Module]) -> String {
    retours
        .iter()
        .take(MAX_TRAMES)
        .enumerate()
        .map(|(i, &r)| format!("{i:>3}: {}\n", trame_relative(r.saturating_sub(1), modules)))
        .collect()
}

/// Modules d'après le texte de `/proc/self/maps` (Linux) : une plage par fichier, de la plus basse
/// adresse projetée (base de l'image, décalage 0) à la plus haute.
pub fn modules_de_maps(texte: &str) -> Vec<Module> {
    let mut modules: Vec<Module> = Vec::new();
    for ligne in texte.lines() {
        // début-fin perms décalage périphérique inode chemin
        let mut champs = ligne.split_whitespace();
        let (Some(plage), Some(_perms), Some(_decalage), Some(_dev), Some(_inode)) =
            (champs.next(), champs.next(), champs.next(), champs.next(), champs.next())
        else {
            continue;
        };
        let chemin = champs.collect::<Vec<_>>().join(" ");
        if !chemin.starts_with('/') {
            continue; // [heap], [stack], anonyme…
        }
        let Some((a, b)) = plage.split_once('-') else { continue };
        let (Ok(debut), Ok(fin)) = (usize::from_str_radix(a, 16), usize::from_str_radix(b, 16)) else {
            continue;
        };
        let nom = chemin.rsplit('/').next().unwrap_or(&chemin).trim_end_matches(" (deleted)").to_string();
        match modules.iter_mut().find(|m| m.nom == nom) {
            Some(m) => {
                m.debut = m.debut.min(debut);
                m.fin = m.fin.max(fin);
            }
            None => modules.push(Module { nom, debut, fin }),
        }
    }
    modules
}

/// Modules chargés dans le processus.
pub fn modules_charges() -> Vec<Module> {
    plateforme::modules()
}

/// Adresses de retour de la pile du fil courant (au plus [`MAX_TRAMES`]).
pub fn capturer() -> Vec<usize> {
    plateforme::pile()
}

/// Section « adresses » du rapport (vide si la plateforme ne sait pas capturer la pile).
pub fn adresses_du_fil() -> Option<String> {
    let retours = capturer();
    if retours.is_empty() {
        return None;
    }
    Some(formater(&retours, &modules_charges()))
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod plateforme {
    use super::{modules_de_maps, Module, MAX_TRAMES};

    extern "C" {
        /// glibc (`execinfo.h`).
        fn backtrace(tampon: *mut *mut std::ffi::c_void, taille: std::ffi::c_int) -> std::ffi::c_int;
    }

    pub fn modules() -> Vec<Module> {
        std::fs::read_to_string("/proc/self/maps").map(|t| modules_de_maps(&t)).unwrap_or_default()
    }

    pub fn pile() -> Vec<usize> {
        let mut tampon = [std::ptr::null_mut::<std::ffi::c_void>(); MAX_TRAMES];
        // SAFETY : `backtrace` écrit au plus `taille` pointeurs dans le tampon fourni.
        let n = unsafe { backtrace(tampon.as_mut_ptr(), MAX_TRAMES as std::ffi::c_int) };
        tampon[..usize::try_from(n).unwrap_or(0).min(MAX_TRAMES)].iter().map(|p| *p as usize).collect()
    }
}

#[cfg(all(windows, feature = "app"))]
mod plateforme {
    use super::{Module, MAX_TRAMES};
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, MODULEENTRY32W, TH32CS_SNAPMODULE,
    };

    pub fn modules() -> Vec<Module> {
        let mut sortie = Vec::new();
        // SAFETY : appels documentés de l'API ToolHelp sur le processus courant (0) ; la structure
        // est initialisée à zéro avec sa taille (`dwSize`), le handle est fermé dans tous les cas.
        unsafe {
            let instantane = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, 0);
            if instantane == INVALID_HANDLE_VALUE || instantane.is_null() {
                return sortie;
            }
            let mut e: MODULEENTRY32W = std::mem::zeroed();
            e.dwSize = u32::try_from(std::mem::size_of::<MODULEENTRY32W>()).unwrap_or(0);
            let mut ok = Module32FirstW(instantane, &mut e) != 0;
            while ok {
                let fin = e.szModule.iter().position(|&c| c == 0).unwrap_or(e.szModule.len());
                let debut = e.modBaseAddr as usize;
                sortie.push(Module {
                    nom: String::from_utf16_lossy(&e.szModule[..fin]),
                    debut,
                    fin: debut.saturating_add(e.modBaseSize as usize),
                });
                ok = Module32NextW(instantane, &mut e) != 0;
            }
            CloseHandle(instantane);
        }
        sortie
    }

    pub fn pile() -> Vec<usize> {
        let mut tampon = [std::ptr::null_mut::<core::ffi::c_void>(); MAX_TRAMES];
        // SAFETY : `RtlCaptureStackBackTrace` écrit au plus `MAX_TRAMES` adresses dans le tampon.
        let n = unsafe { RtlCaptureStackBackTrace(0, MAX_TRAMES as u32, tampon.as_mut_ptr(), std::ptr::null_mut()) };
        tampon[..usize::from(n).min(MAX_TRAMES)].iter().map(|p| *p as usize).collect()
    }
}

#[cfg(not(any(all(target_os = "linux", target_env = "gnu"), all(windows, feature = "app"))))]
mod plateforme {
    use super::Module;

    pub fn modules() -> Vec<Module> {
        Vec::new()
    }

    pub fn pile() -> Vec<usize> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modules_simules() -> Vec<Module> {
        vec![
            Module { nom: "ComicRust-Tauri.exe".into(), debut: 0x7ff6_1000_0000, fin: 0x7ff6_1080_0000 },
            Module { nom: "ntdll.dll".into(), debut: 0x7ffa_2000_0000, fin: 0x7ffa_2020_0000 },
        ]
    }

    #[test]
    fn rva_sur_des_modules_simules() {
        let m = modules_simules();
        assert_eq!(trame_relative(0x7ff6_101a_2b3c, &m), "ComicRust-Tauri.exe+0x1a2b3c");
        assert_eq!(trame_relative(0x7ff6_1000_0000, &m), "ComicRust-Tauri.exe+0x0", "base incluse");
        assert_eq!(trame_relative(0x7ff6_1080_0000, &m), "0x7ff610800000", "fin exclue");
        assert_eq!(trame_relative(0x7ffa_2009_f1e0, &m), "ntdll.dll+0x9f1e0");
        assert_eq!(trame_relative(0x1234, &m), "0x1234", "hors de tout module : adresse brute");
    }

    #[test]
    fn format_des_lignes() {
        let m = modules_simules();
        // Adresses de retour : la ligne donne l'adresse de l'appel (retour − 1).
        let t = formater(&[0x7ff6_101a_2b3d, 0x7ffa_2009_f1e1, 0x10], &m);
        assert_eq!(t, "  0: ComicRust-Tauri.exe+0x1a2b3c\n  1: ntdll.dll+0x9f1e0\n  2: 0xf\n");
        let beaucoup = vec![0x7ff6_1000_1000; MAX_TRAMES + 10];
        assert_eq!(formater(&beaucoup, &m).lines().count(), MAX_TRAMES, "nombre de trames borné");
        // Format reconnaissable par un outil : `nom+0x<hexadécimal>`.
        for l in t.lines().take(2) {
            let (_, trame) = l.split_once(": ").unwrap();
            let (nom, rva) = trame.split_once("+0x").unwrap();
            assert!(!nom.is_empty() && !nom.contains(['/', '\\']), "nom de fichier seul : {nom}");
            assert!(usize::from_str_radix(rva, 16).is_ok(), "{rva}");
        }
    }

    #[test]
    fn modules_lus_dans_proc_maps() {
        let maps = "\
55d0c8a00000-55d0c8a40000 r--p 00000000 08:01 1234  /opt/app/ComicRust Tauri\n\
55d0c8a40000-55d0c8f00000 r-xp 00040000 08:01 1234  /opt/app/ComicRust Tauri\n\
55d0c9000000-55d0c9100000 rw-p 00000000 00:00 0     [heap]\n\
7f1200000000-7f1200028000 r--p 00000000 08:01 99    /usr/lib/x86_64-linux-gnu/libc.so.6\n\
7f1200028000-7f12001bd000 r-xp 00028000 08:01 99    /usr/lib/x86_64-linux-gnu/libc.so.6\n\
7f1300000000-7f1300001000 rw-p 00000000 00:00 0\n";
        let m = modules_de_maps(maps);
        assert_eq!(
            m,
            [
                Module { nom: "ComicRust Tauri".into(), debut: 0x55d0_c8a0_0000, fin: 0x55d0_c8f0_0000 },
                Module { nom: "libc.so.6".into(), debut: 0x7f12_0000_0000, fin: 0x7f12_001b_d000 },
            ]
        );
        assert_eq!(trame_relative(0x55d0_c8a4_1234, &m), "ComicRust Tauri+0x41234");
    }

    #[test]
    fn identifiant_de_build() {
        assert_eq!(identifiant("1.0.8", Some("abc1234")), "1.0.8 (abc1234)");
        assert_eq!(identifiant("1.0.8", Some("  ")), "1.0.8");
        assert_eq!(identifiant("1.0.8", None), "1.0.8");
        assert!(identifiant_build().starts_with(env!("CARGO_PKG_VERSION")));
    }

    /// Capture réelle (Linux glibc) : au moins une trame tombe dans l'exécutable des tests.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    #[test]
    fn capture_reelle_dans_l_executable() {
        let exe = std::env::current_exe().unwrap();
        let nom = exe.file_name().unwrap().to_string_lossy().into_owned();
        let t = adresses_du_fil().expect("pile capturée");
        assert!(t.lines().count() >= 3, "{t}");
        assert!(t.lines().any(|l| l.contains(&format!("{nom}+0x"))), "aucune trame dans {nom} :\n{t}");
    }
}
