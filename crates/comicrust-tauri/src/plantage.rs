//! Rapport de plantage : `data\plantage.txt` (comme `install_crash_report` et `CRASH_FILE` de la
//! version egui, et le rapport d'exception de ComicRack). L'exécutable Windows n'a pas de console :
//! les incidents sont **ajoutés** à ce journal, borné en taille (les rapports les plus récents sont
//! gardés), puis signalés au lancement suivant. Contrat : `docs/tauri/ipc-fenetre.md`.
//!
//! Trois genres d'incidents :
//! - **plantage** : panique du fil principal (boucle d'évènements de la fenêtre) ; l'application
//!   s'arrête. C'est le seul genre montré au lancement suivant (fenêtre « s'est fermé de façon
//!   inattendue ») ;
//! - **panique d'un fil de travail** : souvent rattrapée (commande Tauri, décodeur d'image
//!   `catch_unwind`), l'application continue ; notée pour le diagnostic, en nombre limité par session
//!   (une archive abîmée ne doit pas remplir le journal) ;
//! - **erreur JavaScript** non rattrapée de la fenêtre (`window.onerror`, `unhandledrejection`),
//!   envoyée par la commande `noter_erreur_js`, tailles bornées et débit limité.
//!
//! **Pile d'appels** : celle de `std::backtrace` (noms de fonctions en développement ; omise si
//! aucune trame n'est résolue, cas de la version publiée sans symboles) et, toujours, les adresses
//! relatives aux modules (`ComicRust-Tauri.exe+0x1a2b3c`, [`crate::plantage_pile`]), à symboliser
//! avec le PDB publié à côté de la release. La ligne « Build » donne la version et le commit.
//!
//! **Données personnelles** : le journal ne contient que la version, la date, le système (« windows
//! x86_64 »), le nom du fil, le message de l'erreur, son emplacement dans le code et la pile d'appels
//! (chemins des sources de la compilation et noms de fichiers des modules, pas ceux de l'utilisateur). Aucune fiche, aucune liste,
//! aucun réglage n'y est copié. Le message d'une panique peut citer un chemin de livre (par exemple
//! « impossible d'ouvrir … ») : il est gardé, car c'est souvent la seule piste pour reproduire le
//! problème, mais le dossier personnel (`C:\Users\<nom>`) y est remplacé par `%USERPROFILE%`, et
//! le rapport n'est jamais envoyé : l'utilisateur le lit avant de le copier dans un signalement.

use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Nom du fichier dans `data\`.
pub const FICHIER: &str = "plantage.txt";
/// Au-delà de cette taille, le début du journal (rapports les plus anciens) est supprimé.
pub const TAILLE_MAX: usize = 200 * 1024;
/// Taille gardée après une troncature (marge : on ne réécrit pas le fichier à chaque ajout).
pub const TAILLE_GARDEE: usize = 150 * 1024;
/// Début de la ligne d'en-tête de chaque rapport.
const DEBUT_ENTREE: &str = "════ ";
/// Ligne écrite quand l'utilisateur a vu les rapports (fenêtre fermée) : les rapports qui la
/// précèdent ne sont plus signalés.
const MARQUE_VU: &str = "──── rapports vus le ";
/// Première ligne d'un journal tronqué.
const MARQUE_TRONQUE: &str = "(début du journal supprimé : seuls les rapports les plus récents sont gardés)\n";
/// Bornes d'un rapport : message, emplacement, pile.
const MAX_MESSAGE: usize = 4 * 1024;
const MAX_EMPLACEMENT: usize = 512;
const MAX_PILE: usize = 48 * 1024;
const MAX_ADRESSES: usize = 8 * 1024;
/// Paniques de fils de travail notées par session, et combien avec leur pile d'appels (la capture
/// est coûteuse : une rafale de paniques rattrapées ne doit pas ralentir l'analyse).
const MAX_PANIQUES_FIL: usize = 20;
const MAX_PILES_FIL: usize = 5;
/// Erreurs JavaScript : tailles reçues et débit (par minute et par session).
pub const MAX_MESSAGE_JS: usize = 2 * 1024;
pub const MAX_PILE_JS: usize = 8 * 1024;
const MAX_JS_PAR_MINUTE: usize = 10;
const MAX_JS_SESSION: usize = 50;

/// Genre d'incident.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Genre {
    /// Panique du fil principal : l'application s'arrête.
    Plantage,
    /// Panique d'un fil de travail (souvent rattrapée).
    PaniqueFil,
    /// Erreur JavaScript non rattrapée de la fenêtre.
    ErreurJs,
}

impl Genre {
    fn libelle(self) -> &'static str {
        match self {
            Genre::Plantage => "plantage",
            Genre::PaniqueFil => "panique d'un fil de travail",
            Genre::ErreurJs => "erreur JavaScript",
        }
    }

    /// Genre d'une panique selon le fil : seul le fil principal (`main`) arrête l'application.
    pub fn pour_fil(nom: Option<&str>) -> Genre {
        if nom == Some("main") {
            Genre::Plantage
        } else {
            Genre::PaniqueFil
        }
    }
}

/// Un rapport à écrire.
#[derive(Debug, Clone)]
pub struct Incident<'a> {
    pub genre: Genre,
    pub application: &'a str,
    pub version: &'a str,
    pub horodatage: &'a str,
    pub systeme: &'a str,
    /// Nom du fil (paniques) ; `None` pour une erreur JavaScript.
    pub fil: Option<&'a str>,
    pub message: &'a str,
    pub emplacement: Option<&'a str>,
    pub pile: Option<&'a str>,
    /// Identifiant de la compilation (version et commit court).
    pub build: Option<&'a str>,
    /// Trames `module+0xRVA` ([`crate::plantage_pile::formater`]).
    pub adresses: Option<&'a str>,
}

/// La pile mérite-t-elle d'être écrite ? Pour une pile de `std::backtrace`, seulement si au moins
/// une trame numérotée nomme du code Rust (chemin `a::b`) : dans la version publiée sans symboles,
/// seules quelques trames du système sont nommées (`BaseThreadInitThunk`, `RtlUserThreadStart`,
/// recette tauri-v1.0.8) et les adresses suffisent. Une pile d'un autre format (JavaScript) est
/// toujours gardée.
pub fn pile_resolue(pile: &str) -> bool {
    let trames: Vec<&str> = pile
        .lines()
        .filter_map(|l| l.trim_start().split_once(": "))
        .filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        .map(|(_, f)| f.trim())
        .collect();
    trames.is_empty() || trames.iter().any(|f| f.contains("::"))
}

/// Coupe `s` à `max` octets au plus (sur une limite de caractère), avec « … » si coupé.
pub fn borner(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut fin = max;
    while !s.is_char_boundary(fin) {
        fin -= 1;
    }
    format!("{}… [tronqué]", &s[..fin])
}

/// Remplace le dossier personnel de l'utilisateur (`C:\Users\<nom>`, `/home/<nom>`) par
/// `%USERPROFILE%` (ou `~`), sans tenir compte de la casse ni du sens des barres obliques.
pub fn masquer_dossier_personnel(texte: &str, personnel: Option<&Path>) -> String {
    let Some(p) = personnel.map(|p| p.display().to_string()) else { return texte.to_string() };
    let p = p.trim_end_matches(['\\', '/']);
    // Un dossier trop court (« C: », « / ») remplacerait n'importe quoi.
    if p.len() < 4 {
        return texte.to_string();
    }
    let remplacement = if p.contains('\\') || p.contains(':') { "%USERPROFILE%" } else { "~" };
    let normaliser = |c: char| if c == '\\' { '/' } else { c.to_ascii_lowercase() };
    let cible: Vec<char> = p.chars().map(normaliser).collect();
    let source: Vec<char> = texte.chars().collect();
    let mut sortie = String::with_capacity(texte.len());
    let mut i = 0;
    while i < source.len() {
        let correspond = i + cible.len() <= source.len()
            && source[i..i + cible.len()].iter().zip(&cible).all(|(&a, &b)| normaliser(a) == b)
            // Le dossier entier seulement (« C:\Users\Jean » ne masque pas « C:\Users\Jeanne »).
            && source.get(i + cible.len()).is_none_or(|c| !c.is_alphanumeric());
        if correspond {
            sortie.push_str(remplacement);
            i += cible.len();
        } else {
            sortie.push(source[i]);
            i += 1;
        }
    }
    sortie
}

/// Dossier personnel de l'utilisateur (`USERPROFILE` sous Windows, `HOME` ailleurs).
pub fn dossier_personnel() -> Option<PathBuf> {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var).map(PathBuf::from).filter(|p| !p.as_os_str().is_empty())
}

/// Système : « windows x86_64 », « linux x86_64 »… (comme la fenêtre « À propos »).
pub fn systeme() -> String {
    format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
}

/// Met en forme un rapport (tailles bornées, dossier personnel masqué).
pub fn formater(i: &Incident<'_>, personnel: Option<&Path>) -> String {
    let nettoyer = |s: &str, max: usize| masquer_dossier_personnel(&borner(s, max), personnel);
    let mut t =
        format!("{DEBUT_ENTREE}{} v{} — {} — {} ════\n", i.application, i.version, i.horodatage, i.genre.libelle());
    t.push_str(&format!("Système : {}\n", i.systeme));
    if let Some(b) = i.build.filter(|b| !b.is_empty()) {
        t.push_str(&format!("Build : {b}\n"));
    }
    if let Some(fil) = i.fil {
        t.push_str(&format!("Fil : {fil}\n"));
    }
    t.push_str(&format!("Message : {}\n", nettoyer(i.message, MAX_MESSAGE).trim_end()));
    if let Some(e) = i.emplacement.filter(|e| !e.is_empty()) {
        t.push_str(&format!("Emplacement : {}\n", nettoyer(e, MAX_EMPLACEMENT)));
    }
    if let Some(p) = i.pile.map(str::trim_end).filter(|p| !p.is_empty() && pile_resolue(p)) {
        t.push_str(&format!("Pile d'appels :\n{}\n", nettoyer(p, MAX_PILE)));
    }
    if let Some(a) = i.adresses.map(str::trim_end).filter(|a| !a.is_empty()) {
        t.push_str(&format!(
            "Adresses (module+RVA, à symboliser avec le PDB de la release) :\n{}\n",
            nettoyer(a, MAX_ADRESSES)
        ));
    }
    t
}

/// Chemin du fichier de rapport.
pub fn chemin(data: &Path) -> PathBuf {
    data.join(FICHIER)
}

/// Une seule écriture à la fois (crochet de panique de plusieurs fils, commande JavaScript).
static VERROU: Mutex<()> = Mutex::new(());

/// Ajoute un texte au journal (créé s'il n'existe pas), séparé du précédent par une ligne vide, puis
/// le tronque s'il dépasse [`TAILLE_MAX`].
pub fn ajouter(data: &Path, texte: &str) -> std::io::Result<()> {
    let _garde = VERROU.lock().unwrap_or_else(PoisonError::into_inner);
    let p = chemin(data);
    let existant = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
    {
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&p)?;
        if existant > 0 {
            f.write_all(b"\n")?;
        }
        f.write_all(texte.as_bytes())?;
    }
    tronquer_si_besoin(&p, TAILLE_MAX, TAILLE_GARDEE)
}

/// Si le fichier dépasse `max` octets, ne garde que les `garde` derniers environ, coupés au début
/// d'un rapport (ou d'une ligne), précédés de [`MARQUE_TRONQUE`]. Réécriture par fichier
/// temporaire puis renommage : un plantage pendant l'opération ne perd pas le journal.
fn tronquer_si_besoin(p: &Path, max: usize, garde: usize) -> std::io::Result<()> {
    let taille = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    if usize::try_from(taille).unwrap_or(usize::MAX) <= max {
        return Ok(());
    }
    let octets = std::fs::read(p)?;
    let mut debut = octets.len().saturating_sub(garde);
    // Début d'un rapport (ou d'une marque « vus ») après le point de coupe ; à défaut, une ligne.
    let suite = &octets[debut..];
    let coupe = [format!("\n{DEBUT_ENTREE}"), format!("\n{MARQUE_VU}")]
        .iter()
        .filter_map(|m| suite.windows(m.len()).position(|w| w == m.as_bytes()))
        .min()
        .or_else(|| suite.iter().position(|&b| b == b'\n'));
    debut += coupe.map_or(0, |c| c + 1);
    let mut nouveau = MARQUE_TRONQUE.as_bytes().to_vec();
    nouveau.extend_from_slice(&octets[debut..]);
    comicrust_core::atomic::ecrire_atomique(p, &nouveau)
}

/// Écrit un incident (horodatage local, version et système de cette application).
pub fn noter(
    data: &Path,
    genre: Genre,
    fil: Option<&str>,
    message: &str,
    emplacement: Option<&str>,
    pile: Option<&str>,
    adresses: Option<&str>,
) {
    let build = crate::plantage_pile::identifiant_build();
    let horodatage = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let systeme = systeme();
    let texte = formater(
        &Incident {
            genre,
            application: crate::hote::nom("ComicRust-Tauri"),
            version: crate::hote::version(),
            horodatage: &horodatage,
            systeme: &systeme,
            fil,
            message,
            emplacement,
            pile,
            build: Some(&build),
            adresses,
        },
        dossier_personnel().as_deref(),
    );
    let _ = ajouter(data, &texte);
}

thread_local! {
    /// Panique pendant l'écriture d'un rapport sur ce fil : pas de deuxième rapport (ni d'interblocage).
    static DANS_CROCHET: Cell<bool> = const { Cell::new(false) };
}

/// Paniques de fils de travail notées pendant cette session.
static PANIQUES_FIL: AtomicUsize = AtomicUsize::new(0);

/// Installe le crochet de panique (à appeler tôt dans `run`, une fois `data\` connu). Il s'applique à
/// **tous les fils** ; le crochet précédent (message sur la console de développement) est conservé.
pub fn installer(data: PathBuf) {
    let precedent = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if !DANS_CROCHET.with(|d| d.replace(true)) {
            let fil = std::thread::current();
            let genre = Genre::pour_fil(fil.name());
            // Fils de travail : nombre de rapports et de piles d'appels limité par session.
            let rang = if genre == Genre::PaniqueFil { PANIQUES_FIL.fetch_add(1, Ordering::Relaxed) } else { 0 };
            if rang < MAX_PANIQUES_FIL {
                let message = info.payload_as_str().unwrap_or("(panique sans message)");
                let emplacement = info.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()));
                let avec_pile = genre == Genre::Plantage || rang < MAX_PILES_FIL;
                let pile = avec_pile.then(|| std::backtrace::Backtrace::force_capture().to_string());
                let adresses = if avec_pile { crate::plantage_pile::adresses_du_fil() } else { None };
                let nom = fil.name().map_or_else(|| format!("{:?}", fil.id()), str::to_string);
                noter(&data, genre, Some(&nom), message, emplacement.as_deref(), pile.as_deref(), adresses.as_deref());
            }
            DANS_CROCHET.with(|d| d.set(false));
        }
        precedent(info);
    }));
}

/// Erreur JavaScript non rattrapée reçue de la fenêtre (commande `noter_erreur_js`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ErreurJs {
    /// `erreur` (`window.onerror`) ou `promesse` (`unhandledrejection`).
    pub genre: String,
    pub message: String,
    /// Script (adresse dans l'application), ligne et colonne, si connus.
    pub source: String,
    pub ligne: u32,
    pub colonne: u32,
    pub pile: String,
}

impl ErreurJs {
    /// Message (préfixé du genre) et emplacement, bornés.
    fn message_et_emplacement(&self) -> (String, Option<String>) {
        let prefixe = if self.genre == "promesse" { "promesse rejetée : " } else { "" };
        let message = format!("{prefixe}{}", borner(self.message.trim(), MAX_MESSAGE_JS));
        let source = borner(self.source.trim(), MAX_EMPLACEMENT);
        let emplacement = (!source.is_empty()).then(|| format!("{source}:{}:{}", self.ligne, self.colonne));
        (message, emplacement)
    }
}

/// Limitation du débit : `par_fenetre` rapports au plus par `fenetre`, `par_session` en tout.
#[derive(Debug)]
pub struct Limiteur {
    fenetre: Duration,
    par_fenetre: usize,
    par_session: usize,
    recents: Vec<Instant>,
    total: usize,
}

impl Limiteur {
    pub const fn nouveau(fenetre: Duration, par_fenetre: usize, par_session: usize) -> Self {
        Limiteur { fenetre, par_fenetre, par_session, recents: Vec::new(), total: 0 }
    }

    /// Le rapport arrivé à `maintenant` peut-il être écrit ?
    pub fn accepter(&mut self, maintenant: Instant) -> bool {
        if self.total >= self.par_session {
            return false;
        }
        self.recents.retain(|t| maintenant.saturating_duration_since(*t) < self.fenetre);
        if self.recents.len() >= self.par_fenetre {
            return false;
        }
        self.recents.push(maintenant);
        self.total += 1;
        true
    }
}

static LIMITEUR_JS: Mutex<Limiteur> =
    Mutex::new(Limiteur::nouveau(Duration::from_secs(60), MAX_JS_PAR_MINUTE, MAX_JS_SESSION));

/// Ajoute une erreur JavaScript au journal, si le débit le permet. `true` : écrite.
pub fn noter_erreur_js(data: &Path, erreur: &ErreurJs) -> bool {
    if !LIMITEUR_JS.lock().unwrap_or_else(PoisonError::into_inner).accepter(Instant::now()) {
        return false;
    }
    let (message, emplacement) = erreur.message_et_emplacement();
    let pile = borner(erreur.pile.trim(), MAX_PILE_JS);
    noter(data, Genre::ErreurJs, None, &message, emplacement.as_deref(), Some(&pile), None);
    true
}

/// Rapports non vus, lus au lancement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RapportPlantage {
    /// Rapports écrits depuis la dernière fois que l'utilisateur les a vus (à copier).
    pub texte: String,
    /// En-tête et message du dernier plantage (ou du dernier incident s'il n'y a pas de plantage).
    pub resume: String,
    /// Chemin du journal.
    pub fichier: String,
    /// Au moins un plantage (l'application s'est arrêtée) : la fenêtre est montrée au lancement.
    pub plantage: bool,
    /// Nombre de rapports non vus (tous genres).
    pub incidents: usize,
}

/// Découpe la partie non vue du journal en rapports.
fn rapports_non_vus(journal: &str) -> Vec<&str> {
    // Après la dernière marque « vus » (au début d'une ligne).
    let non_vu = match journal.rfind(&format!("\n{MARQUE_VU}")) {
        Some(i) => journal[i + 1..].split_once('\n').map_or("", |(_, suite)| suite),
        None if journal.starts_with(MARQUE_VU) => journal.split_once('\n').map_or("", |(_, suite)| suite),
        None => journal,
    };
    let mut debuts: Vec<usize> = non_vu.match_indices(&format!("\n{DEBUT_ENTREE}")).map(|(i, _)| i + 1).collect();
    if non_vu.starts_with(DEBUT_ENTREE) {
        debuts.insert(0, 0);
    }
    if debuts.is_empty() {
        // Journal d'une version précédente (rapports sans en-tête « ════ ») : elle ne notait que
        // les paniques du fil principal, c'est donc un plantage.
        let reste = non_vu.trim_start_matches(MARQUE_TRONQUE);
        return if reste.trim().is_empty() { Vec::new() } else { vec![reste] };
    }
    debuts
        .iter()
        .enumerate()
        .map(|(k, &d)| non_vu[d..debuts.get(k + 1).copied().unwrap_or(non_vu.len())].trim_end())
        .collect()
}

/// Un rapport est-il un plantage ? (ancien format sans en-tête : oui).
fn est_plantage(rapport: &str) -> bool {
    match rapport.lines().next() {
        Some(entete) if entete.starts_with(DEBUT_ENTREE) => {
            entete.contains(&format!("— {} ════", Genre::Plantage.libelle()))
        }
        _ => true,
    }
}

/// Rapports non vus (fichier absent, vide ou tout déjà vu : `None`).
pub fn lire(data: &Path) -> Option<RapportPlantage> {
    let p = chemin(data);
    let journal = std::fs::read(&p).ok().map(|o| String::from_utf8_lossy(&o).into_owned())?;
    let rapports = rapports_non_vus(&journal);
    if rapports.is_empty() {
        return None;
    }
    let plantage = rapports.iter().any(|r| est_plantage(r));
    let choisi = rapports.iter().rev().find(|r| !plantage || est_plantage(r)).copied().unwrap_or_default();
    // Résumé : en-tête, fil et message (les lignes avant l'emplacement et la pile).
    let resume = choisi
        .lines()
        .take_while(|l| !l.starts_with("Emplacement :") && !l.starts_with("Pile d'appels :"))
        .take(6)
        .collect::<Vec<_>>()
        .join("\n");
    Some(RapportPlantage {
        texte: rapports.join("\n\n") + "\n",
        resume,
        fichier: p.display().to_string(),
        plantage,
        incidents: rapports.len(),
    })
}

/// L'utilisateur a vu les rapports : une marque est ajoutée au journal (gardé pour un signalement
/// ultérieur, « Ouvrir le rapport ») ; ils ne seront plus signalés. Sans journal : rien à faire.
pub fn acquitter(data: &Path) -> Result<(), String> {
    let p = chemin(data);
    if !p.is_file() {
        return Ok(());
    }
    let horodatage = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    ajouter(data, &format!("{MARQUE_VU}{horodatage} ────\n")).map_err(|e| format!("{} : {e}", p.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn incident<'a>(genre: Genre, message: &'a str) -> Incident<'a> {
        Incident {
            genre,
            application: "ComicRust-Tauri",
            version: "1.0.7",
            horodatage: "2026-11-29 10:00:00",
            systeme: "windows x86_64",
            fil: (genre != Genre::ErreurJs).then_some("main"),
            message,
            emplacement: Some("src/x.rs:1:1"),
            pile: Some("pile 1\npile 2"),
            build: None,
            adresses: None,
        }
    }

    /// Recette tauri-v1.0.7 : version publiée sans symboles. La pile « <unknown> » est omise ; la
    /// ligne Build et les adresses `module+0xRVA` sont écrites.
    #[test]
    fn rapport_avec_build_et_adresses() {
        let inconnue = "   0: <unknown>\n   1: <unknown>\n   2: <unknown>\n";
        let adresses = "  0: ComicRust-Tauri.exe+0x1a2b3c\n  1: ntdll.dll+0x9f1e0\n";
        let t = formater(
            &Incident {
                pile: Some(inconnue),
                build: Some("1.0.8 (abc1234)"),
                adresses: Some(adresses),
                ..incident(Genre::Plantage, "boum")
            },
            None,
        );
        assert_eq!(
            t,
            "════ ComicRust-Tauri v1.0.7 — 2026-11-29 10:00:00 — plantage ════\nSystème : windows x86_64\n\
             Build : 1.0.8 (abc1234)\nFil : main\nMessage : boum\nEmplacement : src/x.rs:1:1\n\
             Adresses (module+RVA, à symboliser avec le PDB de la release) :\n\
             \x20 0: ComicRust-Tauri.exe+0x1a2b3c\n  1: ntdll.dll+0x9f1e0\n"
        );
        // Pile résolue (développement) : gardée, avant les adresses ; pile JavaScript : gardée.
        assert!(pile_resolue("   0: std::panicking::begin_panic\n             at src/x.rs:1\n   1: <unknown>"));
        assert!(!pile_resolue(inconnue));
        // Recette tauri-v1.0.8 : seules des trames du système sont nommées → pile omise.
        assert!(!pile_resolue(
            "   0: <unknown>\n   1: <unknown>\n   2: BaseThreadInitThunk\n   3: RtlUserThreadStart\n"
        ));
        assert!(pile_resolue("at f (http://tauri.localhost/a.js:1:2)"));
        // Le résumé de la fenêtre au lancement suivant inclut la ligne Build.
        let d = tempfile::tempdir().unwrap();
        ajouter(d.path(), &t).unwrap();
        let lu = lire(d.path()).unwrap();
        assert!(lu.plantage && lu.resume.contains("Build : 1.0.8 (abc1234)") && lu.resume.contains("boum"));
    }

    #[test]
    fn format_du_rapport() {
        let t = formater(&incident(Genre::Plantage, "boum"), None);
        assert_eq!(
            t,
            "════ ComicRust-Tauri v1.0.7 — 2026-11-29 10:00:00 — plantage ════\nSystème : windows x86_64\n\
             Fil : main\nMessage : boum\nEmplacement : src/x.rs:1:1\nPile d'appels :\npile 1\npile 2\n"
        );
        let js = formater(&Incident { pile: None, ..incident(Genre::ErreurJs, "x is undefined") }, None);
        assert!(js.contains("— erreur JavaScript ════") && !js.contains("Fil :") && !js.contains("Pile"));
    }

    #[test]
    fn dossier_personnel_masque() {
        let perso = Path::new(r"C:\Users\Jean");
        assert_eq!(
            masquer_dossier_personnel(r"échec : c:\users\jean\BD\a.cbz et C:/Users/Jean/x", Some(perso)),
            r"échec : %USERPROFILE%\BD\a.cbz et %USERPROFILE%/x"
        );
        // Un autre utilisateur au nom plus long n'est pas touché ; chemin trop court ignoré.
        assert_eq!(masquer_dossier_personnel(r"C:\Users\Jeanne\a", Some(perso)), r"C:\Users\Jeanne\a");
        assert_eq!(masquer_dossier_personnel("/a/b", Some(Path::new("/"))), "/a/b");
        assert_eq!(masquer_dossier_personnel("/home/jean/a", Some(Path::new("/home/jean/"))), "~/a");
        assert_eq!(masquer_dossier_personnel("rien", None), "rien");
        // Dans un rapport formaté : message, emplacement et pile.
        let t = formater(
            &Incident {
                emplacement: Some(r"C:\Users\Jean\x.rs:1:1"),
                ..incident(Genre::Plantage, r"C:\Users\Jean\a.cbz")
            },
            Some(perso),
        );
        assert!(!t.contains("Jean") && t.contains(r"%USERPROFILE%\a.cbz"));
    }

    #[test]
    fn tailles_bornees() {
        assert_eq!(borner("abc", 3), "abc");
        assert_eq!(borner("éé", 3), "é… [tronqué]");
        let long = "x".repeat(MAX_MESSAGE * 2);
        let t = formater(&Incident { pile: Some(&long), ..incident(Genre::Plantage, &long) }, None);
        assert!(t.len() < MAX_MESSAGE + MAX_PILE + 1024 && t.contains("[tronqué]"));
    }

    #[test]
    fn ecriture_lecture_et_acquittement() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(lire(d.path()), None);
        acquitter(d.path()).unwrap();
        assert!(!chemin(d.path()).exists(), "rien à acquitter : aucun fichier créé");
        // Une erreur JavaScript seule : signalée comme incident, pas comme plantage.
        ajouter(d.path(), &formater(&incident(Genre::ErreurJs, "js"), None)).unwrap();
        let r = lire(d.path()).unwrap();
        assert!(!r.plantage);
        assert_eq!(r.incidents, 1);
        // Puis un plantage : il devient le résumé.
        ajouter(d.path(), &formater(&incident(Genre::Plantage, "boum"), None)).unwrap();
        ajouter(d.path(), &formater(&incident(Genre::PaniqueFil, "fil"), None)).unwrap();
        let r = lire(d.path()).unwrap();
        assert!(r.plantage);
        assert_eq!(r.incidents, 3);
        assert!(r.resume.contains("— plantage ════") && r.resume.contains("Message : boum"));
        assert!(!r.resume.contains("Pile"), "le résumé s'arrête avant l'emplacement : {}", r.resume);
        assert!(r.texte.contains("Message : js") && r.texte.contains("Message : fil"));
        assert!(r.fichier.ends_with(FICHIER));
        // Vu : plus rien à signaler, mais le journal est gardé.
        acquitter(d.path()).unwrap();
        assert_eq!(lire(d.path()), None);
        let journal = std::fs::read_to_string(chemin(d.path())).unwrap();
        assert!(journal.contains("Message : boum") && journal.contains(MARQUE_VU));
        // Un nouvel incident après la marque : seul lui est signalé.
        ajouter(d.path(), &formater(&incident(Genre::ErreurJs, "après"), None)).unwrap();
        let r = lire(d.path()).unwrap();
        assert_eq!((r.incidents, r.plantage), (1, false));
        assert!(r.texte.contains("après") && !r.texte.contains("boum"));
    }

    #[test]
    fn ancien_format_lu_comme_plantage() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(chemin(d.path()), "  \n").unwrap();
        assert_eq!(lire(d.path()), None);
        std::fs::write(
            chemin(d.path()),
            "ComicRust-Tauri v1.0.6 — t\nFil : main\npanicked at a.rs:1:1:\nboum\n\npile\n",
        )
        .unwrap();
        let r = lire(d.path()).unwrap();
        assert!(r.plantage && r.resume.starts_with("ComicRust-Tauri v1.0.6"));
    }

    #[test]
    fn troncature_garde_les_plus_recents() {
        let d = tempfile::tempdir().unwrap();
        // ~80 rapports de 3 Ko : le journal dépasse 200 Ko, le début est supprimé.
        let pile = "y".repeat(3000);
        for k in 0..80 {
            let m = format!("rapport-{k:03}");
            ajouter(d.path(), &formater(&Incident { pile: Some(&pile), ..incident(Genre::PaniqueFil, &m) }, None))
                .unwrap();
        }
        let journal = std::fs::read_to_string(chemin(d.path())).unwrap();
        assert!(journal.len() <= TAILLE_MAX, "taille {}", journal.len());
        assert!(journal.starts_with(MARQUE_TRONQUE));
        assert!(journal[MARQUE_TRONQUE.len()..].starts_with(DEBUT_ENTREE), "coupé au début d'un rapport");
        assert!(journal.contains("rapport-079") && !journal.contains("rapport-000"));
        // Les rapports gardés sont toujours lus.
        let r = lire(d.path()).unwrap();
        assert!(r.incidents > 10 && r.texte.contains("rapport-079") && !r.texte.contains("(début du journal"));
    }

    #[test]
    fn limiteur_de_debit() {
        let mut l = Limiteur::nouveau(Duration::from_secs(60), 2, 3);
        let t0 = Instant::now();
        assert!(l.accepter(t0) && l.accepter(t0));
        assert!(!l.accepter(t0 + Duration::from_secs(1)), "2 par minute au plus");
        assert!(l.accepter(t0 + Duration::from_secs(61)));
        assert!(!l.accepter(t0 + Duration::from_secs(200)), "3 par session au plus");
    }

    #[test]
    fn erreur_js_bornee() {
        let e = ErreurJs {
            genre: "promesse".into(),
            message: "m".repeat(MAX_MESSAGE_JS * 3),
            source: "http://tauri.localhost/assets/index.js".into(),
            ligne: 3,
            colonne: 7,
            pile: String::new(),
        };
        let (m, emp) = e.message_et_emplacement();
        assert!(m.starts_with("promesse rejetée : ") && m.len() < MAX_MESSAGE_JS + 64);
        assert_eq!(emp.as_deref(), Some("http://tauri.localhost/assets/index.js:3:7"));
        let d = tempfile::tempdir().unwrap();
        assert!(noter_erreur_js(d.path(), &ErreurJs { message: "x is undefined".into(), ..Default::default() }));
        let r = lire(d.path()).unwrap();
        assert!(!r.plantage && r.texte.contains("Message : x is undefined") && r.texte.contains("erreur JavaScript"));
    }

    #[test]
    fn genre_selon_le_fil() {
        assert_eq!(Genre::pour_fil(Some("main")), Genre::Plantage);
        assert_eq!(Genre::pour_fil(Some("couvertures-1")), Genre::PaniqueFil);
        assert_eq!(Genre::pour_fil(None), Genre::PaniqueFil);
    }

    /// Le crochet installé note la panique d'un fil de travail (genre, fil, message, emplacement,
    /// pile), sans la signaler comme plantage.
    #[test]
    fn crochet_installe_sur_un_fil() {
        let d = tempfile::tempdir().unwrap();
        installer(d.path().to_path_buf());
        let r = std::thread::Builder::new()
            .name("fil-de-test-plantage".into())
            .spawn(|| panic!("panique de test 7f3c"))
            .unwrap()
            .join();
        // Crochet par défaut remis (les autres tests ne doivent plus écrire dans ce dossier).
        let _ = std::panic::take_hook();
        assert!(r.is_err());
        let journal = std::fs::read_to_string(chemin(d.path())).unwrap();
        let a_moi = journal.split(DEBUT_ENTREE).find(|r| r.contains("panique de test 7f3c")).expect("rapport écrit");
        assert!(a_moi.contains("— panique d'un fil de travail ════"), "{a_moi}");
        assert!(a_moi.contains("Fil : fil-de-test-plantage"));
        assert!(a_moi.contains("Emplacement : ") && a_moi.contains("plantage.rs:"));
        assert!(a_moi.contains(&format!("v{}", env!("CARGO_PKG_VERSION"))));
        assert!(a_moi.contains(&format!("Build : {}", crate::plantage_pile::identifiant_build())), "{a_moi}");
        // Adresses relatives aux modules (Linux glibc ici ; Windows : vérifié par la CI Windows).
        #[cfg(any(all(target_os = "linux", target_env = "gnu"), all(windows, feature = "app")))]
        assert!(a_moi.contains("Adresses (module+RVA") && a_moi.contains("+0x"), "{a_moi}");
        let lu = lire(d.path()).unwrap();
        assert!(!lu.plantage, "une panique de fil n'est pas un plantage");
    }
}
