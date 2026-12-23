//! Mesure de la mémoire (commande `diagnostic_memoire`, protocole : `docs/tauri/memoire.md`).
//!
//! Lecture seule : mémoire du processus principal **et** de ses descendants (processus WebView2
//! `msedgewebview2.exe` sous Windows, `WebKitWebProcess`… sous Linux), nombre de livres, cache des
//! pages du lecteur et cache disque des couvertures. Aucune dépendance ajoutée :
//! - Windows : instantané des processus (`CreateToolhelp32Snapshot`) puis `GetProcessMemoryInfo`
//!   (*working set* et *private bytes*, `PrivateUsage`) ;
//! - Linux : `/proc/<pid>/stat` (parent) et `/proc/<pid>/status` (`VmRSS`, `RssAnon`), surtout pour
//!   les tests ;
//! - ailleurs : mesure indisponible (`mesureDisponible: false`).

use serde::Serialize;
use std::collections::{HashSet, VecDeque};
use std::path::Path;

/// Mémoire d'un processus, en octets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoireProcessus {
    pub pid: u32,
    pub nom: String,
    /// Mémoire physique occupée (*working set* ; Linux : `VmRSS`).
    pub working_set: u64,
    /// Mémoire privée engagée (*private bytes* ; Linux : `RssAnon`, approximation).
    pub octets_prives: u64,
}

/// Cache : nombre d'entrées et octets.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EtatCache {
    pub entrees: usize,
    pub octets: u64,
}

/// Réponse de `diagnostic_memoire`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticMemoire {
    pub horodatage: String,
    pub systeme: String,
    /// La plate-forme sait mesurer la mémoire des processus.
    pub mesure_disponible: bool,
    /// Processus principal (ComicRust-Tauri), s'il a pu être lu.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub principal: Option<MemoireProcessus>,
    /// Descendants (processus WebView2 : navigateur, rendu, GPU, réseau… ; scripts Python en cours).
    pub enfants: Vec<MemoireProcessus>,
    /// Sommes sur les descendants seuls, puis sur l'ensemble (principal + descendants).
    pub working_set_enfants: u64,
    pub octets_prives_enfants: u64,
    pub working_set_total: u64,
    pub octets_prives_total: u64,
    /// Livres de la bibliothèque ouverte (`None` : aucune).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nb_livres: Option<usize>,
    /// Pages du lecteur gardées en mémoire.
    pub cache_pages: EtatCache,
    /// Miniatures du cache disque `data\couvertures` (fichiers, pas de mémoire : elles sont servies
    /// à la WebView, qui les garde dans son propre cache).
    pub couvertures: EtatCache,
}

/// Descendants de `racine` (enfants, petits-enfants…) d'après les couples (pid, parent). Un pid
/// recyclé qui formerait un cycle n'est visité qu'une fois ; la racine n'est jamais rendue.
pub fn descendants(racine: u32, liens: &[(u32, u32)]) -> Vec<u32> {
    let mut vus = HashSet::from([racine]);
    let mut file = VecDeque::from([racine]);
    let mut sortie = Vec::new();
    while let Some(parent) = file.pop_front() {
        for &(pid, p) in liens {
            if p == parent && pid != 0 && vus.insert(pid) {
                sortie.push(pid);
                file.push_back(pid);
            }
        }
    }
    sortie
}

/// Parent d'après le contenu de `/proc/<pid>/stat` : 4ᵉ champ, après le nom entre parenthèses
/// (qui peut lui-même contenir des espaces ou des parenthèses).
pub fn parent_depuis_stat(stat: &str) -> Option<u32> {
    let apres = &stat[stat.rfind(')')? + 1..];
    apres.split_whitespace().nth(1)?.parse().ok()
}

/// (`VmRSS`, `RssAnon`) en octets d'après `/proc/<pid>/status` (valeurs en kB ; absentes : 0).
pub fn memoire_depuis_status(status: &str) -> (u64, u64) {
    let champ = |nom: &str| {
        status
            .lines()
            .find_map(|l| l.strip_prefix(nom))
            .and_then(|r| r.trim().trim_end_matches("kB").trim().parse::<u64>().ok())
            .map_or(0, |k| k * 1024)
    };
    (champ("VmRSS:"), champ("RssAnon:"))
}

/// Fichiers et octets d'un dossier de cache (non récursif ; absent : zéro).
pub fn etat_dossier(dossier: &Path) -> EtatCache {
    let mut e = EtatCache::default();
    if let Ok(lecture) = std::fs::read_dir(dossier) {
        for m in lecture.flatten().filter_map(|f| f.metadata().ok()).filter(|m| m.is_file()) {
            e.entrees += 1;
            e.octets += m.len();
        }
    }
    e
}

/// Processus visibles : (pid, parent, nom). Vide si la plate-forme ne sait pas les lister.
fn lister_processus() -> Vec<(u32, u32, String)> {
    plateforme::lister()
}

/// Mémoire d'un processus (`None` : disparu ou inaccessible).
fn memoire_de(pid: u32, nom: String) -> Option<MemoireProcessus> {
    plateforme::memoire(pid).map(|(working_set, octets_prives)| MemoireProcessus {
        pid,
        nom,
        working_set,
        octets_prives,
    })
}

/// Mesure la mémoire du processus `racine` et de ses descendants.
pub fn mesurer_processus(racine: u32) -> (Option<MemoireProcessus>, Vec<MemoireProcessus>) {
    let processus = lister_processus();
    let liens: Vec<(u32, u32)> = processus.iter().map(|(p, pp, _)| (*p, *pp)).collect();
    let nom = |pid: u32| processus.iter().find(|(p, ..)| *p == pid).map(|(_, _, n)| n.clone()).unwrap_or_default();
    let principal = memoire_de(racine, nom(racine));
    let enfants = descendants(racine, &liens).into_iter().filter_map(|pid| memoire_de(pid, nom(pid))).collect();
    (principal, enfants)
}

/// Diagnostic complet ; `couvertures` : dossier du cache des couvertures ; `nb_livres` et `cache_pages` sont fournis par la commande (états Tauri).
pub fn diagnostic(couvertures: &Path, nb_livres: Option<usize>, cache_pages: EtatCache) -> DiagnosticMemoire {
    let (principal, enfants) = mesurer_processus(std::process::id());
    let working_set_enfants = enfants.iter().map(|e| e.working_set).sum();
    let octets_prives_enfants = enfants.iter().map(|e| e.octets_prives).sum();
    DiagnosticMemoire {
        horodatage: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        systeme: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        mesure_disponible: plateforme::DISPONIBLE,
        working_set_total: working_set_enfants + principal.as_ref().map_or(0, |p| p.working_set),
        octets_prives_total: octets_prives_enfants + principal.as_ref().map_or(0, |p| p.octets_prives),
        principal,
        enfants,
        working_set_enfants,
        octets_prives_enfants,
        nb_livres,
        cache_pages,
        couvertures: etat_dossier(couvertures),
    }
}

#[cfg(target_os = "linux")]
mod plateforme {
    pub const DISPONIBLE: bool = true;

    pub fn lister() -> Vec<(u32, u32, String)> {
        let Ok(lecture) = std::fs::read_dir("/proc") else { return Vec::new() };
        lecture
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
            .filter_map(|pid| {
                let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
                let parent = super::parent_depuis_stat(&stat)?;
                let nom = std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
                Some((pid, parent, nom.trim().to_string()))
            })
            .collect()
    }

    pub fn memoire(pid: u32) -> Option<(u64, u64)> {
        std::fs::read_to_string(format!("/proc/{pid}/status")).ok().map(|s| super::memoire_depuis_status(&s))
    }
}

#[cfg(all(windows, feature = "app"))]
mod plateforme {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    pub const DISPONIBLE: bool = true;

    /// Instantané de tous les processus du système (pid, parent, nom de l'exécutable).
    pub fn lister() -> Vec<(u32, u32, String)> {
        let mut sortie = Vec::new();
        // SAFETY : appels documentés de l'API ToolHelp ; la structure est initialisée à zéro avec
        // sa taille (`dwSize`), le handle est fermé dans tous les cas.
        unsafe {
            let instantane = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if instantane == INVALID_HANDLE_VALUE || instantane.is_null() {
                return sortie;
            }
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = u32::try_from(std::mem::size_of::<PROCESSENTRY32W>()).unwrap_or(0);
            let mut ok = Process32FirstW(instantane, &mut e) != 0;
            while ok {
                let fin = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                sortie.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..fin])));
                ok = Process32NextW(instantane, &mut e) != 0;
            }
            CloseHandle(instantane);
        }
        sortie
    }

    /// (*working set*, *private bytes*) d'un processus.
    pub fn memoire(pid: u32) -> Option<(u64, u64)> {
        // SAFETY : handle ouvert en lecture d'informations seulement, fermé après usage ; la structure
        // étendue est passée avec sa taille, comme le prévoit `GetProcessMemoryInfo`.
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return None;
            }
            let mut c: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
            let taille = u32::try_from(std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>()).unwrap_or(0);
            c.cb = taille;
            let ok = GetProcessMemoryInfo(h, (&raw mut c).cast::<PROCESS_MEMORY_COUNTERS>(), taille) != 0;
            CloseHandle(h);
            ok.then_some((c.WorkingSetSize as u64, c.PrivateUsage as u64))
        }
    }
}

#[cfg(not(any(target_os = "linux", all(windows, feature = "app"))))]
mod plateforme {
    pub const DISPONIBLE: bool = false;

    pub fn lister() -> Vec<(u32, u32, String)> {
        Vec::new()
    }

    pub fn memoire(_pid: u32) -> Option<(u64, u64)> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arbre_des_descendants() {
        // 10 → 11, 12 ; 12 → 13 ; 20 sans rapport ; cycle 13 → 10 ignoré.
        let liens = [(11, 10), (12, 10), (13, 12), (20, 1), (10, 13)];
        let mut d = descendants(10, &liens);
        d.sort_unstable();
        assert_eq!(d, vec![11, 12, 13]);
        assert!(descendants(99, &liens).is_empty());
    }

    #[test]
    fn lecture_de_proc() {
        assert_eq!(parent_depuis_stat("1234 (Web Content (x)) S 42 1234 1234 0"), Some(42));
        assert_eq!(parent_depuis_stat("illisible"), None);
        let status = "Name:\tx\nVmRSS:\t  2048 kB\nRssAnon:\t 1024 kB\n";
        assert_eq!(memoire_depuis_status(status), (2048 * 1024, 1024 * 1024));
        assert_eq!(memoire_depuis_status(""), (0, 0));
    }

    #[test]
    fn dossier_de_cache() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(etat_dossier(&d.path().join("absent")), EtatCache::default());
        std::fs::write(d.path().join("a.jpg"), [0u8; 10]).unwrap();
        std::fs::write(d.path().join("b.jpg"), [0u8; 5]).unwrap();
        std::fs::create_dir(d.path().join("sous")).unwrap();
        assert_eq!(etat_dossier(d.path()), EtatCache { entrees: 2, octets: 15 });
    }

    /// Linux : le processus de test est mesuré, et un enfant lancé apparaît parmi les descendants.
    #[cfg(target_os = "linux")]
    #[test]
    fn mesure_reelle_avec_un_enfant() {
        let mut enfant = std::process::Command::new("sleep").arg("5").spawn().unwrap();
        // Laisse le temps à l'enfant de remplacer son image (`exec`) : son nom devient « sleep ».
        std::thread::sleep(std::time::Duration::from_millis(200));
        let (principal, enfants) = mesurer_processus(std::process::id());
        let _ = enfant.kill();
        let _ = enfant.wait();
        let p = principal.expect("processus principal mesuré");
        assert!(p.working_set > 0 && p.pid == std::process::id());
        let e = enfants.iter().find(|e| e.pid == enfant.id()).expect("enfant trouvé");
        assert_eq!(e.nom, "sleep");
        let d = diagnostic(Path::new("/nonexistent"), Some(3), EtatCache { entrees: 2, octets: 9 });
        assert!(d.mesure_disponible && d.working_set_total >= d.working_set_enfants);
        assert_eq!((d.nb_livres, d.cache_pages.entrees, d.couvertures.entrees), (Some(3), 2, 0));
        let json = serde_json::to_value(&d).unwrap();
        assert!(json.get("workingSetTotal").is_some() && json.get("cachePages").is_some());
    }
}
