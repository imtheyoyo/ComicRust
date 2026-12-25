//! Scripts Python (étape 7, `tauri-v0.9.0`). Contrat : `docs/tauri/ipc-scripts.md`.
//!
//! Le moteur est celui du cœur (`comicrust_core::scripting` : découverte, exécution dans un
//! processus Python séparé, protocole, formulaires vérifiés). Ce module reprend, **dupliqué**,
//! le comportement de la version egui (`crates/comicrust/src/scripts/` et `ui/scripts_ui.rs`) :
//! - découverte des scripts du dossier `scripts\` à côté de l'exécutable, scripts activés /
//!   désactivés, réglages de chaque script dans `data\comicrust-tauri.json` (section `scripts`,
//!   valeurs secrètes chiffrées, jamais renvoyées en clair ni journalisées) ; module
//!   `comicrust.py` écrit dans `data\python\` ;
//! - exécution lancée du menu : **un script interactif à la fois**, questions / formulaires /
//!   listes de choix posées au front par événements (le fil du script attend, jamais l'IPC),
//!   arrêt poli puis forcé (délai de grâce du cœur, 3 s), puis aperçu et application
//!   ([`apercu`]) ;
//! - automatismes (`Startup`, `BookOpened`, `BookClosed`, `NewBooks`) : désactivés par défaut,
//!   un à la fois par hook, aucune question, 300 s au plus, modifications appliquées au fil de
//!   l'eau, journal `scripts:auto` ;
//! - hook `Editor` (fenêtre Infos) : les champs proposés reviennent dans `script:fin.champs` ;
//! - pendant l'application des modifications d'un script du menu, le **créneau interactif reste
//!   occupé** jusqu'au bilan (aucun autre script ne se lance, `executionEnCours` le signale) ;
//!   `script_arreter` l'arrête entre deux livres ;
//! - fermeture de l'application : tout est annulé, attente de 8 s au plus, sans jamais couper
//!   une application en cours (menu ou automatisme) au milieu d'un livre (borne de sécurité :
//!   [`ATTENTE_FERMETURE_APPLICATION`]).
//!
//! Aucune dépendance à Tauri : tout est testé ici (`tests_scripts.rs`) ; `app.rs` ne fait que
//! relier les commandes et les événements.

pub mod apercu;
pub mod encadrement;
pub mod formulaires;
pub mod hote;

use crate::biblio::Biblio;
use crate::edition::Edition;
use crate::lecteur::Lecteur;
use crate::reglages::{self, ReglagesScripts, ReglagesTraduction, ReglagesTraductionComplets};
use crate::traduction::Service;
use apercu::{Apercu, ApercuCalcule, Applicateur, Bilan, ResultatDossiersVides};
use comicrust_core::db::ComicDatabase;
use comicrust_core::library::LibraryBook;
use comicrust_core::scripting::{
    self, discover_with_warnings, dossiers_vides, AppliedRenames, DiscoveryWarning, Hook, RunContext, RunHandle,
    RunOptions, RunResult, RunState, ScriptEntry, ScriptRunner, ScriptSettings,
};
use encadrement::Encadrement;
use hote::{Attentes, Decompte, EnDirect, HoteTauri, Ouvreur, ReglagesScriptsHote};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Fermeture de l'application : délai maximum d'attente des scripts (comme la version egui).
pub const ATTENTE_FERMETURE: Duration = Duration::from_secs(8);
/// Fermeture pendant une application de modifications (menu ou automatisme) : l'arrêt est
/// demandé entre deux livres et l'on attend la fin du livre en cours — un fichier déplacé a
/// toujours sa fiche à jour (comme la version egui, qui attend sans limite). Borne de sécurité
/// de **5 minutes** : largement de quoi finir le déplacement d'un gros fichier vers un partage
/// réseau lent ; au-delà, l'opération est considérée comme bloquée (partage injoignable…) et
/// ComicRust se ferme quand même.
pub const ATTENTE_FERMETURE_APPLICATION: Duration = Duration::from_secs(300);
/// Valeur montrée à la place d'une valeur secrète définie (jamais la valeur elle-même).
pub const SECRET_MASQUE: &str = "••••";
/// Clé réservée des réglages rendus au front : liste des clés secrètes (champ toujours masqué,
/// même quand le secret n'est pas défini ou illisible). Ignorée à l'écriture.
pub const CLE_SECRETS: &str = "$secrets";
/// Début du refus d'un script qui ne sert qu'à modifier des fichiers (serveur web).
pub const REFUS_FICHIERS: &str = "Ce script modifie les fichiers des livres. ";
/// Début du refus d'une clé de traduction impossible (serveur web).
pub const CLE_INVALIDE: &str = "Ce n'est pas une clé d'API : ";
/// « Script » auquel les clés de traduction sont liées par le chiffrement du serveur web. Un vrai script est un chemin en `.py`.
const SCRIPT_TRADUCTION: &str = "#traduction";
/// Exécutions terminées gardées (aperçu, application).
const EXECUTIONS_GARDEES: usize = 8;
/// Taille maximale d'une image de menu (`#@Image`) renvoyée en URL `data:`.
const IMAGE_MENU_MAX: u64 = 512 * 1024;

fn verrou<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ───────────────────────────── Événements ─────────────────────────────

/// Événements transmis au front par `app.rs` (noms et charges du contrat).
#[derive(Debug, Clone, PartialEq)]
pub enum EvenementScript {
    Journal {
        run_id: String,
        genre: &'static str,
        texte: String,
    },
    Progression {
        run_id: String,
        fraction: Option<f32>,
        texte: Option<String>,
        detail: Option<String>,
        image: Option<String>,
    },
    Question {
        run_id: String,
        req_id: u64,
        genre: &'static str,
        titre: String,
        texte: String,
        question: Option<Value>,
    },
    Formulaire {
        run_id: String,
        req_id: u64,
        spec: Value,
    },
    Choix {
        run_id: String,
        req_id: u64,
        spec: Value,
    },
    Vignette {
        run_id: String,
        req_id: u64,
        rang: usize,
        image: String,
    },
    Fin {
        run_id: String,
        etat: &'static str,
        erreur: Option<String>,
        nb_modifs: usize,
        champs: Option<Map<String, Value>>,
    },
    Applique {
        run_id: String,
        bilan: Bilan,
    },
    /// Serveur web : adresse à ouvrir par le navigateur (http/https, vérifiée).
    OuvrirUrl {
        run_id: String,
        url: String,
    },
    /// Serveur web : texte à copier par le navigateur.
    CopierTexte {
        run_id: String,
        texte: String,
    },
    Auto {
        script: String,
        hook: String,
        ligne: String,
    },
    /// Fiches modifiées par une application (même événement que l'édition).
    BibliothequeModifiee {
        ids: Vec<String>,
    },
}

impl EvenementScript {
    /// Nom de l'événement Tauri et sa charge JSON (camelCase).
    pub fn pour_le_front(&self) -> (&'static str, Value) {
        let sans_nul = |mut v: Value| {
            if let Value::Object(o) = &mut v {
                o.retain(|_, x| !x.is_null());
            }
            v
        };
        match self {
            EvenementScript::Journal { run_id, genre, texte } => {
                ("script:journal", json!({"runId": run_id, "genre": genre, "texte": texte}))
            }
            EvenementScript::Progression { run_id, fraction, texte, detail, image } => (
                "script:progression",
                sans_nul(
                    json!({"runId": run_id, "fraction": fraction, "texte": texte, "detail": detail, "image": image}),
                ),
            ),
            EvenementScript::Question { run_id, req_id, genre, titre, texte, question } => (
                "script:question",
                sans_nul(json!({"runId": run_id, "reqId": req_id, "genre": genre, "titre": titre, "texte": texte,
                                "question": question})),
            ),
            EvenementScript::Formulaire { run_id, req_id, spec } => {
                ("script:formulaire", json!({"runId": run_id, "reqId": req_id, "spec": spec}))
            }
            EvenementScript::Choix { run_id, req_id, spec } => {
                ("script:choix", json!({"runId": run_id, "reqId": req_id, "spec": spec}))
            }
            EvenementScript::Vignette { run_id, req_id, rang, image } => {
                ("script:vignette", json!({"runId": run_id, "reqId": req_id, "rang": rang, "image": image}))
            }
            EvenementScript::Fin { run_id, etat, erreur, nb_modifs, champs } => (
                "script:fin",
                sans_nul(json!({"runId": run_id, "etat": etat, "erreur": erreur, "nbModifs": nb_modifs,
                                "champs": champs})),
            ),
            EvenementScript::Applique { run_id, bilan } => {
                ("script:applique", json!({"runId": run_id, "bilan": bilan}))
            }
            EvenementScript::OuvrirUrl { run_id, url } => ("script:ouvrir-url", json!({"runId": run_id, "url": url})),
            EvenementScript::CopierTexte { run_id, texte } => {
                ("script:copier-texte", json!({"runId": run_id, "texte": texte}))
            }
            EvenementScript::Auto { script, hook, ligne } => {
                ("scripts:auto", json!({"script": script, "hook": hook, "ligne": ligne}))
            }
            EvenementScript::BibliothequeModifiee { ids } => ("bibliotheque-modifiee", json!({ "ids": ids })),
        }
    }
}

/// Sortie des événements (appelée depuis n'importe quel fil).
pub type Sortie = Arc<dyn Fn(EvenementScript) + Send + Sync>;

// ───────────────────────────── Contrat IPC ─────────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct InfoPython {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chemin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub erreur: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InfoScript {
    /// Identifiant du point d'entrée : `#@Key`, sinon `chemin/relatif.py:fonction`.
    pub id: String,
    pub nom: String,
    /// Titre de l'entrée du script dans les menus : `#@Group`, sinon `#@Name` de la première
    /// entrée du même fichier (ordre de découverte). Partagé par toutes les fonctions du fichier.
    pub groupe: String,
    /// Libellé de la commande dans le sous-menu du script : `#@Menu`, sinon `#@Name`.
    pub menu: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auteur: Option<String>,
    pub hooks: Vec<&'static str>,
    /// Fichier, chemin relatif au dossier `scripts\` (séparateurs `/`).
    pub fichier: String,
    pub actif: bool,
    /// Image du menu (`#@Image`) en URL `data:`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Identifiant de la fonction `ConfigScript` du même fichier (bouton « Réglages »).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reglages: Option<String>,
    /// Serveur web : `fourni` ou `personnel`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origine: Option<&'static str>,
    /// Serveur web : script fourni qui ne sert qu'à modifier des fichiers.
    #[serde(rename = "modifieFichiers", skip_serializing_if = "std::ops::Not::not")]
    pub modifie_fichiers: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EtatScripts {
    pub python: InfoPython,
    pub scripts: Vec<InfoScript>,
    pub avertissements: Vec<String>,
    pub auto: bool,
    pub ecriture_autorisee: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motif_lecture_seule: Option<String>,
    /// Serveur web : les scripts peuvent-ils modifier les fichiers des livres ?
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ecriture_fichiers: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub motif_fichiers: Option<String>,
    /// Dossier des scripts (à ouvrir dans l'Explorateur).
    pub dossier: String,
    /// Exécution interactive en cours (lancée ou en application), s'il y en a une.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub execution_en_cours: Option<String>,
}

// ───────────────────────────── File des automatismes ─────────────────────────────

/// Automatisme à lancer.
#[derive(Debug, Clone, PartialEq)]
pub struct TacheAuto {
    pub entree: ScriptEntry,
    pub hook: Hook,
    pub ids: Vec<String>,
}

/// File d'attente des automatismes (`AutoQueue` de la version egui) : **un seul à la fois par
/// hook**, les suivants attendent leur tour ; des hooks différents peuvent tourner ensemble.
#[derive(Debug, Default)]
pub struct FileAuto {
    attente: BTreeMap<Hook, VecDeque<TacheAuto>>,
    en_cours: BTreeSet<Hook>,
}

impl FileAuto {
    /// Au-delà, les nouveaux déclenchements d'un hook sont ignorés.
    pub const MAX_ATTENTE: usize = 50;

    pub fn ajouter(&mut self, t: TacheAuto) -> bool {
        let q = self.attente.entry(t.hook).or_default();
        if q.len() >= Self::MAX_ATTENTE {
            return false;
        }
        q.push_back(t);
        true
    }

    /// Tâches à lancer maintenant : la première de chaque hook libre, marquée « en cours ».
    pub fn pretes(&mut self) -> Vec<TacheAuto> {
        let mut out = Vec::new();
        for (hook, q) in &mut self.attente {
            if self.en_cours.contains(hook) {
                continue;
            }
            if let Some(t) = q.pop_front() {
                self.en_cours.insert(*hook);
                out.push(t);
            }
        }
        self.attente.retain(|_, q| !q.is_empty());
        out
    }

    pub fn terminee(&mut self, hook: Hook) {
        self.en_cours.remove(&hook);
    }

    pub fn vider(&mut self) {
        self.attente.clear();
    }

    pub fn en_attente(&self) -> usize {
        self.attente.values().map(VecDeque::len).sum()
    }
}

// ───────────────────────────── Réglages ─────────────────────────────

/// Réglages des scripts en mémoire, écrits dans `data\comicrust-tauri.json` à chaque changement.
struct Reglages {
    data: PathBuf,
    r: Mutex<ReglagesScripts>,
    /// Serveur web : chiffrement des valeurs secrètes (ailleurs : DPAPI).
    encadrement: Option<Arc<dyn Encadrement>>,
}

impl Reglages {
    fn enregistrer(&self, copie: ReglagesScripts) -> Result<(), String> {
        reglages::modifier(&self.data, |r| r.scripts = copie).map(drop)
    }

    /// Modifie les réglages en mémoire et les écrit **sous le verrou** : deux modifications
    /// simultanées sont écrites dans l'ordre où elles ont été faites (le fichier finit toujours
    /// identique aux réglages en mémoire).
    fn modifier(&self, f: impl FnOnce(&mut ReglagesScripts)) -> Result<(), String> {
        let mut g = verrou(&self.r);
        f(&mut g);
        self.enregistrer(g.clone())
    }
}

impl ReglagesScriptsHote for Reglages {
    fn lire(&self, cle: &str) -> ScriptSettings {
        let Some(v) = verrou(&self.r).valeurs.get(cle).cloned() else { return ScriptSettings::default() };
        match &self.encadrement {
            Some(e) => ScriptSettings::from_stored_with(&v, &|nom, chiffre| e.dechiffrer(cle, nom, chiffre)),
            None => ScriptSettings::from_stored(&v),
        }
    }

    fn ecrire(&self, cle: &str, s: &ScriptSettings) -> Result<(), String> {
        let stored = match &self.encadrement {
            Some(e) => {
                let echec = std::cell::RefCell::new(None);
                let v = s.to_stored_with(&|nom, clair| {
                    if clair.is_empty() {
                        return String::new();
                    }
                    e.chiffrer(cle, nom, clair).unwrap_or_else(|m| {
                        *echec.borrow_mut() = Some(m);
                        String::new()
                    })
                });
                if let Some(m) = echec.into_inner() {
                    return Err(format!("réglage secret non enregistré : {m}"));
                }
                v
            }
            None => s.to_stored(),
        };
        self.modifier(|r| {
            r.valeurs.insert(cle.to_string(), stored);
        })
    }
}

/// Actif ? Le choix de l'utilisateur prime ; sans choix, l'en-tête `#@Enabled`.
fn est_actif(r: &ReglagesScripts, e: &ScriptEntry) -> bool {
    let id = e.id();
    if r.desactives.contains(&id) {
        false
    } else if r.actives.contains(&id) {
        true
    } else {
        e.enabled_by_default
    }
}

// ───────────────────────────── Exécutions ─────────────────────────────

/// Une exécution (menu, Editor ou automatisme).
struct Execution {
    run_id: String,
    entree: ScriptEntry,
    hook: Hook,
    stop: Arc<AtomicBool>,
    attentes: Arc<Attentes>,
    handle: Mutex<Option<RunHandle>>,
    resultat: Mutex<Option<RunResult>>,
    apercu: Mutex<Option<ApercuCalcule>>,
    /// Arrêt de l'application (entre deux livres).
    stop_application: Arc<AtomicBool>,
    en_application: AtomicBool,
    /// Dossiers vides après l'application, en attente de la confirmation de l'utilisateur
    /// (`script_dossiers_vides`) ; vidé par la réponse, quelle qu'elle soit.
    dossiers_proposes: Mutex<Vec<PathBuf>>,
    /// Hook Editor : fiche affichée dans la fenêtre Infos (champs non enregistrés compris).
    editeur: Option<LibraryBook>,
    /// Serveur web : place occupée parmi les scripts en cours, rendue à la fin du script.
    place: Mutex<Option<Box<dyn std::any::Any + Send + Sync>>>,
    /// Serveur web, script qui peut écrire dans les fichiers : leur état au lancement.
    fichiers_avant: Mutex<Vec<(String, PathBuf, Empreinte)>>,
    /// Serveur web : début du nom des fichiers provisoires de cette exécution.
    provisoires: Mutex<String>,
}

/// Taille et date d'un fichier (`None` : absent).
type Empreinte = Option<(u64, Option<std::time::SystemTime>)>;

/// Au-delà, les fichiers réécrits par un script ne sont pas recherchés un par un.
const FICHIERS_SUIVIS: usize = 5000;

fn empreinte(chemin: &Path) -> Empreinte {
    std::fs::metadata(chemin).ok().map(|m| (m.len(), m.modified().ok()))
}

impl Execution {
    fn terminee(&self) -> bool {
        verrou(&self.resultat).is_some()
    }

    fn occupee(&self) -> bool {
        !self.terminee() || self.en_application.load(Ordering::SeqCst)
    }

    fn arreter(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = verrou(&self.handle).as_ref() {
            h.cancel();
        }
        self.attentes.vider();
        self.stop_application.store(true, Ordering::SeqCst);
    }
}

#[derive(Default)]
struct Etat {
    entrees: Vec<ScriptEntry>,
    avertissements: Vec<DiscoveryWarning>,
    /// Serveur web : dossiers d'où viennent `entrees`, et leur génération.
    dossiers: Vec<encadrement::DossierScripts>,
    generation: u64,
    erreur_dossier: Option<String>,
    execs: Vec<Arc<Execution>>,
    interactif: Option<Arc<Execution>>,
    file: FileAuto,
    autos: Vec<Arc<Execution>>,
    startup_fait: bool,
}

/// Paramètres du service (chemins, interpréteur forcé pour les tests).
pub struct ConfigScripts {
    pub data: PathBuf,
    /// Dossier des scripts (`scripts\` à côté de l'exécutable). Vide : pas de scripts, rien n'est créé.
    pub dossier: PathBuf,
    /// Dossier de l'exécutable (Python embarqué `python\`).
    pub dossier_exe: PathBuf,
    /// Interpréteur imposé (`None` : `find_python`).
    pub python: Option<PathBuf>,
    /// Règles du serveur web ; `None` : application Windows.
    pub encadrement: Option<Arc<dyn Encadrement>>,
}

/// Variable d'environnement qui impose le dossier des scripts (conteneur : volume monté).
pub const VARIABLE_SCRIPTS: &str = "COMICRUST_SCRIPTS";

impl ConfigScripts {
    /// Emplacements de l'application portable (`scripts\` à côté de l'exécutable).
    pub fn portable(data: PathBuf) -> ConfigScripts {
        Self::portable_avec(data, None)
    }

    /// Aucun script (serveur web) : ni dossier créé, ni interpréteur cherché sur la machine.
    pub fn desactives(data: PathBuf) -> ConfigScripts {
        let python = Some(PathBuf::from("/nonexistent/python"));
        ConfigScripts { data, dossier: PathBuf::new(), dossier_exe: PathBuf::new(), python, encadrement: None }
    }

    /// Ce qui interdit de modifier les fichiers des livres (serveur web ; `None` : application Windows).
    pub fn protection(&self) -> Option<crate::biblio::Protection> {
        if let Some(e) = self.encadrement.clone() {
            return Some(Arc::new(move || e.motif_fichiers()));
        }
        // Seul `desactives` n'a pas de dossier.
        let sans_scripts = self.dossier.as_os_str().is_empty();
        sans_scripts.then(|| -> crate::biblio::Protection {
            Arc::new(|| Some("les scripts, seuls à modifier les fichiers des livres, ne sont pas activés".into()))
        })
    }

    /// Scripts d'un compte du serveur web, d'après les règles de `encadrement`.
    pub fn encadres(data: PathBuf, python: PathBuf, encadrement: Arc<dyn Encadrement>) -> ConfigScripts {
        let dossier = encadrement.dossiers().pop().map(|d| d.chemin).unwrap_or_default();
        ConfigScripts {
            data,
            dossier,
            dossier_exe: PathBuf::new(),
            python: Some(python),
            encadrement: Some(encadrement),
        }
    }

    /// Comme [`ConfigScripts::portable`], avec un dossier de scripts choisi : `None` garde
    /// `scripts\` à côté de l'exécutable. Le dossier de l'exécutable reste celui du Python embarqué.
    pub fn portable_avec(data: PathBuf, dossier_scripts: Option<PathBuf>) -> ConfigScripts {
        let exe = crate::portable::exe_dir();
        let dossier = dossier_scripts.unwrap_or_else(|| exe.join("scripts"));
        ConfigScripts { data, dossier, dossier_exe: exe, python: None, encadrement: None }
    }

    /// Dossier de scripts imposé par [`VARIABLE_SCRIPTS`] : `valeur` est celle de la variable
    /// (fonction pure, sans lire l'environnement). Vide ou absente : `None` (comportement par
    /// défaut) ; un chemin relatif est gardé tel quel (résolu par le dossier courant du serveur).
    pub fn dossier_depuis(valeur: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
        valeur.filter(|v| !v.to_string_lossy().trim().is_empty()).map(PathBuf::from)
    }

    /// Configuration d'un serveur : dossier de scripts pris dans `COMICRUST_SCRIPTS` s'il est défini.
    pub fn depuis_environnement(data: PathBuf) -> ConfigScripts {
        let valeur = std::env::var_os(VARIABLE_SCRIPTS);
        Self::portable_avec(data, Self::dossier_depuis(valeur.as_deref()))
    }
}

struct Interne {
    config: ConfigScripts,
    applicateur: Applicateur,
    sortie: Sortie,
    ouvreur: Ouvreur,
    presse_papiers: Ouvreur,
    reglages: Arc<Reglages>,
    etat: Mutex<Etat>,
    /// Fermeture demandée (partagée avec les applications au fil de l'eau des automatismes).
    fermeture: Arc<AtomicBool>,
    /// Applications de modifications en cours (menu et automatismes).
    applications: Arc<AtomicUsize>,
    compteur: AtomicU64,
    /// Remplace le service de traduction réel (tests, sans réseau ni clé).
    fabrique_traduction: Option<FabriqueClient>,
}

/// Fabrique d'un client de traduction (tests).
pub type FabriqueClient = Arc<dyn Fn() -> Box<dyn crate::traduction::Client> + Send + Sync>;

/// Service des scripts, partageable entre les commandes et les fils (clonage bon marché).
#[derive(Clone)]
pub struct Scripts(Arc<Interne>);

impl Scripts {
    pub fn nouveau(config: ConfigScripts, biblio: Biblio, edition: Edition, lecteur: Lecteur, sortie: Sortie) -> Self {
        // Lecture tolérante : un fichier de réglages illisible donne des réglages vides (il
        // n'est réécrit qu'à un changement, et alors l'erreur de lecture est signalée).
        let r = reglages::lire(&config.data).map(|r| r.scripts).unwrap_or_default();
        let encadrement = config.encadrement.clone();
        let reglages = Arc::new(Reglages { data: config.data.clone(), r: Mutex::new(r), encadrement });
        let s = Scripts(Arc::new(Interne {
            config,
            applicateur: Applicateur { biblio, edition, lecteur },
            sortie,
            ouvreur: Arc::new(hote::ouvrir_url),
            presse_papiers: Arc::new(hote::copier_texte),
            reglages,
            etat: Mutex::default(),
            fermeture: Arc::default(),
            applications: Arc::default(),
            compteur: AtomicU64::new(0),
            fabrique_traduction: None,
        }));
        s.recharger_dossier();
        s
    }

    /// Remplace l'ouverture d'adresses et le presse-papiers (tests).
    pub fn avec_systeme(self, ouvreur: Ouvreur, presse_papiers: Ouvreur) -> Self {
        let Ok(mut i) = Arc::try_unwrap(self.0) else { panic!("Scripts déjà partagé") };
        i.ouvreur = ouvreur;
        i.presse_papiers = presse_papiers;
        Scripts(Arc::new(i))
    }

    /// Remplace le service de traduction par `f` (tests) ; l'option reste à activer dans les réglages.
    #[cfg(test)]
    pub fn avec_traduction(self, f: FabriqueClient) -> Self {
        let Ok(mut i) = Arc::try_unwrap(self.0) else { panic!("Scripts déjà partagé") };
        i.fabrique_traduction = Some(f);
        Scripts(Arc::new(i))
    }

    /// Traducteur de l'exécution d'après les réglages **du moment** (relus à chaque exécution :
    /// l'option agit sans redémarrage). `None` : option désactivée (aucun appel réseau).
    /// `Some(Err)` : option activée mais service inutilisable (pas de clé) : chaque texte le signale.
    fn traduction_pour(&self, arret: &Arc<AtomicBool>) -> Option<Result<Arc<crate::traduction::Traduction>, String>> {
        use crate::traduction::Traduction;
        let r = self.reglages_traduction().ok()?;
        if !r.actif.unwrap_or(false) {
            return None;
        }
        if let Some(f) = &self.0.fabrique_traduction {
            return Some(Ok(Arc::new(Traduction::new(f(), arret.clone()))));
        }
        #[cfg(any(test, feature = "reseau"))]
        {
            let essai = self.encadrement().and_then(|e| e.service_traduction());
            let c = crate::traduction::client_a(r.service.unwrap_or_default(), r.cle(), essai.as_deref());
            Some(c.map(|c| {
                let t = Traduction::new(c, arret.clone());
                Arc::new(if self.encadrement().is_some() { t.a_arret_immediat() } else { t })
            }))
        }
        #[cfg(not(any(test, feature = "reseau")))]
        None
    }

    // ───────────── Réglages de la traduction ─────────────

    /// Réglages de la traduction, clés en clair (serveur web : déchiffrées ; illisibles, donc absentes, si sa clé a changé).
    fn reglages_traduction(&self) -> Result<ReglagesTraduction, String> {
        let mut r = reglages::lire(&self.0.config.data)?.traduction;
        if let Some(e) = self.encadrement() {
            let cle = |nom: &str| {
                let clair = e.dechiffrer(SCRIPT_TRADUCTION, nom, r.cles_chiffrees.get(nom)?);
                Some(clair).filter(|c| !c.is_empty())
            };
            (r.cle_deepl, r.cle_google) = (cle("deepl"), cle("google"));
        }
        Ok(r)
    }

    /// `lire_reglages_traduction` : jamais de clé.
    pub fn traduction_lire(&self) -> Result<ReglagesTraductionComplets, String> {
        Ok((&self.reglages_traduction()?).into())
    }

    /// `enregistrer_reglages_traduction`. Clé : `None` inchangée, vide effacée.
    pub fn traduction_enregistrer(&self, mut m: ReglagesTraduction) -> Result<ReglagesTraductionComplets, String> {
        let data = &self.0.config.data;
        let Some(e) = self.encadrement() else { return reglages::enregistrer_reglages_traduction(data, m) };
        let mut neuves = Vec::new();
        for (nom, cle) in [("deepl", m.cle_deepl.take()), ("google", m.cle_google.take())] {
            let Some(cle) = cle else { continue };
            let cle = cle.trim();
            // Elle part dans un en-tête HTTP ; un copier-coller raté se voit tout de suite.
            if cle.len() > 200 || !cle.chars().all(|c| c.is_ascii_graphic()) {
                return Err(format!("{CLE_INVALIDE}copier la clé seule, sans espace ni retour à la ligne."));
            }
            let chiffree = if cle.is_empty() {
                None
            } else {
                Some(e.chiffrer(SCRIPT_TRADUCTION, nom, cle).map_err(|m| format!("clé non enregistrée : {m}"))?)
            };
            neuves.push((nom, chiffree));
        }
        reglages::modifier(data, |r| {
            r.traduction.fusionner(m);
            for (nom, chiffree) in neuves {
                match chiffree {
                    Some(c) => r.traduction.cles_chiffrees.insert(nom.into(), c),
                    None => r.traduction.cles_chiffrees.remove(nom),
                };
            }
        })?;
        self.traduction_lire()
    }

    /// `tester_traduction` : une phrase d'essai, avec le service et la clé enregistrés.
    pub fn traduction_tester(&self) -> Result<String, String> {
        let r = self.reglages_traduction()?;
        let essai = self.encadrement().and_then(|e| e.service_traduction());
        let service: Service = r.service.unwrap_or_default();
        crate::traduction::tester(crate::traduction::client_a(service, r.cle(), essai.as_deref())?)
    }

    fn etat(&self) -> MutexGuard<'_, Etat> {
        verrou(&self.0.etat)
    }

    fn emettre(&self, e: EvenementScript) {
        (self.0.sortie)(e);
    }

    fn systeme(&self, run_id: &str, texte: String) {
        self.emettre(EvenementScript::Journal { run_id: run_id.to_string(), genre: "systeme", texte });
    }

    fn journal_auto(&self, script: &str, hook: Hook, ligne: String) {
        let stamp = chrono::Local::now().format("%H:%M:%S");
        self.emettre(EvenementScript::Auto {
            script: script.to_string(),
            hook: hook.name().to_string(),
            ligne: format!("{stamp} {ligne}"),
        });
    }

    fn python(&self) -> Result<PathBuf, String> {
        if let Some(p) = &self.0.config.python {
            return Ok(p.clone());
        }
        scripting::find_python(Some(&self.0.config.dossier_exe)).map_err(|e| match e {
            scripting::ScriptError::PythonNotFound(p) => format!(
                "Python embarqué introuvable : dossier python\\ à côté de ComicRust-Tauri.exe (cherché dans {p}). \
                 Réinstalle ComicRust (le zip contient ce dossier) ou indique un interpréteur dans la variable \
                 d'environnement COMICRUST_PYTHON."
            ),
            autre => autre.to_string(),
        })
    }

    fn options(&self, hook: Hook, python: PathBuf) -> RunOptions {
        RunOptions {
            python: Some(python),
            scripts_dir: Some(self.0.config.dossier.clone()),
            // `data\python\` : rien n'est écrit hors du dossier portable.
            module_dir: Some(self.0.config.data.join("python")),
            ..RunOptions::for_hook(hook)
        }
    }

    fn encadrement(&self) -> Option<&dyn Encadrement> {
        self.0.config.encadrement.as_deref()
    }

    /// Pourquoi les **fichiers** des livres ne peuvent pas être modifiés.
    pub fn motif_fichiers(&self) -> Option<String> {
        self.motif_lecture_seule().or_else(|| self.encadrement().and_then(|e| e.motif_fichiers()))
    }

    fn dossier_renommages(&self) -> PathBuf {
        self.0.config.data.join("renommages")
    }

    /// Pourquoi rien ne peut être appliqué. Serveur web : seulement pour les fiches, les fichiers ont leur propre motif.
    pub fn motif_lecture_seule(&self) -> Option<String> {
        if self.encadrement().is_some() {
            return apercu::motif_fiches(&self.0.applicateur.edition, &self.0.applicateur.biblio);
        }
        apercu::motif_lecture_seule(&self.0.applicateur.edition, &self.0.applicateur.biblio)
    }

    fn nouvel_id(&self) -> String {
        format!("s{}", self.0.compteur.fetch_add(1, Ordering::SeqCst) + 1)
    }

    // ───────────── Découverte et état ─────────────

    /// Serveur web : plusieurs dossiers, aucun n'est créé (montés en lecture seule, facultatifs).
    fn recharger_encadres(&self, e: &dyn Encadrement) {
        // Lue d'abord : un changement pendant la lecture la fera recommencer.
        let generation = e.generation();
        let dossiers = e.dossiers();
        let (mut entrees, mut avertissements) = (Vec::<ScriptEntry>::new(), Vec::new());
        for d in &dossiers {
            let (trouvees, a) = discover_with_warnings(&d.chemin);
            avertissements.extend(a);
            for mut x in trouvees {
                x.rel_path = format!("{}{}", d.prefixe, x.rel_path);
                match entrees.iter().find(|y| y.id() == x.id()) {
                    Some(premier) => avertissements.push(DiscoveryWarning {
                        file: x.file.clone(),
                        line: x.line,
                        message: format!(
                            "« {} » ignoré : identifiant « {} » déjà pris par {} (changer #@Key)",
                            x.name,
                            x.id(),
                            premier.rel_path
                        ),
                    }),
                    None => entrees.push(x),
                }
            }
        }
        // Pas d'automatisme : ni leurs points d'entrée, ni leurs réglages s'ils n'ont rien d'autre.
        entrees.retain(|x| !x.hooks.iter().all(|h| h.is_automatic()));
        let utiles: BTreeSet<String> =
            entrees.iter().filter(|x| !x.has_hook(Hook::ConfigScript)).map(|x| x.rel_path.clone()).collect();
        entrees.retain(|x| utiles.contains(&x.rel_path));
        let mut g = self.etat();
        g.entrees = entrees;
        g.avertissements = avertissements;
        g.dossiers = dossiers;
        g.generation = generation;
    }

    /// Serveur web : relit la liste si les scripts fournis ont changé depuis (mise à jour par un autre compte).
    fn synchroniser(&self) {
        if let Some(e) = self.encadrement() {
            if e.generation() != self.etat().generation {
                self.recharger_encadres(e);
            }
        }
    }

    fn recharger_dossier(&self) {
        if let Some(e) = self.encadrement() {
            return self.recharger_encadres(e);
        }
        let dossier = &self.0.config.dossier;
        if dossier.as_os_str().is_empty() {
            return;
        }
        let erreur = std::fs::create_dir_all(dossier)
            .err()
            .map(|e| format!("Dossier des scripts impossible à créer ({}) : {e}", dossier.display()));
        let (entrees, avertissements) = discover_with_warnings(dossier);
        let mut g = self.etat();
        g.entrees = entrees;
        g.avertissements = avertissements;
        g.erreur_dossier = erreur;
    }

    /// État des scripts (`scripts_lister`).
    pub fn lister(&self) -> EtatScripts {
        if let Some(e) = self.encadrement() {
            e.controler();
            self.synchroniser();
        }
        let python = match self.python() {
            Ok(p) => InfoPython { chemin: Some(p.display().to_string()), erreur: None },
            Err(e) => InfoPython { chemin: None, erreur: Some(e) },
        };
        let r = verrou(&self.0.reglages.r).clone();
        let motif = self.motif_lecture_seule();
        // Copie sous le verrou, images lues et encodées après : une lecture de fichier ne
        // bloque pas les autres commandes (réponses aux questions d'un script…).
        let (entrees, dossiers, erreur_dossier, avert, en_cours) = {
            let g = self.etat();
            (
                g.entrees.clone(),
                g.dossiers.clone(),
                g.erreur_dossier.clone(),
                g.avertissements.clone(),
                g.interactif.as_ref().filter(|x| x.occupee()).map(|x| x.run_id.clone()),
            )
        };
        let dossier = &self.0.config.dossier;
        let encadrement = self.encadrement();
        let motif_fichiers = encadrement.and_then(|_| self.motif_fichiers());
        let scripts = entrees
            .iter()
            .map(|e| InfoScript {
                id: e.id(),
                nom: e.name.clone(),
                groupe: groupe_de(&entrees, e),
                menu: e.menu.clone().unwrap_or_else(|| e.name.clone()),
                description: e.description.clone(),
                auteur: None,
                hooks: e.hooks.iter().map(|h| h.name()).collect(),
                fichier: e.rel_path.clone(),
                actif: est_actif(&r, e),
                image: e.image.as_deref().and_then(image_menu),
                reglages: entrees
                    .iter()
                    .find(|c| c.has_hook(Hook::ConfigScript) && c.settings_key() == e.settings_key())
                    .map(ScriptEntry::id),
                origine: dossiers.iter().find(|d| e.file.starts_with(&d.chemin)).map(|d| d.origine),
                modifie_fichiers: encadrement.is_some_and(|x| x.modifie_fichiers(&e.id())),
            })
            .collect();
        let mut avertissements: Vec<String> =
            erreur_dossier.into_iter().chain(encadrement.and_then(|e| e.avis())).collect();
        avertissements.extend(avert.iter().map(|w| {
            let connu = dossiers.iter().find_map(|d| Some((d.prefixe, w.file.strip_prefix(&d.chemin).ok()?)));
            let (prefixe, f) = connu.unwrap_or(("", w.file.strip_prefix(dossier).unwrap_or(&w.file)));
            let f = format!("{prefixe}{}", f.display());
            if w.line > 0 {
                format!("{f}:{} : {}", w.line, w.message)
            } else {
                format!("{f} : {}", w.message)
            }
        }));
        EtatScripts {
            python,
            scripts,
            avertissements,
            auto: r.auto.unwrap_or(false) && encadrement.is_none(),
            ecriture_fichiers: encadrement.map(|_| motif_fichiers.is_none()),
            motif_fichiers,
            ecriture_autorisee: motif.is_none(),
            motif_lecture_seule: motif,
            dossier: dossier.display().to_string(),
            execution_en_cours: en_cours,
        }
    }

    /// Relit le dossier des scripts (`scripts_recharger`).
    pub fn recharger(&self) -> EtatScripts {
        if let Some(e) = self.encadrement() {
            e.controler();
        }
        self.recharger_dossier();
        self.lister()
    }

    /// Active / désactive un point d'entrée (`scripts_activer`).
    pub fn activer(&self, id: &str, actif: bool) -> Result<EtatScripts, String> {
        let entree = self.entree(id)?;
        let id = entree.id();
        self.0.reglages.modifier(|r| {
            if actif {
                r.desactives.remove(&id);
                if !entree.enabled_by_default {
                    r.actives.insert(id.clone());
                }
            } else {
                r.actives.remove(&id);
                r.desactives.insert(id.clone());
            }
        })?;
        Ok(self.lister())
    }

    /// Automatismes activés ou non (`scripts_auto`) ; coupés : ceux en cours sont arrêtés.
    pub fn regler_auto(&self, actif: bool) -> Result<EtatScripts, String> {
        self.0.reglages.modifier(|r| r.auto = Some(actif))?;
        if !actif {
            let mut g = self.etat();
            g.file.vider();
            for a in &g.autos {
                a.arreter();
            }
        }
        Ok(self.lister())
    }

    fn entree(&self, id: &str) -> Result<ScriptEntry, String> {
        self.synchroniser();
        self.etat()
            .entrees
            .iter()
            .find(|e| e.id() == id)
            .cloned()
            .ok_or_else(|| format!("script inconnu : {id} (recharge la liste des scripts)"))
    }

    fn execution(&self, run_id: &str) -> Result<Arc<Execution>, String> {
        let g = self.etat();
        g.execs
            .iter()
            .chain(g.autos.iter())
            .find(|x| x.run_id == run_id)
            .cloned()
            .ok_or_else(|| format!("exécution inconnue : {run_id}"))
    }

    // ───────────── Réglages des scripts ─────────────

    /// Réglages enregistrés du script `id` ; valeur secrète définie : [`SECRET_MASQUE`].
    pub fn reglages_lire(&self, id: &str) -> Result<Map<String, Value>, String> {
        let entree = self.entree(id)?;
        Ok(masquer(&self.0.reglages.lire(&entree.settings_key())))
    }

    /// Fusionne `valeurs` dans les réglages du script `id` (une valeur secrète laissée à
    /// [`SECRET_MASQUE`] reste inchangée) ; renvoie les réglages masqués.
    pub fn reglages_ecrire(&self, id: &str, valeurs: &Map<String, Value>) -> Result<Map<String, Value>, String> {
        let cle = self.entree(id)?.settings_key();
        let mut s = self.0.reglages.lire(&cle);
        for (k, v) in valeurs {
            if k == CLE_SECRETS || (s.secret.contains(k) && v.as_str() == Some(SECRET_MASQUE)) {
                continue;
            }
            s.values.insert(k.clone(), v.clone());
        }
        self.0.reglages.ecrire(&cle, &s)?;
        Ok(masquer(&s))
    }

    // ───────────── Exécution interactive ─────────────

    /// Refus si un script interactif tourne (ou applique ses modifications).
    fn verifier_libre(&self) -> Result<(), String> {
        if self.0.fermeture.load(Ordering::SeqCst) {
            return Err("ComicRust se ferme : scripts indisponibles".into());
        }
        if self.etat().interactif.as_ref().is_some_and(|x| x.occupee()) {
            return Err(
                "Un script est déjà en cours : attends sa fin (ou arrête-le) avant d'en lancer un autre.".into()
            );
        }
        Ok(())
    }

    /// Lance le script `id` depuis un menu (`script_lancer`) : `Books` (sélection), `Library`
    /// (toute la bibliothèque si `ids` est vide) ou `ConfigScript`. Rend l'identifiant de
    /// l'exécution.
    pub fn lancer(&self, id: &str, hook: &str, ids: Vec<String>) -> Result<String, String> {
        let hook = Hook::parse(hook).ok_or_else(|| format!("hook inconnu : {hook}"))?;
        if !matches!(hook, Hook::Books | Hook::Library | Hook::ConfigScript) {
            return Err(format!("le hook {} ne se lance pas depuis un menu", hook.name()));
        }
        let entree = self.entree(id)?;
        if !entree.has_hook(hook) {
            return Err(format!("« {} » n'a pas le hook {}", entree.name, hook.name()));
        }
        if hook != Hook::ConfigScript && !est_actif(&verrou(&self.0.reglages.r), &entree) {
            return Err(format!("« {} » est désactivé (Gérer les scripts)", entree.name));
        }
        self.verifier_libre()?;
        if self.encadrement().is_some_and(|e| e.modifie_fichiers(&entree.id())) {
            // Refus expliqué avant tout travail.
            if let Some(m) = self.motif_fichiers() {
                return Err(format!("{REFUS_FICHIERS}{m}"));
            }
        }
        let db = match self.0.applicateur.biblio.base() {
            Ok(db) => db,
            Err(_) if hook == Hook::ConfigScript => Arc::new(ComicDatabase::default()),
            Err(e) => return Err(e),
        };
        let ids =
            if hook == Hook::Library && ids.is_empty() { db.books.iter().map(|b| b.id.clone()).collect() } else { ids };
        if hook == Hook::Books && ids.is_empty() {
            return Err("aucun livre sélectionné".into());
        }
        self.demarrer_interactif(entree, hook, ids, db, None)
    }

    /// Hook Editor de la fenêtre Infos (`script_hook_editeur`) : le script voit la fiche avec
    /// les champs saisis (`champs`, nom ComicRack → texte) ; les champs proposés reviennent dans
    /// `script:fin.champs` (rien n'est enregistré).
    pub fn hook_editeur(&self, id: &str, livre_id: &str, champs: &Map<String, Value>) -> Result<String, String> {
        let entree = self.entree(id)?;
        if !entree.has_hook(Hook::Editor) {
            return Err(format!("« {} » n'a pas le hook Editor", entree.name));
        }
        self.verifier_libre()?;
        let db = self.0.applicateur.biblio.base()?;
        let mut livre = db.get(livre_id).cloned().ok_or_else(|| format!("livre introuvable : {livre_id}"))?;
        for (nom, v) in champs {
            let v = match v {
                Value::String(s) if s.trim().is_empty() => Value::Null,
                autre => autre.clone(),
            };
            // Valeur refusée : la fiche garde l'ancienne (la fenêtre la signalera à l'enregistrement).
            let e = scripting::field_edit(&livre.id, nom, &v);
            let _ = comicrust_core::edit::apply_to_book(&mut livre, &e);
        }
        let ids = vec![livre.id.clone()];
        self.demarrer_interactif(entree, Hook::Editor, ids, db, Some(livre))
    }

    fn hote(&self, x: &Execution, db: Arc<ComicDatabase>, direct: Option<EnDirect>) -> HoteTauri {
        let mut fraiches = HashMap::new();
        if let Some(l) = &x.editeur {
            fraiches.insert(l.id.to_ascii_lowercase(), l.clone());
        }
        HoteTauri {
            run_id: x.run_id.clone(),
            nom: x.entree.name.clone(),
            db,
            fraiches: Mutex::new(fraiches),
            sortie: self.0.sortie.clone(),
            stop: x.stop.clone(),
            attentes: x.attentes.clone(),
            traduction: self.traduction_pour(&x.stop),
            reglages: self.0.reglages.clone(),
            renommages: Some(self.dossier_renommages()),
            lecture_seule: self.motif_fichiers(),
            distant: self.encadrement().is_some(),
            attente_max: self.encadrement().map(|e| e.attente_reponse()),
            ouvreur: self.0.ouvreur.clone(),
            presse_papiers: self.0.presse_papiers.clone(),
            auto: direct.is_some().then(|| (x.entree.name.clone(), x.hook.name().to_string())),
            direct,
        }
    }

    fn nouvelle_execution(&self, entree: ScriptEntry, hook: Hook, editeur: Option<LibraryBook>) -> Arc<Execution> {
        Arc::new(Execution {
            run_id: self.nouvel_id(),
            entree,
            hook,
            stop: Arc::default(),
            attentes: Arc::default(),
            handle: Mutex::new(None),
            resultat: Mutex::new(None),
            apercu: Mutex::new(None),
            stop_application: Arc::default(),
            en_application: AtomicBool::new(false),
            dossiers_proposes: Mutex::new(Vec::new()),
            editeur,
            place: Mutex::new(None),
            fichiers_avant: Mutex::new(Vec::new()),
            provisoires: Mutex::default(),
        })
    }

    fn demarrer_interactif(
        &self,
        entree: ScriptEntry,
        hook: Hook,
        ids: Vec<String>,
        db: Arc<ComicDatabase>,
        editeur: Option<LibraryBook>,
    ) -> Result<String, String> {
        let python = self.python()?;
        let ecriture = self.encadrement().is_some() && self.motif_fichiers().is_none();
        let lancement = self.encadrement().map(|e| e.lancer(&entree, ecriture)).transpose()?;
        let x = self.nouvelle_execution(entree, hook, editeur);
        {
            // Réservé sous le verrou : deux lancements simultanés ne passent pas tous les deux.
            let mut g = self.etat();
            if g.interactif.as_ref().is_some_and(|y| y.occupee()) {
                return Err("Un script est déjà en cours : attends sa fin avant d'en lancer un autre.".into());
            }
            g.interactif = Some(x.clone());
            g.execs.push(x.clone());
            let mut trop = g.execs.len().saturating_sub(EXECUTIONS_GARDEES);
            g.execs.retain(|y| {
                if trop > 0 && !y.occupee() {
                    trop -= 1;
                    false
                } else {
                    true
                }
            });
        }
        let mut contexte = RunContext::new(hook, ids);
        contexte.interactive = true;
        contexte.live = false;
        let n = contexte.book_ids.len();
        self.systeme(
            &x.run_id,
            format!(
                "{} — « {} » ({}, {} livre(s))",
                crate::hote::signature("ComicRust-Tauri"),
                x.entree.name,
                hook.name(),
                n
            ),
        );
        if ecriture && matches!(hook, Hook::Books) && contexte.book_ids.len() <= FICHIERS_SUIVIS {
            *verrou(&x.fichiers_avant) = contexte
                .book_ids
                .iter()
                .filter_map(|id| {
                    let f = PathBuf::from(db.get(id)?.file.as_deref().filter(|f| !f.is_empty())?);
                    let e = empreinte(&f);
                    Some((id.clone(), f, e))
                })
                .collect();
        }
        let hote = Arc::new(self.hote(&x, db, None));
        let mut options = self.options(hook, python);
        if let Some(l) = lancement {
            options.lib_dirs = l.lib_dirs;
            options.scripts_dir = None;
            options.module_dir = Some(l.module_dir);
            options.timeout = Some(l.delai);
            options.lanceur = Some(l.lanceur);
            *verrou(&x.place) = Some(l.place);
            *verrou(&x.provisoires) = l.provisoires;
        }
        let handle = ScriptRunner::new(options).start(&x.entree, contexte, hote);
        *verrou(&x.handle) = Some(handle);
        // Fermeture (ou droits retirés) pendant la mise en route : ce lancement ne lui échappe pas.
        if self.0.fermeture.load(Ordering::SeqCst) {
            x.arreter();
        }
        let me = self.clone();
        let x2 = x.clone();
        let lance =
            std::thread::Builder::new().name("comicrust-script-attente".into()).spawn(move || me.attendre_fin(&x2));
        if let Err(e) = lance {
            // Sans fil d'attente, l'exécution ne finirait jamais : arrêtée et oubliée (le créneau
            // interactif est libéré).
            x.arreter();
            let mut g = self.etat();
            if g.interactif.as_ref().is_some_and(|y| Arc::ptr_eq(y, &x)) {
                g.interactif = None;
            }
            g.execs.retain(|y| !Arc::ptr_eq(y, &x));
            return Err(format!("fil d'attente du script impossible : {e}"));
        }
        Ok(x.run_id.clone())
    }

    /// Attend la fin du script (fil dédié), calcule l'aperçu, puis émet `script:fin`.
    fn attendre_fin(&self, x: &Execution) -> RunResult {
        let r = loop {
            if let Some(r) = verrou(&x.handle).as_mut().and_then(|h| h.poll().cloned()) {
                break r;
            }
            // Arrêt décidé ailleurs que par `arreter` (question restée sans réponse).
            if x.stop.load(Ordering::SeqCst) {
                if let Some(h) = verrou(&x.handle).as_ref() {
                    h.cancel();
                }
            }
            std::thread::sleep(Duration::from_millis(40));
        };
        x.attentes.vider();
        verrou(&x.place).take();
        self.relire_fichiers(x);
        if self.etat().autos.iter().any(|y| std::ptr::eq(y.as_ref(), x)) {
            // Automatisme : bilan dans `scripts:auto` (fil de l'automatisme), pas de `script:fin`.
            *verrou(&x.resultat) = Some(r.clone());
            return r;
        }
        let (etat, erreur) = match r.state {
            RunState::Finished => ("termine", None),
            RunState::Cancelled => ("annule", None),
            RunState::Failed => ("erreur", Some(r.failure.as_ref().map(|f| f.to_string()).unwrap_or_default())),
            RunState::TimedOut => ("erreur", Some("délai maximum dépassé".to_string())),
        };
        let mut champs = None;
        if let Some(livre) = &x.editeur {
            let (c, problemes) = hote::champs_editeur(livre, &r.changes);
            for p in problemes {
                self.systeme(&x.run_id, p);
            }
            champs = Some(c);
        } else if !r.changes.is_empty() {
            // Fiches actuelles (une modification faite pendant l'exécution est prise en compte).
            let db = self.0.applicateur.biblio.base().unwrap_or_default();
            let regles = self.encadrement().map(|e| apercu::Regles { encadrement: e, motif: self.motif_fichiers() });
            *verrou(&x.apercu) = Some(ApercuCalcule::construire_avec(&r.changes, &db, regles.as_ref()));
        }
        if !r.rejected.is_empty() {
            self.systeme(&x.run_id, format!("{} modification(s) refusée(s) par ComicRust", r.rejected.len()));
        }
        let nb_modifs = r.changes.len();
        *verrou(&x.resultat) = Some(r.clone());
        {
            let mut g = self.etat();
            if g.interactif.as_ref().is_some_and(|y| std::ptr::eq(y.as_ref(), x) && !y.occupee()) {
                g.interactif = None;
            }
        }
        self.systeme(&x.run_id, format!("Script {etat} ({nb_modifs} modification(s) demandée(s))"));
        self.emettre(EvenementScript::Fin { run_id: x.run_id.clone(), etat, erreur, nb_modifs, champs });
        r
    }

    /// Serveur web : le script a pu réécrire lui-même des fichiers de livres (conversion en WebP) ; leurs fiches
    /// reprennent la nouvelle taille et la nouvelle date.
    fn relire_fichiers(&self, x: &Execution) {
        let avant = std::mem::take(&mut *verrou(&x.fichiers_avant));
        let prefixe = std::mem::take(&mut *verrou(&x.provisoires));
        if let Some(e) = self.encadrement() {
            let dossiers: BTreeSet<&Path> = avant.iter().filter_map(|(_, f, _)| f.parent()).collect();
            let n: usize = dossiers.into_iter().map(|d| e.retirer_provisoires(d, &prefixe)).sum();
            if n > 0 {
                self.systeme(&x.run_id, format!("Fichiers provisoires du script supprimés : {n}"));
            }
        }
        let changes: Vec<String> =
            avant.into_iter().filter(|(_, f, e)| f.is_file() && empreinte(f) != *e).map(|(id, ..)| id).collect();
        if changes.is_empty() {
            return;
        }
        let (modifies, erreurs) = self.0.applicateur.relire_fichiers(&changes);
        self.systeme(
            &x.run_id,
            format!("Fichiers réécrits par le script : {}, fiches mises à jour : {}", changes.len(), modifies.len()),
        );
        for e in erreurs {
            self.systeme(&x.run_id, format!("Fiche non mise à jour : {e}"));
        }
        if !modifies.is_empty() {
            self.emettre(EvenementScript::BibliothequeModifiee { ids: modifies });
        }
    }

    /// Réponse du front à une question (`script_repondre`).
    pub fn repondre(&self, run_id: &str, req_id: u64, valeur: Value) -> Result<(), String> {
        self.execution(run_id)?.attentes.repondre(req_id, valeur)
    }

    /// Vignettes attendues d'une liste de choix (`script_vignettes_voulues`).
    pub fn vignettes_voulues(&self, run_id: &str, req_id: u64, rangs: &[usize]) -> Result<(), String> {
        self.execution(run_id)?.attentes.vignettes_voulues(req_id, rangs)
    }

    /// Arrêt (`script_arreter`) : annulation polie, arrêt forcé du processus après 3 s (délai de
    /// grâce du cœur) ; une application en cours s'arrête entre deux livres.
    pub fn arreter(&self, run_id: &str) -> Result<(), String> {
        let x = self.execution(run_id)?;
        let en_application = x.en_application.load(Ordering::SeqCst);
        if en_application {
            self.systeme(run_id, "Arrêt demandé : l'application s'arrête après le livre en cours…".into());
        } else if x.occupee() {
            self.systeme(run_id, "Arrêt demandé…".into());
        }
        x.arreter();
        if en_application {
            // Écriture des ComicInfo.xml en cours : l'édition s'arrête elle aussi entre deux livres.
            self.0.applicateur.edition.annuler();
        }
        Ok(())
    }

    /// Aperçu des modifications d'une exécution terminée (`script_apercu`).
    pub fn apercu(&self, run_id: &str) -> Result<Apercu, String> {
        let x = self.execution(run_id)?;
        if !x.terminee() {
            return Err("script en cours : l'aperçu vient à sa fin".into());
        }
        let motif = self.motif_lecture_seule();
        let a = verrou(&x.apercu).as_ref().map(|a| a.pour_le_front(motif.clone()));
        Ok(a.unwrap_or_else(|| Apercu { lecture_seule: motif.is_some(), motif, ..Default::default() }))
    }

    /// Applique les lignes `cles` de l'aperçu (`script_appliquer`) ; refusé en lecture seule.
    pub fn appliquer(&self, run_id: &str, cles: &[String]) -> Result<Bilan, String> {
        let x = self.execution(run_id)?;
        if !x.terminee() {
            return Err("script en cours : attends sa fin avant d'appliquer".into());
        }
        if self.0.fermeture.load(Ordering::SeqCst) {
            return Err("ComicRust se ferme : modifications non appliquées".into());
        }
        if let Some(m) = self.motif_lecture_seule() {
            return Err(m);
        }
        {
            // Le créneau interactif est repris jusqu'au bilan : pas d'autre script pendant
            // l'application (`executionEnCours` vaut ce runId, `script_lancer` est refusé).
            let mut g = self.etat();
            if g.interactif.as_ref().is_some_and(|y| !Arc::ptr_eq(y, &x) && y.occupee()) {
                return Err("Un autre script est en cours : attends sa fin avant d'appliquer.".into());
            }
            if x.en_application.swap(true, Ordering::SeqCst) {
                return Err("application déjà en cours".into());
            }
            g.interactif = Some(x.clone());
        }
        // Un arrêt antérieur (script arrêté avant sa fin) ne vaut pas pour cette application ;
        // remis à zéro AVANT d'être compté, pour qu'un arrêt de la fermeture ne soit jamais effacé.
        x.stop_application.store(false, Ordering::SeqCst);
        let compte = Decompte::compter(&self.0.applications);
        let fin = Fin(self, &x);
        // Comptée avant de regarder la fermeture : soit `fermer` voit cette application (et
        // attend la fin du livre en cours), soit elle voit la fermeture (et n'applique rien).
        if self.0.fermeture.load(Ordering::SeqCst) {
            return Err("ComicRust se ferme : modifications non appliquées".into());
        }
        // Réservée avant d'établir le plan : la fiche comparée à l'aperçu est celle qui sera écrite.
        let garde =
            self.0.applicateur.biblio.prendre_edition().map_err(|e| format!("Modifications non appliquées : {e}"))?;
        let plan = {
            let a = verrou(&x.apercu);
            let Some(a) = a.as_ref() else { return Err("rien à appliquer".into()) };
            let base = self.0.applicateur.biblio.base()?;
            a.plan_avec(cles, &base, self.encadrement().is_some())
        };
        let run_id = x.run_id.clone();
        let progression = |t: String| {
            self.emettre(EvenementScript::Progression {
                run_id: run_id.clone(),
                fraction: None,
                texte: Some(t),
                detail: None,
                image: None,
            })
        };
        // Compteurs des lignes avant l'écriture (historique : « Annuler la dernière action »).
        let pre = {
            let biblio = &self.0.applicateur.biblio;
            let mut ids: Vec<String> = plan.edits.iter().map(|e| e.book_id.clone()).collect();
            ids.extend(plan.renames.iter().map(|(b, _)| b.id.clone()));
            biblio.compteurs_fiches(&self.0.applicateur.edition.cible(), &ids).unwrap_or_default()
        };
        let motif = self.motif_fichiers();
        let regles = self.encadrement().map(|e| apercu::Regles { encadrement: e, motif });
        let r = self.0.applicateur.appliquer_avec(garde, &plan, &x.stop_application, &progression, regles.as_ref());
        let biblio = &self.0.applicateur.biblio;
        // Historique : « Appliquer le script <nom> » (fiches modifiées et fichiers renommés).
        biblio.empiler_script(&x.entree.name, &r, &pre);
        let bilan = r.bilan(|id| biblio.livre(id).map(|b| b.caption()).unwrap_or_else(|| id.to_string()));
        // Bilan des renommages faits, relu par le script (`comicrust.applied_renames()`).
        let faits = r.renommages_faits();
        let a_renomme = !faits.is_empty();
        if a_renomme {
            match AppliedRenames::new(&x.entree, faits).save(&self.dossier_renommages()) {
                Ok(f) => self.systeme(&run_id, format!("Bilan des renommages appliqués : {}", f.display())),
                Err(e) => self.systeme(&run_id, format!("Bilan des renommages appliqués non enregistré : {e}")),
            }
        }
        // Dossiers laissés vides par les renommages : candidats du script, revérifiés ici ; la
        // suppression elle-même attend la confirmation (`script_dossiers_vides`).
        let mut bilan = bilan;
        let candidats = verrou(&x.resultat).as_ref().map(|r| r.empty_dir_candidates.clone()).unwrap_or_default();
        if !candidats.is_empty() && a_renomme {
            let vides = self.supprimables(dossiers_vides::verifier(&candidats));
            if vides.is_empty() {
                self.systeme(&run_id, "Dossiers vides : aucun des dossiers proposés n'est vide.".into());
            } else {
                bilan.dossiers_vides = vides.iter().map(|d| d.display().to_string()).collect();
                self.systeme(&run_id, format!("Dossiers vides à supprimer, après confirmation : {}", vides.len()));
                *verrou(&x.dossiers_proposes) = vides;
            }
        }
        if !r.modifies.is_empty() {
            self.emettre(EvenementScript::BibliothequeModifiee { ids: r.modifies.clone() });
        }
        *verrou(&x.apercu) = None;
        self.systeme(&run_id, format!("Bilan : {}", bilan.resume));
        drop(fin);
        drop(compte);
        self.emettre(EvenementScript::Applique { run_id, bilan: bilan.clone() });
        Ok(bilan)
    }

    /// Serveur web : seulement les dossiers que les règles permettent de supprimer.
    fn supprimables(&self, mut dossiers: Vec<PathBuf>) -> Vec<PathBuf> {
        if let Some(e) = self.encadrement() {
            dossiers.retain(|d| e.dossier_supprimable(d));
        }
        dossiers
    }

    /// Réponse de l'utilisateur à la proposition de supprimer les dossiers laissés vides
    /// (`script_dossiers_vides`). `confirmer = false` : rien n'est supprimé. Sinon, uniquement
    /// des `rmdir` (jamais de suppression récursive ni de fichier), après une nouvelle
    /// vérification ; l'opération est journalisée (journal de l'exécution et fichier
    /// `renommages/dossiers-vides.log`). La proposition ne sert qu'une fois.
    pub fn dossiers_vides(&self, run_id: &str, confirmer: bool) -> Result<ResultatDossiersVides, String> {
        let x = self.execution(run_id)?;
        let proposes = std::mem::take(&mut *verrou(&x.dossiers_proposes));
        if proposes.is_empty() {
            return Err("aucun dossier vide en attente de confirmation".into());
        }
        let mut out = ResultatDossiersVides::default();
        let mut lignes = Vec::new();
        if confirmer {
            // Revérifié : un dossier qui a reçu un fichier depuis le bilan est gardé.
            let textes: Vec<String> = proposes.iter().map(|d| d.to_string_lossy().into_owned()).collect();
            let encore_vides = self.supprimables(dossiers_vides::verifier(&textes));
            for d in proposes.iter().filter(|d| !encore_vides.contains(d)) {
                out.gardes.push(format!("{} — dossier conservé : n'est plus vide", d.display()));
            }
            let r = dossiers_vides::supprimer(&encore_vides);
            for d in &r.supprimes {
                out.supprimes.push(d.display().to_string());
                lignes.push(format!("Dossier vide supprimé : {}", d.display()));
            }
            for (d, motif) in &r.gardes {
                out.gardes.push(format!("{} — {motif}", d.display()));
            }
        } else {
            for d in &proposes {
                out.gardes.push(format!("{} — conservé à la demande de l'utilisateur", d.display()));
            }
        }
        lignes.extend(out.gardes.iter().map(|g| format!("Dossier vide conservé : {g}")));
        for l in &lignes {
            self.systeme(run_id, l.clone());
        }
        self.ecrire_journal_dossiers(&x.entree.settings_key(), confirmer, &lignes);
        Ok(out)
    }

    /// Ajoute les lignes au journal des suppressions de dossiers vides (échec silencieux : le
    /// journal de l'exécution les contient déjà).
    fn ecrire_journal_dossiers(&self, script: &str, confirmer: bool, lignes: &[String]) {
        use std::io::Write;
        let dir = self.dossier_renommages();
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("dossiers-vides.log"))
        else {
            return;
        };
        let _ = writeln!(
            f,
            "{} — {script} — {}",
            chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
            if confirmer { "suppression confirmée" } else { "suppression refusée" }
        );
        for l in lignes {
            let _ = writeln!(f, "  {l}");
        }
    }

    // ───────────── Automatismes ─────────────

    /// Bibliothèque ouverte : automatismes `Startup` (une fois par session).
    pub fn bibliotheque_ouverte(&self) {
        let premiere = !std::mem::replace(&mut self.etat().startup_fait, true);
        if premiere {
            self.declencher(Hook::Startup, Vec::new());
        }
    }

    /// Met en file les automatismes actifs de `hook` (si les automatismes sont activés) et lance
    /// ceux qui peuvent partir.
    pub fn declencher(&self, hook: Hook, ids: Vec<String>) {
        // Serveur web : pas d'automatisme.
        if self.0.fermeture.load(Ordering::SeqCst) || !hook.is_automatic() || self.encadrement().is_some() {
            return;
        }
        let r = verrou(&self.0.reglages.r).clone();
        if !r.auto.unwrap_or(false) {
            return;
        }
        let mut ignores = Vec::new();
        {
            let mut g = self.etat();
            let taches: Vec<TacheAuto> = g
                .entrees
                .iter()
                .filter(|e| e.has_hook(hook) && est_actif(&r, e))
                .map(|e| TacheAuto { entree: e.clone(), hook, ids: ids.clone() })
                .collect();
            for t in taches {
                let nom = t.entree.name.clone();
                if !g.file.ajouter(t) {
                    ignores.push(nom);
                }
            }
        }
        for nom in ignores {
            self.journal_auto(
                &nom,
                hook,
                format!("« {nom} » ({}) ignoré : trop d'automatismes en attente", hook.name()),
            );
        }
        self.lancer_autos();
    }

    /// Lance les automatismes prêts. Chaque automatisme lancé est suivi par une [`GardeAuto`] :
    /// quel que soit le chemin (fin normale, fil impossible à créer, panique), son hook est
    /// libéré et l'exécution retirée de la liste attendue par la fermeture.
    fn lancer_autos(&self) {
        if self.0.fermeture.load(Ordering::SeqCst) {
            return;
        }
        let taches = self.etat().file.pretes();
        if taches.is_empty() {
            return;
        }
        // Une seule lecture de la base et de l'interpréteur : ce qui a été vérifié est ce qui sert.
        let pret = match self.motif_lecture_seule() {
            Some(m) => Err(format!("non lancé : lecture seule ({m})")),
            None => self
                .0
                .applicateur
                .biblio
                .base()
                .and_then(|db| self.python().map(|p| (db, p)))
                .map_err(|e| format!("non lancé : {e}")),
        };
        let (db, python) = match pret {
            Ok(x) => x,
            Err(m) => {
                let mut g = self.etat();
                for t in &taches {
                    g.file.terminee(t.hook);
                }
                g.file.vider();
                drop(g);
                for t in &taches {
                    self.journal_auto(&t.entree.name, t.hook, format!("« {} » ({}) {m}", t.entree.name, t.hook.name()));
                }
                return;
            }
        };
        for t in taches {
            let x = self.nouvelle_execution(t.entree.clone(), t.hook, None);
            self.etat().autos.push(x.clone());
            let garde = GardeAuto { s: self.clone(), x: x.clone() };
            let me = self.clone();
            let journal: Arc<dyn Fn(String) + Send + Sync> = {
                let (nom, hook) = (t.entree.name.clone(), t.hook);
                Arc::new(move |l| me.journal_auto(&nom, hook, l))
            };
            let direct = EnDirect {
                applicateur: self.0.applicateur.clone(),
                journal,
                applications: self.0.applications.clone(),
                fermeture: self.0.fermeture.clone(),
            };
            let hote = Arc::new(self.hote(&x, db.clone(), Some(direct)));
            let contexte = RunContext::new(t.hook, t.ids.clone());
            let n = if t.ids.is_empty() { String::new() } else { format!(" sur {} livre(s)", t.ids.len()) };
            self.journal_auto(&t.entree.name, t.hook, format!("« {} » ({}) lancé{n}", t.entree.name, t.hook.name()));
            let handle = ScriptRunner::new(self.options(t.hook, python.clone())).start(&t.entree, contexte, hote);
            *verrou(&x.handle) = Some(handle);
            let me = self.clone();
            let lance = std::thread::Builder::new().name("comicrust-automatisme".into()).spawn(move || {
                let r = me.attendre_fin(&garde.x);
                let x = &garde.x;
                let etat = match r.state {
                    RunState::Finished => "terminé".to_string(),
                    RunState::Cancelled => "arrêté".to_string(),
                    RunState::TimedOut => "arrêté (délai dépassé)".to_string(),
                    RunState::Failed => {
                        format!("en erreur : {}", r.failure.as_ref().map(|f| f.to_string()).unwrap_or_default())
                    }
                };
                me.journal_auto(&x.entree.name, x.hook, format!("« {} » ({}) {etat}", x.entree.name, x.hook.name()));
                // Hook libéré et exécution oubliée avant de lancer la suivante.
                drop(garde);
                me.lancer_autos();
            });
            if let Err(e) = lance {
                // La fermeture a été rendue (la garde est déjà libérée) : processus arrêté.
                x.arreter();
                self.journal_auto(
                    &t.entree.name,
                    t.hook,
                    format!("« {} » ({}) non suivi : fil impossible à créer ({e})", t.entree.name, t.hook.name()),
                );
            }
        }
    }

    /// Un script tourne (exécution du menu, application de ses modifications ou automatisme) :
    /// la mise à jour des scripts ([`crate::scripts_maj`]) attend qu'il ait fini.
    pub fn occupe(&self) -> bool {
        let g = self.etat();
        g.interactif.as_ref().is_some_and(|x| x.occupee()) || !g.autos.is_empty()
    }

    /// Automatismes en cours (lancés et pas encore finis) et hooks occupés (tests).
    pub fn automatismes_en_cours(&self) -> (usize, usize) {
        let g = self.etat();
        (g.autos.len(), g.file.en_cours.len())
    }

    // ───────────── Fermeture ─────────────

    /// Fermeture de l'application : annule tout (scripts, automatismes, applications du menu
    /// ou au fil de l'eau arrêtées entre deux livres, écriture des ComicInfo.xml) et attend au
    /// plus `delai` ; une application en cours n'est jamais coupée au milieu d'un livre (attente
    /// de la fin du livre en cours, [`ATTENTE_FERMETURE_APPLICATION`] au plus). Vrai si tout est
    /// arrêté.
    pub fn fermer(&self, delai: Duration) -> bool {
        self.fermer_borne(delai, ATTENTE_FERMETURE_APPLICATION)
    }

    /// Demande l'arrêt de tout sans attendre, et refuse tout nouveau lancement (sans retour). Rappelable.
    pub fn annuler_tout(&self) {
        self.demander_arret();
    }

    fn demander_arret(&self) -> Vec<Arc<Execution>> {
        self.0.fermeture.store(true, Ordering::SeqCst);
        let toutes: Vec<Arc<Execution>> = {
            let mut g = self.etat();
            g.file.vider();
            g.execs.iter().chain(g.autos.iter()).cloned().collect()
        };
        for x in &toutes {
            x.arreter();
        }
        // Toujours : une application (menu ou automatisme) peut commencer son écriture des
        // ComicInfo.xml à tout moment ; le relais `stop` → édition la rattrape alors.
        self.0.applicateur.edition.annuler();
        toutes
    }

    /// Comme [`Scripts::fermer`], avec sa propre borne pour une application en cours (arrêt d'un conteneur).
    pub fn fermer_borne(&self, delai: Duration, borne_application: Duration) -> bool {
        let toutes = self.demander_arret();
        let debut = Instant::now();
        loop {
            let scripts_finis = toutes.iter().all(|x| x.terminee()) && self.etat().autos.is_empty();
            let applications = self.0.applications.load(Ordering::SeqCst);
            if scripts_finis && applications == 0 {
                return true;
            }
            let ecoule = debut.elapsed();
            if applications == 0 && ecoule >= delai {
                return false;
            }
            if applications > 0 && ecoule >= borne_application {
                eprintln!("ComicRust : fermeture malgré une application de modifications bloquée ({ecoule:?})");
                return false;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Questions en attente d'une exécution (tests).
    pub fn questions_en_attente(&self, run_id: &str) -> usize {
        self.execution(run_id).map_or(0, |x| x.attentes.en_attente())
    }
}

/// Suivi d'un automatisme lancé : à sa disparition (fin du fil, fil impossible à créer,
/// panique), hook libéré dans la file et exécution retirée de la liste des automatismes.
struct GardeAuto {
    s: Scripts,
    x: Arc<Execution>,
}

impl Drop for GardeAuto {
    fn drop(&mut self) {
        let mut g = self.s.etat();
        g.file.terminee(self.x.hook);
        g.autos.retain(|y| !Arc::ptr_eq(y, &self.x));
    }
}

/// Fin d'une application (même en cas d'erreur) : indicateur remis à zéro, créneau interactif
/// libéré.
struct Fin<'a>(&'a Scripts, &'a Arc<Execution>);

impl Drop for Fin<'_> {
    fn drop(&mut self) {
        self.1.en_application.store(false, Ordering::SeqCst);
        let mut g = self.0.etat();
        if g.interactif.as_ref().is_some_and(|y| Arc::ptr_eq(y, self.1)) && !self.1.occupee() {
            g.interactif = None;
        }
    }
}

/// Réglages pour le front : valeurs secrètes remplacées par [`SECRET_MASQUE`] (vide si non
/// définie ou illisible), clés secrètes listées dans [`CLE_SECRETS`] (une clé marquée secrète
/// sans valeur apparaît vide, pour pouvoir la saisir).
pub fn masquer(s: &ScriptSettings) -> Map<String, Value> {
    let mut m: Map<String, Value> = s
        .values
        .iter()
        .map(|(k, v)| {
            let v = if s.secret.contains(k) {
                let defini = match v {
                    Value::String(t) => !t.is_empty(),
                    Value::Null => false,
                    _ => true,
                };
                Value::String(if defini { SECRET_MASQUE.into() } else { String::new() })
            } else {
                v.clone()
            };
            (k.clone(), v)
        })
        .collect();
    if !s.secret.is_empty() {
        for k in &s.secret {
            m.entry(k.clone()).or_insert_with(|| Value::String(String::new()));
        }
        m.insert(CLE_SECRETS.into(), json!(s.secret.iter().collect::<Vec<_>>()));
    }
    m
}

/// Image de menu en URL `data:` (fichier absent, trop gros ou format inconnu : `None`).
/// Titre du script dans les menus : `#@Group` de l'entrée, sinon `#@Name` de la première
/// entrée du même fichier selon l'ordre de découverte.
fn groupe_de(entrees: &[ScriptEntry], e: &ScriptEntry) -> String {
    e.group.clone().unwrap_or_else(|| {
        entrees.iter().find(|x| x.rel_path == e.rel_path).map_or_else(|| e.name.clone(), |p| p.name.clone())
    })
}

fn image_menu(p: &Path) -> Option<String> {
    let meta = std::fs::metadata(p).ok()?;
    if !meta.is_file() || meta.len() > IMAGE_MENU_MAX {
        return None;
    }
    formulaires::url_image(&std::fs::read(p).ok()?)
}

#[cfg(test)]
mod tests {
    //! Tests internes (sans Python) : libération des automatismes, ordre d'écriture des réglages.
    use super::*;

    fn service(data: &Path) -> Scripts {
        let b = Biblio::nouvelle(data.to_path_buf());
        let lecteur = Lecteur::nouveau(data.to_path_buf(), b.clone());
        let edition = Edition::nouvelle(b.clone(), lecteur.clone());
        let config = ConfigScripts {
            data: data.to_path_buf(),
            dossier: data.join("scripts"),
            dossier_exe: PathBuf::from("/nulle-part"),
            python: None,
            encadrement: None,
        };
        Scripts::nouveau(config, b, edition, lecteur, Arc::new(|_| {}))
    }

    #[test]
    fn groupe_et_menu_resolus_et_noms_json() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("scripts")).unwrap();
        // Fichier sans #@Group : le groupe est le #@Name de la première fonction.
        std::fs::write(
            d.path().join("scripts/a.py"),
            "#@Name Alpha\n#@Hook Books\ndef a(books):\n    pass\n\
             #@Name Beta\n#@Menu Court\n#@Hook Library\ndef b(books):\n    pass\n\
             #@Name Réglages\n#@Hook ConfigScript\ndef c():\n    pass\n",
        )
        .unwrap();
        // Fichier avec #@Group (sur une seule fonction) : les autres gardent le défaut.
        std::fs::write(
            d.path().join("scripts/z.py"),
            "#@Name Premier\n#@Hook Books\ndef p(books):\n    pass\n\
             #@Name Second\n#@Group Titre z\n#@Hook Books\ndef q(books):\n    pass\n",
        )
        .unwrap();
        let s = service(d.path());
        s.recharger();
        let etat = s.lister();
        let v = serde_json::to_value(&etat.scripts).unwrap();
        let champs: Vec<(String, String, String)> = v
            .as_array()
            .unwrap()
            .iter()
            .map(|x| {
                let t = |k: &str| x[k].as_str().unwrap_or_else(|| panic!("champ {k} absent")).to_string();
                (t("nom"), t("groupe"), t("menu"))
            })
            .collect();
        let attendu = [
            ("Alpha", "Alpha", "Alpha"),
            ("Beta", "Alpha", "Court"),
            ("Réglages", "Alpha", "Réglages"),
            ("Premier", "Premier", "Premier"),
            ("Second", "Titre z", "Second"),
        ];
        let attendu: Vec<(String, String, String)> =
            attendu.iter().map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string())).collect();
        assert_eq!(champs, attendu);
        assert!(etat.scripts.iter().any(|x| x.hooks == ["ConfigScript"]), "ConfigScript reste listée");
    }

    #[test]
    fn lancement_avec_les_deux_hooks_choisi_par_le_front() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("scripts")).unwrap();
        std::fs::write(
            d.path().join("scripts/a.py"),
            "#@Name Deux\n#@Key deux\n#@Hook Books, Library\ndef a(books):\n    pass\n\
             #@Name Un\n#@Key un\n#@Hook Books\ndef b(books):\n    pass\n",
        )
        .unwrap();
        let s = service(d.path());
        s.recharger();
        // Sans bibliothèque ouverte, le lancement échoue sur la base, mais jamais sur le hook :
        // le hook demandé est utilisé tel quel, pas déduit de l'entrée.
        for hook in ["Books", "Library"] {
            let e = s.lancer("deux", hook, vec!["x".into()]).unwrap_err();
            assert!(!e.contains("n'a pas le hook"), "{hook} : {e}");
        }
        // Une entrée à un seul hook refuse l'autre.
        assert!(s.lancer("un", "Library", Vec::new()).unwrap_err().contains("n'a pas le hook Library"));
        assert!(!s.lancer("un", "Books", vec!["x".into()]).unwrap_err().contains("n'a pas le hook"));
    }

    #[test]
    fn garde_auto_libere_le_hook_meme_si_le_fil_ne_part_pas() {
        let d = tempfile::tempdir().unwrap();
        let s = service(d.path());
        std::fs::write(d.path().join("scripts/a.py"), "#@Name A\n#@Hook NewBooks\ndef a(books):\n    pass\n").unwrap();
        s.recharger();
        let entree = s.etat().entrees[0].clone();
        let tache = TacheAuto { entree: entree.clone(), hook: Hook::NewBooks, ids: Vec::new() };
        {
            let mut g = s.etat();
            assert!(g.file.ajouter(tache.clone()) && g.file.ajouter(tache));
            assert_eq!(g.file.pretes().len(), 1);
        }
        let x = s.nouvelle_execution(entree, Hook::NewBooks, None);
        s.etat().autos.push(x.clone());
        assert_eq!(s.automatismes_en_cours(), (1, 1));
        // Ce que fait `std::thread::Builder::spawn` quand le fil ne peut pas être créé : la
        // fermeture (et la garde qu'elle porte) est détruite sans avoir tourné.
        let garde = GardeAuto { s: s.clone(), x };
        let fil = move || drop(garde);
        drop(fil);
        assert_eq!(s.automatismes_en_cours(), (0, 0), "hook libéré, exécution oubliée");
        assert_eq!(s.etat().file.pretes().len(), 1, "la tâche suivante du même hook peut partir");
    }

    #[test]
    fn automatisme_sans_bibliotheque_libere_son_hook() {
        let d = tempfile::tempdir().unwrap();
        let s = service(d.path());
        std::fs::write(d.path().join("scripts/a.py"), "#@Name A\n#@Hook NewBooks\ndef a(books):\n    pass\n").unwrap();
        s.recharger();
        s.regler_auto(true).unwrap();
        for _ in 0..3 {
            s.declencher(Hook::NewBooks, vec!["x".into()]);
            assert_eq!(s.automatismes_en_cours(), (0, 0), "rien de bloqué « en cours »");
        }
        let debut = Instant::now();
        assert!(s.fermer(ATTENTE_FERMETURE));
        assert!(debut.elapsed() < Duration::from_secs(1), "fermeture immédiate : {:?}", debut.elapsed());
    }

    #[test]
    fn reglages_ecrits_dans_l_ordre_des_modifications() {
        let d = tempfile::tempdir().unwrap();
        let r = Arc::new(Reglages { data: d.path().to_path_buf(), r: Mutex::default(), encadrement: None });
        let fils: Vec<_> = (0..8)
            .map(|i| {
                let r = r.clone();
                std::thread::spawn(move || {
                    for j in 0..100 {
                        r.modifier(|x| {
                            x.desactives.insert(format!("{i}-{j}"));
                        })
                        .unwrap();
                    }
                })
            })
            .collect();
        for f in fils {
            f.join().unwrap();
        }
        let lu = reglages::lire(d.path()).unwrap().scripts;
        assert_eq!(lu.desactives.len(), 800);
        assert_eq!(lu, *verrou(&r.r), "le fichier finit identique aux réglages en mémoire");
    }

    #[test]
    fn secrets_listes_meme_non_definis() {
        let mut st = ScriptSettings::default();
        st.values.insert("api".into(), json!("abc"));
        st.values.insert("illisible".into(), Value::Null);
        st.values.insert("n".into(), json!(3));
        st.secret.extend(["api".to_string(), "illisible".to_string(), "jeton".to_string()]);
        let m = masquer(&st);
        assert_eq!(m["api"], SECRET_MASQUE);
        assert_eq!((m["illisible"].as_str(), m["jeton"].as_str()), (Some(""), Some("")));
        assert_eq!(m[CLE_SECRETS], json!(["api", "illisible", "jeton"]));
        assert!(!masquer(&ScriptSettings::default()).contains_key(CLE_SECRETS));
    }

    /// Exécution factice avec des dossiers proposés (ce que laisse `appliquer`).
    fn execution_avec_dossiers(s: &Scripts, d: &Path, dossiers: Vec<PathBuf>) -> String {
        std::fs::write(d.join("scripts/a.py"), "#@Name A\n#@Hook Books\ndef a(books):\n    pass\n").unwrap();
        s.recharger();
        let entree = s.etat().entrees[0].clone();
        let x = s.nouvelle_execution(entree, Hook::Books, None);
        *verrou(&x.dossiers_proposes) = dossiers;
        let id = x.run_id.clone();
        s.etat().execs.push(x);
        id
    }

    /// Bout en bout sur dossiers temporaires : confirmé = dossiers vides supprimés (`rmdir`
    /// seulement), dossier avec `Thumbs.db` conservé, aucun fichier supprimé, journalisé.
    #[test]
    fn suppression_confirmee_des_dossiers_vides() {
        let d = tempfile::tempdir().unwrap();
        let s = service(d.path());
        let base = d.path().join("BD");
        let vide = base.join("Serie A");
        let thumbs = base.join("Serie B");
        std::fs::create_dir_all(&vide).unwrap();
        std::fs::create_dir_all(&thumbs).unwrap();
        std::fs::write(thumbs.join("Thumbs.db"), b"x").unwrap();
        // « Serie B » est proposé à tort (il a reçu un fichier depuis le bilan) : gardé.
        let id = execution_avec_dossiers(&s, d.path(), vec![vide.clone(), thumbs.clone()]);
        let r = s.dossiers_vides(&id, true).unwrap();
        assert_eq!(r.supprimes, vec![vide.display().to_string()]);
        assert_eq!(r.gardes.len(), 1);
        assert!(r.gardes[0].contains("Serie B"));
        assert!(!vide.exists());
        assert!(thumbs.join("Thumbs.db").is_file(), "aucun fichier supprimé");
        assert!(base.is_dir(), "dossier de base conservé");
        let journal = std::fs::read_to_string(d.path().join("renommages/dossiers-vides.log")).unwrap();
        assert!(journal.contains("suppression confirmée") && journal.contains("Dossier vide supprimé"));
        // La proposition ne sert qu'une fois.
        assert!(s.dossiers_vides(&id, true).is_err());
    }

    /// Confirmation refusée : rien n'est supprimé.
    #[test]
    fn suppression_refusee_ne_supprime_rien() {
        let d = tempfile::tempdir().unwrap();
        let s = service(d.path());
        let vide = d.path().join("BD").join("Serie A");
        std::fs::create_dir_all(&vide).unwrap();
        let id = execution_avec_dossiers(&s, d.path(), vec![vide.clone()]);
        let r = s.dossiers_vides(&id, false).unwrap();
        assert!(r.supprimes.is_empty());
        assert_eq!(r.gardes.len(), 1);
        assert!(vide.is_dir());
        let journal = std::fs::read_to_string(d.path().join("renommages/dossiers-vides.log")).unwrap();
        assert!(journal.contains("suppression refusée"));
        assert!(s.dossiers_vides(&id, true).is_err(), "refus définitif : rien à confirmer ensuite");
        assert!(vide.is_dir());
    }
}
