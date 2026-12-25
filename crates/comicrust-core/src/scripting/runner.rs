//! Exécution d'un script dans un processus Python séparé.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::forms::{check_url, ChooseSpec, FormAnswer, FormSpec, ProgressDetails};
use super::protocol::{ChangeItem, FromScript};
use super::{
    find_python, Hook, ScriptEntry, EDITABLE_FIELDS, PROTOCOL_VERSION, PYTHON_MODULE, READ_ONLY_FIELDS,
    TRANSLATABLE_FIELDS,
};
use crate::library::LibraryBook;

/// Nombre maximal de livres par demande `books`.
const MAX_BOOKS_PER_REQUEST: usize = 5_000;
/// Nombre maximal de modifications retenues pour une exécution.
const MAX_CHANGES: usize = 1_000_000;
/// Longueur maximale d'une ligne du journal (au-delà : tronquée).
const MAX_LOG_LINE: usize = 16 * 1024;
/// Taille cumulée des modifications retenues (et des refus gardés) pour une exécution : un script qui
/// en demande sans fin est refusé avant de remplir la mémoire de ComicRust.
const MAX_CHANGES_BYTES: usize = 256 * 1024 * 1024;
/// Refus gardés dans le résultat (tous vont au journal).
const MAX_REJECTED: usize = 10_000;
/// Messages du script lus d'avance. Au-delà, son écriture attend : la mémoire reste bornée.
const MESSAGES_EN_ATTENTE: usize = 4;
/// Longueur maximale d'un texte copié dans le presse-papiers.
const MAX_CLIPBOARD: usize = 1024 * 1024;

/// Lancement du module : `sys.argv[1]` = dossier où `comicrust.py` a été écrit. Le Python
/// « embeddable » ignore `PYTHONPATH` : le chemin est donc ajouté ici.
pub(super) const BOOT: &str = "import sys; sys.path.insert(0, sys.argv[1]); import comicrust; comicrust._main()";

// ---------------------------------------------------------------------------------------
// Types publics
// ---------------------------------------------------------------------------------------

/// Modification demandée par un script (jamais appliquée par l'hôte lui-même).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ScriptChange {
    /// Champ de fiche (nom ComicRack, voir [`EDITABLE_FIELDS`]) ; `Null` = vider.
    SetField { book_id: String, field: String, value: Value },
    /// Renommer/déplacer le fichier du livre. Chemin absolu, ou relatif au dossier actuel
    /// du fichier (simple changement de nom).
    Rename { book_id: String, new_path: String },
    /// Écrire les informations de la fiche (ComicInfo.xml) dans le fichier du livre.
    WriteInfo { book_id: String },
}

impl ScriptChange {
    pub fn book_id(&self) -> &str {
        match self {
            ScriptChange::SetField { book_id, .. }
            | ScriptChange::Rename { book_id, .. }
            | ScriptChange::WriteInfo { book_id } => book_id,
        }
    }
}

/// Modifications regroupées par livre (pour l'aperçu).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BookChanges {
    /// Valeur finale de chaque champ modifié (la dernière demande l'emporte).
    pub fields: BTreeMap<String, Value>,
    pub rename: Option<String>,
    pub write_info: bool,
}

/// Demande refusée par l'hôte (livre hors contexte, champ inconnu…).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RejectedChange {
    /// Élément tel qu'envoyé par le script.
    pub item: Value,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum JournalKind {
    /// Sortie du script (`print()`, stderr).
    Output,
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JournalLine {
    pub kind: JournalKind,
    pub text: String,
}

/// État final d'une exécution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum RunState {
    /// Fonction terminée normalement.
    Finished,
    /// Arrêtée à la demande de l'utilisateur.
    Cancelled,
    /// Exception Python, Python introuvable, protocole rompu…
    Failed,
    /// Délai maximum dépassé (automatismes).
    TimedOut,
}

/// Erreur d'exécution lisible.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScriptFailure {
    /// Type d'exception Python (`ValueError`…) ou catégorie (`ComicRust`).
    pub kind: String,
    pub message: String,
    /// Traceback Python (vide si sans objet).
    pub traceback: String,
}

impl std::fmt::Display for ScriptFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.kind.is_empty() {
            write!(f, "{}", self.message)
        } else {
            write!(f, "{} : {}", self.kind, self.message)
        }
    }
}

/// Résultat d'une exécution.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunResult {
    pub state: RunState,
    /// Modifications acceptées, dans l'ordre des demandes. En mode « au fil de l'eau »,
    /// elles ont déjà été transmises à [`ScriptHost::apply_live`].
    pub changes: Vec<ScriptChange>,
    pub rejected: Vec<RejectedChange>,
    pub journal: Vec<JournalLine>,
    pub failure: Option<ScriptFailure>,
    /// Valeur renvoyée par la fonction (si convertible en JSON, sinon son `repr`).
    pub return_value: Value,
    /// Vrai si des modifications ont été transmises à [`ScriptHost::apply_live`].
    pub applied_live: bool,
    /// Dossiers que le script propose de supprimer **s'ils sont vides** après l'application
    /// de ses renommages (`comicrust.remove_empty_dirs_after_apply`, v1.0.13). Simples
    /// candidats : l'hôte recalcule lesquels sont réellement vides et demande confirmation
    /// (voir [`super::dossiers_vides`]).
    pub empty_dir_candidates: Vec<String>,
    pub python_version: Option<String>,
    pub duration: Duration,
}

impl RunResult {
    fn failed(kind: &str, message: String) -> RunResult {
        RunResult {
            state: RunState::Failed,
            changes: Vec::new(),
            rejected: Vec::new(),
            journal: vec![JournalLine { kind: JournalKind::Error, text: message.clone() }],
            failure: Some(ScriptFailure { kind: kind.into(), message, traceback: String::new() }),
            return_value: Value::Null,
            applied_live: false,
            empty_dir_candidates: Vec::new(),
            python_version: None,
            duration: Duration::ZERO,
        }
    }

    /// Modifications regroupées par livre (identifiant → modifications).
    pub fn changes_by_book(&self) -> BTreeMap<String, BookChanges> {
        let mut out: BTreeMap<String, BookChanges> = BTreeMap::new();
        for c in &self.changes {
            let e = out.entry(c.book_id().to_string()).or_default();
            match c {
                ScriptChange::SetField { field, value, .. } => {
                    e.fields.insert(field.clone(), value.clone());
                }
                ScriptChange::Rename { new_path, .. } => e.rename = Some(new_path.clone()),
                ScriptChange::WriteInfo { .. } => e.write_info = true,
            }
        }
        out
    }

    /// Journal en un seul texte (une ligne par entrée).
    pub fn journal_text(&self) -> String {
        self.journal.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n")
    }
}

/// Type de question posée par `comicrust.ask…`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum QuestionKind {
    /// Texte libre (`ask`).
    Text,
    /// Choix dans une liste (`ask_choice`).
    Choice,
    /// Oui / non (`confirm`).
    Confirm,
}

/// Question d'un script à l'utilisateur.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Question {
    pub kind: QuestionKind,
    pub text: String,
    pub default: Value,
    /// Choix proposés (textes) pour [`QuestionKind::Choice`].
    pub choices: Vec<String>,
    /// Saisie secrète (`ask(..., secret=True)` : clé d'API…) : champ masqué, aucune valeur
    /// par défaut affichée ; une réponse vide garde la valeur actuelle (côté script).
    pub secret: bool,
}

/// Réglages propres à un script (par fichier, voir [`ScriptEntry::settings_key`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ScriptSettings {
    pub values: Map<String, Value>,
    /// Clés des valeurs secrètes (clé d'API…) : à stocker chiffrées.
    pub secret: BTreeSet<String>,
}

impl ScriptSettings {
    /// Forme à enregistrer : les valeurs secrètes sont remplacées par
    /// `{"$secret": "dpapi:…"}` (chiffrement de [`crate::secret`] : DPAPI sous Windows ;
    /// ailleurs la valeur secrète **n'est pas enregistrée**).
    pub fn to_stored(&self) -> Value {
        self.to_stored_with(&|_, plain| crate::secret::protect(plain))
    }

    /// Comme [`ScriptSettings::to_stored`], avec un autre chiffrement (`f(clé, valeur en clair)`) :
    /// serveur web, où DPAPI n'existe pas.
    pub fn to_stored_with(&self, protect: &dyn Fn(&str, &str) -> String) -> Value {
        let mut values = Map::new();
        for (k, v) in &self.values {
            if self.secret.contains(k) {
                let plain = match v {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                values.insert(k.clone(), json!({ "$secret": protect(k, &plain) }));
            } else {
                values.insert(k.clone(), v.clone());
            }
        }
        Value::Object(values)
    }

    /// Relit la forme enregistrée par [`ScriptSettings::to_stored`].
    pub fn from_stored(stored: &Value) -> ScriptSettings {
        Self::from_stored_with(stored, &|_, enc| crate::secret::unprotect(enc))
    }

    /// Inverse de [`ScriptSettings::to_stored_with`] : `unprotect(clé, valeur chiffrée)`.
    pub fn from_stored_with(stored: &Value, unprotect: &dyn Fn(&str, &str) -> String) -> ScriptSettings {
        let mut out = ScriptSettings::default();
        if let Value::Object(map) = stored {
            for (k, v) in map {
                match v.get("$secret").and_then(Value::as_str) {
                    Some(enc) if v.as_object().is_some_and(|o| o.len() == 1) => {
                        out.secret.insert(k.clone());
                        out.values.insert(k.clone(), Value::String(unprotect(k, enc)));
                    }
                    _ => {
                        out.values.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        out
    }
}

/// Ce que l'application (l'interface) fournit au script. Les méthodes sont appelées depuis
/// le fil de l'exécution : elles peuvent bloquer (question à l'utilisateur), mais
/// l'annulation n'est traitée qu'à leur retour.
pub trait ScriptHost: Send + Sync {
    /// Fiches JSON des livres demandés (voir [`book_json`]), dans l'ordre ; un livre
    /// disparu entre-temps est simplement omis. Les identifiants ont déjà été vérifiés
    /// (tous dans le contexte).
    fn books(&self, ids: &[String]) -> Vec<Value>;

    /// Réponse de l'utilisateur ; `None` = valeur par défaut (fenêtre fermée…). N'est
    /// appelée que si le contexte est interactif.
    fn ask(&self, _question: &Question) -> Option<Value> {
        None
    }

    /// Message à afficher (contexte interactif ; sinon il va au journal).
    fn message(&self, _text: &str) {}

    /// Ligne de journal, au fil de l'eau (elle figure aussi dans [`RunResult::journal`]).
    fn log(&self, _line: &JournalLine) {}

    /// Avancement (`fraction` entre 0 et 1, ou `None` si inconnu).
    fn progress(&self, _fraction: Option<f32>, _text: &str) {}

    /// Sous-texte et image de la fenêtre de progression (appelée après [`progress`]
    /// seulement si l'un des deux est donné).
    ///
    /// [`progress`]: ScriptHost::progress
    fn progress_details(&self, _details: &ProgressDetails) {}

    /// Formulaire (`comicrust.form`) : bouton et valeurs, ou `None` (fenêtre fermée,
    /// annulée, script arrêté). N'est appelée que si le contexte est interactif. Par
    /// défaut : aucune interface (`None`).
    fn form(&self, _form: &FormSpec) -> Option<FormAnswer> {
        None
    }

    /// Liste de choix (`comicrust.choose`) : rangs choisis, ou `None`. N'est appelée que si
    /// le contexte est interactif. Par défaut : aucune interface (`None`).
    fn choose(&self, _choice: &ChooseSpec) -> Option<Vec<usize>> {
        None
    }

    /// Vignette de la ligne `index` de la liste de choix ouverte, arrivée après son ouverture
    /// (liste avec [`ChooseSpec::lazy`]) ; `None` : pas d'image pour cette ligne. Appelée
    /// pendant que [`choose`](ScriptHost::choose) attend la réponse (dans un autre fil).
    fn choose_image(&self, _index: usize, _image: Option<Arc<Vec<u8>>>) {}

    /// Lignes de la liste de choix ouverte dont l'utilisateur attend la vignette (survolées,
    /// choisies), à charger en priorité ; rendues une seule fois (la liste est vidée).
    fn choose_wants(&self) -> Vec<usize> {
        Vec::new()
    }

    /// Ouvre une adresse http(s) déjà vérifiée dans le navigateur ; vrai si c'est fait.
    /// N'est appelée que si le contexte est interactif.
    fn open_url(&self, _url: &str) -> bool {
        false
    }

    /// Copie un texte dans le presse-papiers ; vrai si c'est fait. N'est appelée que si le
    /// contexte est interactif.
    fn clipboard_set(&self, _text: &str) -> bool {
        false
    }

    /// Réglages enregistrés du script.
    fn load_settings(&self, _settings_key: &str) -> ScriptSettings {
        ScriptSettings::default()
    }

    /// Enregistre les réglages du script (voir [`ScriptSettings::to_stored`]).
    fn save_settings(&self, _settings_key: &str, _settings: &ScriptSettings) -> Result<(), String> {
        Err("réglages non pris en charge".into())
    }

    /// Identifiants de **toute** la bibliothèque (`comicrust.library_books()`, protocole 3),
    /// dans l'ordre de la bibliothèque ; `None` = lecture de la bibliothèque non prise en
    /// charge (le script reçoit une erreur). Les fiches sont ensuite lues par lots avec
    /// [`books`](ScriptHost::books), qui doit donc accepter tout livre de la bibliothèque.
    fn library_ids(&self) -> Option<Vec<String>> {
        None
    }

    /// Bilan des renommages **réellement appliqués** lors de la dernière application d'une
    /// exécution de ce script (`comicrust.applied_renames()`, protocole 3), au format de
    /// [`AppliedRenames`](super::AppliedRenames) ; `Null` si aucun.
    fn applied_renames(&self, _settings_key: &str) -> Value {
        Value::Null
    }

    /// Pourquoi les fichiers des livres ne doivent pas être modifiés maintenant (bibliothèque
    /// ComicRack liée en lecture seule…), `None` si c'est permis (`comicrust.read_only_reason()`).
    fn motif_lecture_seule(&self) -> Option<String> {
        None
    }

    /// Traduction automatique d'un champ de texte libre ([`TRANSLATABLE_FIELDS`]) que le script
    /// veut écrire. `Ok(None)` : rien à traduire (option désactivée, texte déjà dans la langue
    /// du programme) ; `Ok(Some(t))` : `t` remplace le texte du script ; `Err` : le texte
    /// d'origine est gardé et l'erreur va au journal. Appelée depuis le fil de l'exécution,
    /// **avant** tout verrou de la base : elle peut attendre le réseau.
    fn translate_field(&self, _field: &str, _text: &str) -> Result<Option<String>, String> {
        Ok(None)
    }

    /// Applique tout de suite des modifications (contexte « au fil de l'eau » : automatismes).
    fn apply_live(&self, _changes: &[ScriptChange]) -> Result<(), String> {
        Err("application immédiate non prise en charge".into())
    }
}

/// Fiche JSON d'un livre pour les scripts : noms de champs ComicRack (`Series`, `Number`…),
/// identifiant `Id`, fichier `File` ; la liste des pages est omise.
pub fn book_json(book: &LibraryBook) -> Value {
    let Ok(Value::Object(map)) = serde_json::to_value(book) else { return Value::Null };
    let mut out = Map::with_capacity(map.len());
    for (k, v) in map {
        if k == "Pages" {
            continue;
        }
        let k = k.strip_prefix('@').map(str::to_string).unwrap_or(k);
        out.insert(k, v);
    }
    Value::Object(out)
}

/// Sur quoi porte une exécution.
#[derive(Debug, Clone, PartialEq)]
pub struct RunContext {
    pub hook: Hook,
    /// Livres du contexte (sélection, bibliothèque, livre ouvert, nouveaux livres…). Le
    /// script ne peut ni lire ni modifier d'autres livres.
    pub book_ids: Vec<String>,
    /// Questions possibles ; sinon `ask` renvoie la valeur par défaut et `message` va au
    /// journal.
    pub interactive: bool,
    /// Modifications transmises au fil de l'eau à [`ScriptHost::apply_live`].
    pub live: bool,
    /// Arguments libres transmis au script (`comicrust.args()`).
    pub args: Value,
}

impl RunContext {
    /// Contexte par défaut d'un hook : menus interactifs avec aperçu ; automatismes non
    /// interactifs, appliqués au fil de l'eau.
    pub fn new(hook: Hook, book_ids: Vec<String>) -> RunContext {
        let auto = hook.is_automatic();
        RunContext { hook, book_ids, interactive: !auto, live: auto, args: Value::Null }
    }
}

/// Programme qui démarre Python à la place de ComicRust (serveur web : il enferme le script). Lancé avec
/// `arguments`, suivis de l'interpréteur et de ses propres arguments ; entrées et sorties sont transmises
/// telles quelles. À charge pour lui :
/// - de rendre lisible [`RunOptions::module_dir`], où l'hôte a déjà écrit `comicrust.py` ([`write_module`]) ;
/// - de tuer **tous** les processus du script quand Python se termine ou quand il reçoit `SIGTERM`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lanceur {
    pub programme: PathBuf,
    pub arguments: Vec<OsString>,
    /// Environnement complet : rien n'est hérité de ComicRust.
    pub environnement: Vec<(OsString, OsString)>,
}

/// Réglages de l'exécution.
#[derive(Debug, Clone)]
pub struct RunOptions {
    /// Interpréteur ; `None` = [`find_python`].
    pub python: Option<PathBuf>,
    /// Dossier où écrire `comicrust.py` ; `None` = `data\python\` à côté de l'exécutable
    /// ([`default_module_dir`] : ComicRust est portable, rien n'est écrit ailleurs). Les
    /// tests passent un dossier temporaire explicite.
    pub module_dir: Option<PathBuf>,
    /// Dossier des scripts : `<scripts>/lib` est ajouté à `sys.path`.
    pub scripts_dir: Option<PathBuf>,
    /// Autres dossiers de modules partagés, avant `<scripts>/lib`.
    pub lib_dirs: Vec<PathBuf>,
    /// Programme qui démarre Python ; `None` = Python directement.
    pub lanceur: Option<Lanceur>,
    /// Délai maximum (conseillé pour les automatismes) ; `None` = illimité.
    pub timeout: Option<Duration>,
    /// Délai pour que Python démarre et se présente.
    pub start_timeout: Duration,
    /// Délai entre la demande d'arrêt et l'arrêt forcé du processus. Le module laisse 1 s
    /// au script pour s'arrêter de lui-même (`cancelled()`) avant de lever
    /// `KeyboardInterrupt` : garder plus de 1 s.
    pub grace: Duration,
    /// Taille maximale d'un message du script.
    pub max_message_bytes: usize,
    /// Taille maximale cumulée du journal conservé.
    pub max_journal_bytes: usize,
}

impl Default for RunOptions {
    fn default() -> Self {
        RunOptions {
            python: None,
            module_dir: None,
            scripts_dir: None,
            lib_dirs: Vec::new(),
            lanceur: None,
            timeout: None,
            start_timeout: Duration::from_secs(30),
            grace: Duration::from_secs(3),
            // Images des formulaires et listes de choix comprises (base64 : 4/3 des 12 Mo
            // permis au total, voir `forms::MAX_IMAGES_TOTAL`).
            max_message_bytes: 20 * 1024 * 1024,
            max_journal_bytes: 1024 * 1024,
        }
    }
}

impl RunOptions {
    /// Réglages conseillés pour un hook : 5 minutes au plus pour un automatisme.
    pub fn for_hook(hook: Hook) -> RunOptions {
        RunOptions { timeout: hook.is_automatic().then(|| Duration::from_secs(300)), ..Default::default() }
    }
}

/// Lance les scripts.
#[derive(Debug, Clone, Default)]
pub struct ScriptRunner {
    pub options: RunOptions,
}

/// Exécution en cours.
pub struct RunHandle {
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<RunResult>>,
    result: Option<RunResult>,
}

impl RunHandle {
    /// Demande l'arrêt : annulation polie (`KeyboardInterrupt` dans le script), puis arrêt
    /// forcé du processus après [`RunOptions::grace`].
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn is_finished(&self) -> bool {
        self.result.is_some() || self.thread.as_ref().is_none_or(|t| t.is_finished())
    }

    /// Résultat si l'exécution est terminée (sans bloquer).
    pub fn poll(&mut self) -> Option<&RunResult> {
        if self.result.is_none() && self.thread.as_ref().is_some_and(|t| t.is_finished()) {
            self.result = Some(Self::join(self.thread.take()));
        }
        self.result.as_ref()
    }

    /// Attend la fin de l'exécution au plus `timeout` ; vrai si elle est finie.
    pub fn wait_timeout(&mut self, timeout: Duration) -> bool {
        let end = Instant::now() + timeout;
        loop {
            if self.poll().is_some() {
                return true;
            }
            if Instant::now() >= end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Attend la fin de l'exécution.
    pub fn wait(mut self) -> RunResult {
        match self.result.take() {
            Some(r) => r,
            None => Self::join(self.thread.take()),
        }
    }

    fn join(t: Option<JoinHandle<RunResult>>) -> RunResult {
        match t.map(JoinHandle::join) {
            Some(Ok(r)) => r,
            _ => RunResult::failed("ComicRust", "erreur interne de l'hôte de scripts".into()),
        }
    }
}

impl ScriptRunner {
    pub fn new(options: RunOptions) -> ScriptRunner {
        ScriptRunner { options }
    }

    /// Lance `entry` sur un fil dédié. Les erreurs de mise en route (Python introuvable…)
    /// se retrouvent dans le [`RunResult`] (état [`RunState::Failed`]).
    pub fn start(&self, entry: &ScriptEntry, context: RunContext, host: Arc<dyn ScriptHost>) -> RunHandle {
        let cancel = Arc::new(AtomicBool::new(false));
        let c2 = cancel.clone();
        let entry = entry.clone();
        let opts = self.options.clone();
        let thread = std::thread::Builder::new()
            .name(format!("script {}", entry.function))
            .spawn(move || run(entry, context, host, opts, c2))
            .ok();
        let result = if thread.is_none() {
            Some(RunResult::failed("ComicRust", "impossible de créer le fil d'exécution".into()))
        } else {
            None
        };
        RunHandle { cancel, thread, result }
    }
}

// ---------------------------------------------------------------------------------------
// Exécution
// ---------------------------------------------------------------------------------------

/// Écrit `comicrust.py` dans `dir` s'il est absent ou différent (fichier temporaire puis
/// renommage : plusieurs exécutions simultanées ne voient jamais un fichier à moitié écrit).
pub fn write_module(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let target = dir.join("comicrust.py");
    if std::fs::read_to_string(&target).is_ok_and(|t| t == PYTHON_MODULE) {
        return Ok(());
    }
    let tmp = dir.join(format!("comicrust.py.{}.tmp", std::process::id()));
    std::fs::write(&tmp, PYTHON_MODULE)?;
    match std::fs::rename(&tmp, &target) {
        Ok(()) => Ok(()),
        // Windows : le fichier cible peut être ouvert par un autre Python ; s'il a déjà le
        // bon contenu, tant mieux.
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            if std::fs::read_to_string(&target).is_ok_and(|t| t == PYTHON_MODULE) {
                Ok(())
            } else {
                Err(e)
            }
        }
    }
}

/// Dossier par défaut du module `comicrust.py` : `data\python\` à côté de l'exécutable
/// (ComicRust est portable : rien n'est écrit dans `%TEMP%` ni ailleurs hors de son dossier).
pub fn default_module_dir() -> PathBuf {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    exe_dir.join("data").join("python")
}

enum Ev {
    Line(Vec<u8>),
    TooLong,
    Eof,
}

/// Lit une ligne d'au plus `max` octets. `Ok(None)` en fin de flux.
/// Taille approximative en mémoire d'une valeur JSON.
fn taille_json(v: &Value) -> usize {
    std::mem::size_of::<Value>()
        + match v {
            Value::String(s) => s.len(),
            Value::Array(a) => a.iter().map(taille_json).sum(),
            Value::Object(o) => o.iter().map(|(k, v)| k.len() + taille_json(v)).sum(),
            _ => 0,
        }
}

/// Liste « ids » d'une demande de livres.
fn id_list(p: &Map<String, Value>) -> Result<Vec<String>, String> {
    p.get("ids")
        .and_then(Value::as_array)
        .ok_or("liste « ids » attendue")?
        .iter()
        .map(|v| v.as_str().map(str::to_string).ok_or_else(|| "identifiant non textuel".to_string()))
        .collect()
}

fn read_line_bounded<R: BufRead>(r: &mut R, max: usize, buf: &mut Vec<u8>) -> std::io::Result<Option<bool>> {
    buf.clear();
    loop {
        let avail = r.fill_buf()?;
        if avail.is_empty() {
            return Ok(if buf.is_empty() { None } else { Some(true) });
        }
        if let Some(p) = avail.iter().position(|&b| b == b'\n') {
            let ok = buf.len() + p <= max;
            if ok {
                buf.extend_from_slice(&avail[..p]);
            }
            r.consume(p + 1);
            return Ok(Some(ok));
        }
        let n = avail.len();
        if buf.len() + n <= max {
            buf.extend_from_slice(avail);
        } else {
            // Trop long : on vide jusqu'à la fin de ligne sans garder.
            buf.clear();
            r.consume(n);
            loop {
                let avail = r.fill_buf()?;
                if avail.is_empty() {
                    return Ok(Some(false));
                }
                if let Some(p) = avail.iter().position(|&b| b == b'\n') {
                    r.consume(p + 1);
                    return Ok(Some(false));
                }
                let n = avail.len();
                r.consume(n);
            }
        }
        r.consume(n);
    }
}

/// Journal partagé entre le fil principal et le lecteur de stderr.
struct Journal {
    lines: Vec<JournalLine>,
    bytes: usize,
    max: usize,
    truncated: bool,
}

impl Journal {
    /// Ajoute une ligne ; rend les lignes à transmettre à l'interface ([`ScriptHost::log`]),
    /// à émettre **hors du verrou** du journal. Au-delà de la taille maximale, plus rien n'est
    /// transmis (un script qui écrit en boucle n'inonde pas l'interface d'événements) : seul
    /// l'avertissement « journal tronqué » part, une fois.
    fn push(&mut self, kind: JournalKind, mut text: String) -> Option<JournalLine> {
        if self.truncated {
            return None;
        }
        if text.len() > MAX_LOG_LINE {
            let mut cut = MAX_LOG_LINE;
            while !text.is_char_boundary(cut) {
                cut -= 1;
            }
            text.truncate(cut);
            text.push('…');
        }
        let line = if self.bytes + text.len() > self.max {
            self.truncated = true;
            JournalLine { kind: JournalKind::Warning, text: "(journal tronqué : trop de lignes)".into() }
        } else {
            self.bytes += text.len();
            JournalLine { kind, text }
        };
        self.lines.push(line.clone());
        Some(line)
    }
}

/// Ajoute une ligne au journal partagé, puis la transmet à l'hôte une fois le verrou rendu.
fn journaliser(journal: &Mutex<Journal>, host: &dyn ScriptHost, kind: JournalKind, text: String) {
    let line = match journal.lock() {
        Ok(mut j) => j.push(kind, text),
        Err(_) => None,
    };
    if let Some(line) = line {
        host.log(&line);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stop {
    Cancel,
    Timeout,
    Protocol,
}

/// Nombre maximal de dossiers candidats à la suppression par exécution.
const MAX_EMPTY_DIR_CANDIDATES: usize = 5000;

struct Session {
    entry: ScriptEntry,
    ctx: RunContext,
    host: Arc<dyn ScriptHost>,
    opts: RunOptions,
    allowed: HashSet<String>,
    /// Identifiants de toute la bibliothèque (`library_ids`, lus une fois à la première
    /// demande) : lecture seule, les modifications restent limitées à `allowed`.
    library: Option<(Vec<String>, HashSet<String>)>,
    stdin: Option<ChildStdin>,
    journal: Arc<Mutex<Journal>>,
    changes: Vec<ScriptChange>,
    rejected: Vec<RejectedChange>,
    /// Octets de `changes` et `rejected` (JSON reçu).
    retenus: usize,
    applied_live: bool,
    empty_dir_candidates: Vec<String>,
    python_version: Option<String>,
    /// Message de fin reçu (`done`, `error`, `cancelled`).
    end: Option<(RunState, Option<ScriptFailure>, Value)>,
    hello: bool,
    protocol_error: Option<String>,
    /// Liste de choix ouverte dont les vignettes arrivent après coup : la réponse au script
    /// part quand l'interface a répondu (voir [`Session::poll_choose`]).
    live_choose: Option<LiveChoose>,
    /// Temps passé à traiter les messages du script (appels à l'hôte : application au fil de
    /// l'eau, lecture des fiches…) : exclu du délai maximum, qui ne compte que le script.
    host_time: Duration,
}

/// Liste de choix ouverte avec des vignettes chargées après coup.
struct LiveChoose {
    /// Numéro de la demande `choose`.
    id: u64,
    spec: Arc<ChooseSpec>,
    /// Réponse de l'interface (fil qui attend [`ScriptHost::choose`]).
    answer: Receiver<Option<Vec<usize>>>,
    /// Octets des vignettes déjà reçues (12 Mo au plus pour la fenêtre).
    total: usize,
}

/// Réponse au script d'une liste de choix.
fn choose_answer(spec: &ChooseSpec, picked: Option<Vec<usize>>) -> Value {
    match picked.and_then(|p| spec.sanitize(&p)) {
        None => Value::Null,
        Some(picked) if spec.multi => json!(picked),
        Some(picked) => json!(picked[0]),
    }
}

fn run(
    entry: ScriptEntry,
    ctx: RunContext,
    host: Arc<dyn ScriptHost>,
    opts: RunOptions,
    cancel: Arc<AtomicBool>,
) -> RunResult {
    let started = Instant::now();
    let mut r = match run_inner(entry, ctx, host, opts, cancel) {
        Ok(r) => r,
        Err(msg) => RunResult::failed("ComicRust", msg),
    };
    r.duration = started.elapsed();
    r
}

fn run_inner(
    entry: ScriptEntry,
    ctx: RunContext,
    host: Arc<dyn ScriptHost>,
    opts: RunOptions,
    cancel: Arc<AtomicBool>,
) -> Result<RunResult, String> {
    let python = match &opts.python {
        Some(p) => p.clone(),
        None => find_python(None).map_err(|e| e.to_string())?,
    };
    let module_dir = opts.module_dir.clone().unwrap_or_else(default_module_dir);
    let mut cmd = match &opts.lanceur {
        None => {
            write_module(&module_dir)
                .map_err(|e| format!("impossible d'écrire le module comicrust dans {} : {e}", module_dir.display()))?;
            Command::new(&python)
        }
        Some(l) => {
            let mut c = Command::new(&l.programme);
            c.args(&l.arguments).arg(&python);
            c.env_clear().envs(l.environnement.iter().map(|(n, v)| (n, v)));
            c
        }
    };
    // -I : isolé (ni PYTHONPATH ni site utilisateur, comme l'embeddable) ; -X utf8 :
    // entrées/sorties en UTF-8 sous Windows ; -u : sans tampon ; -B : pas de __pycache__
    // dans le dossier des scripts.
    cmd.args(["-I", "-X", "utf8", "-u", "-B", "-c", BOOT])
        .arg(&module_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = entry.file.parent().filter(|d| d.is_dir()) {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let child = cmd.spawn().map_err(|e| format!("impossible de lancer Python ({}) : {e}", python.display()))?;
    // Windows : Python (et les processus lancés par le script) dans un « Job Object » tué
    // à la fermeture de son dernier handle : à la fin de l'exécution, ou si ComicRust se
    // ferme ou plante, rien ne reste orphelin. Ailleurs : le module s'arrête de lui-même
    // quand stdin se ferme (voir `comicrust.py`, `_Channel.reader`).
    #[cfg(windows)]
    let _job = kill_on_close_job(&child);
    let mut child = Processus { child, lanceur: opts.lanceur.is_some(), prie: None };
    let stdin = child.child.stdin.take();
    let stdout = child.child.stdout.take().ok_or("sortie de Python indisponible")?;
    let stderr = child.child.stderr.take().ok_or("erreurs de Python indisponibles")?;

    let journal =
        Arc::new(Mutex::new(Journal { lines: Vec::new(), bytes: 0, max: opts.max_journal_bytes, truncated: false }));

    // Lecteur du protocole.
    let (tx, rx) = mpsc::sync_channel::<Ev>(MESSAGES_EN_ATTENTE);
    let max = opts.max_message_bytes;
    let _ = std::thread::Builder::new().name("script stdout".into()).spawn(move || {
        let mut r = BufReader::with_capacity(64 * 1024, stdout);
        let mut buf = Vec::new();
        loop {
            match read_line_bounded(&mut r, max, &mut buf) {
                Ok(Some(true)) => {
                    if tx.send(Ev::Line(std::mem::take(&mut buf))).is_err() {
                        return;
                    }
                }
                Ok(Some(false)) => {
                    let _ = tx.send(Ev::TooLong);
                }
                Ok(None) | Err(_) => {
                    let _ = tx.send(Ev::Eof);
                    return;
                }
            }
        }
    });

    // Lecteur du journal (stderr).
    let (etx, erx) = mpsc::channel::<()>();
    {
        let journal = journal.clone();
        let host = host.clone();
        let _ = std::thread::Builder::new().name("script stderr".into()).spawn(move || {
            let mut r = BufReader::new(stderr);
            let mut buf = Vec::new();
            loop {
                buf.clear();
                match r.by_ref().take(MAX_LOG_LINE as u64 * 4).read_until(b'\n', &mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let text = String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_string();
                        journaliser(&journal, &*host, JournalKind::Output, text);
                    }
                }
            }
            let _ = etx.send(());
        });
    }

    let allowed: HashSet<String> = ctx.book_ids.iter().cloned().collect();
    let mut s = Session {
        entry,
        ctx,
        host,
        opts,
        allowed,
        library: None,
        stdin,
        journal: journal.clone(),
        changes: Vec::new(),
        rejected: Vec::new(),
        retenus: 0,
        applied_live: false,
        empty_dir_candidates: Vec::new(),
        python_version: None,
        end: None,
        hello: false,
        protocol_error: None,
        live_choose: None,
        host_time: Duration::ZERO,
    };
    let stop = s.main_loop(&rx, &mut child, &cancel);
    // Fin : stdin fermé (le module s'arrête s'il attendait encore), attente bornée.
    s.stdin = None;
    let status = wait_or_kill(&mut child, s.opts.grace);
    let _ = erx.recv_timeout(Duration::from_secs(2));

    let journal = journal.lock().map(|mut j| std::mem::take(&mut j.lines)).unwrap_or_default();
    let mut result = RunResult {
        state: RunState::Finished,
        changes: std::mem::take(&mut s.changes),
        rejected: std::mem::take(&mut s.rejected),
        journal,
        failure: None,
        return_value: Value::Null,
        applied_live: s.applied_live,
        empty_dir_candidates: std::mem::take(&mut s.empty_dir_candidates),
        python_version: s.python_version.take(),
        duration: Duration::ZERO,
    };
    match (stop, s.end.take()) {
        (Some(Stop::Timeout), _) => {
            result.state = RunState::TimedOut;
            result.failure = Some(ScriptFailure {
                kind: "ComicRust".into(),
                message: format!(
                    "délai maximum dépassé ({} s) : script arrêté",
                    s.opts.timeout.map(|d| d.as_secs()).unwrap_or_default()
                ),
                traceback: String::new(),
            });
        }
        (Some(Stop::Cancel), end) => {
            result.state = RunState::Cancelled;
            // Le script a pu se terminer normalement juste avant l'annulation.
            if let Some((RunState::Finished, _, v)) = end {
                result.state = RunState::Finished;
                result.return_value = v;
            }
        }
        (Some(Stop::Protocol), _) => {
            result.state = RunState::Failed;
            result.failure = Some(ScriptFailure {
                kind: "ComicRust".into(),
                message: s.protocol_error.take().unwrap_or_else(|| "dialogue avec Python rompu".into()),
                traceback: String::new(),
            });
        }
        (None, Some((state, failure, value))) => {
            result.state = state;
            result.failure = failure;
            result.return_value = value;
        }
        (None, None) => {
            result.state = RunState::Failed;
            let code = status.map(|c| c.to_string()).unwrap_or_else(|| "?".into());
            let detail = if s.hello { "" } else { " avant même de démarrer (Python est-il complet ?)" };
            result.failure = Some(ScriptFailure {
                kind: "ComicRust".into(),
                message: format!("Python s'est arrêté sans réponse{detail} (code {code}) ; voir le journal"),
                traceback: String::new(),
            });
        }
    }
    if let Some(f) = &result.failure {
        let text = if f.traceback.is_empty() { f.to_string() } else { f.traceback.trim_end().to_string() };
        result.journal.push(JournalLine { kind: JournalKind::Error, text });
    }
    Ok(result)
}

/// Job Object Windows `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` contenant `child` : tous ses
/// processus (sous-processus du script compris, créés après l'affectation) sont tués quand
/// le handle est fermé (`Drop`). `None` si le système refuse (le processus reste alors
/// géré comme ailleurs : annulation puis `kill`).
#[cfg(windows)]
struct KillOnCloseJob(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for KillOnCloseJob {
    fn drop(&mut self) {
        // SAFETY : handle obtenu de CreateJobObjectW, fermé une seule fois.
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

#[cfg(windows)]
fn kill_on_close_job(child: &Child) -> Option<KillOnCloseJob> {
    use std::os::windows::io::AsRawHandle;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    // SAFETY : appels Win32 sur des handles valides (le job créé ici, le processus enfant
    // encore vivant tant que `child` existe) ; la structure vit pendant l'appel.
    unsafe {
        let job = KillOnCloseJob(CreateJobObjectW(None, PCWSTR::null()).ok()?);
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
        .ok()?;
        AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())).ok()?;
        Some(job)
    }
}

/// Le processus lancé : Python, ou le lanceur qui l'enferme.
struct Processus {
    child: Child,
    lanceur: bool,
    /// Fin demandée au lanceur (`SIGTERM`) à cet instant.
    prie: Option<Instant>,
}

/// Temps laissé au lanceur pour tuer les processus du script.
const DELAI_LANCEUR: Duration = Duration::from_secs(5);

impl Processus {
    fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
        self.child.try_wait()
    }

    /// Arrêt forcé, à rappeler tant que le processus vit. Un lanceur est d'abord prié de tuer lui-même tous
    /// les processus du script : le tuer d'un coup les laisserait orphelins.
    fn kill(&mut self) {
        #[cfg(target_os = "linux")]
        if self.lanceur {
            match self.prie {
                None => {
                    self.prie = Some(Instant::now());
                    // SAFETY : processus fils non encore récupéré (`try_wait`), son numéro n'a pas pu être
                    // réattribué.
                    unsafe { libc::kill(self.child.id() as libc::pid_t, libc::SIGTERM) };
                    return;
                }
                Some(t) if t.elapsed() < DELAI_LANCEUR => return,
                Some(_) => {}
            }
        }
        let _ = (self.lanceur, self.prie, DELAI_LANCEUR);
        let _ = self.child.kill();
    }
}

/// Attend la fin du processus pendant `grace`, puis le tue. Code de sortie si connu.
fn wait_or_kill(child: &mut Processus, grace: Duration) -> Option<i32> {
    let deadline = Instant::now() + grace;
    loop {
        match child.try_wait() {
            Ok(Some(st)) => return st.code(),
            Ok(None) => {
                if Instant::now() >= deadline {
                    child.kill();
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => return None,
        }
    }
}

impl Session {
    fn log(&self, kind: JournalKind, text: String) {
        journaliser(&self.journal, &*self.host, kind, text);
    }

    fn send(&mut self, v: &Value) {
        let Some(stdin) = self.stdin.as_mut() else { return };
        let mut line = serde_json::to_vec(v).unwrap_or_default();
        line.push(b'\n');
        if stdin.write_all(&line).and_then(|_| stdin.flush()).is_err() {
            self.stdin = None;
        }
    }

    /// Boucle principale ; renvoie la raison d'un arrêt imposé.
    fn main_loop(&mut self, rx: &Receiver<Ev>, child: &mut Processus, cancel: &AtomicBool) -> Option<Stop> {
        let started = Instant::now();
        let mut stop: Option<Stop> = None;
        let mut stop_at: Option<Instant> = None;
        let mut end_at: Option<Instant> = None;
        // Arrêt forcé : instant où le processus a été vu terminé.
        let mut exited_at: Option<Instant> = None;
        loop {
            // Arrêt demandé ou délai dépassé : annulation polie, puis arrêt forcé.
            if stop.is_none() && self.end.is_none() {
                if cancel.load(Ordering::SeqCst) {
                    stop = Some(Stop::Cancel);
                } else if self.opts.timeout.is_some_and(|t| started.elapsed().saturating_sub(self.host_time) > t) {
                    stop = Some(Stop::Timeout);
                } else if !self.hello && started.elapsed() > self.opts.start_timeout {
                    self.protocol_error = Some("Python ne répond pas au démarrage".into());
                    stop = Some(Stop::Protocol);
                }
                if let Some(st) = stop {
                    stop_at = Some(Instant::now());
                    if st == Stop::Protocol {
                        child.kill();
                    } else {
                        self.send(&json!({"t": "cancel"}));
                    }
                }
            }
            let forced = stop_at.is_some_and(|t| t.elapsed() > self.opts.grace)
                || end_at.is_some_and(|t| t.elapsed() > self.opts.grace);
            if forced {
                child.kill();
            }
            // Processus terminé (fin normale, plantage, arrêt forcé) mais canal jamais fermé : un
            // processus fils (créé par `os.fork()`, par exemple) en garde une copie. On
            // n'attend pas la fin du flux au-delà du délai de grâce (messages déjà écrits lus
            // entre-temps).
            if exited_at.is_none() && child.try_wait().ok().flatten().is_some() {
                exited_at = Some(Instant::now());
            }
            if exited_at.is_some_and(|t| t.elapsed() > self.opts.grace) {
                return stop;
            }
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(Ev::Line(line)) => {
                    let debut = Instant::now();
                    let traite = self.handle(&line);
                    self.host_time += debut.elapsed();
                    let traite = traite.and_then(|()| {
                        if self.retenus > MAX_CHANGES_BYTES {
                            return Err("trop de données demandées par le script : script arrêté".into());
                        }
                        Ok(())
                    });
                    if let Err(e) = traite {
                        self.protocol_error = Some(e);
                        child.kill();
                        return Some(Stop::Protocol);
                    }
                    if self.end.is_some() && end_at.is_none() {
                        end_at = Some(Instant::now());
                        // Plus rien à dire au script : stdin fermé.
                        self.stdin = None;
                    }
                }
                Ok(Ev::TooLong) => {
                    self.protocol_error = Some(format!(
                        "message du script trop gros (plus de {} octets) : script arrêté",
                        self.opts.max_message_bytes
                    ));
                    child.kill();
                    return Some(Stop::Protocol);
                }
                Ok(Ev::Eof) | Err(RecvTimeoutError::Disconnected) => return stop,
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.poll_choose();
        }
    }

    /// Liste de choix aux vignettes chargées après coup : lignes attendues transmises au
    /// script, réponse envoyée dès que l'interface l'a donnée.
    fn poll_choose(&mut self) {
        let Some(lc) = &self.live_choose else { return };
        let id = lc.id;
        let wants: Vec<usize> = self.host.choose_wants().into_iter().filter(|&i| lc.spec.is_lazy(i)).collect();
        let answer = match lc.answer.try_recv() {
            Ok(a) => Some(a),
            Err(TryRecvError::Disconnected) => Some(None),
            Err(TryRecvError::Empty) => None,
        };
        for i in wants {
            self.send(&json!({"t": "choose_want", "id": id, "index": i}));
        }
        if let Some(picked) = answer {
            let lc = self.live_choose.take().expect("liste de choix ouverte");
            let value = choose_answer(&lc.spec, picked);
            self.send(&json!({"t": "reply", "id": id, "ok": true, "value": value}));
        }
    }

    /// Demande `choose` : réponse tout de suite (`Some`), ou plus tard pour une liste aux
    /// vignettes chargées après coup (`None` : fenêtre ouverte dans un autre fil, réponse
    /// envoyée par [`poll_choose`](Session::poll_choose)).
    fn choose(&mut self, id: u64, p: &Map<String, Value>) -> Result<Option<Value>, String> {
        let spec = ChooseSpec::parse(p).map_err(|e| format!("liste de choix : {e}"))?;
        if !self.ctx.interactive {
            self.log(
                JournalKind::Info,
                format!("liste de choix « {} » non affichée : script sans interface (None)", spec.title),
            );
            return Ok(Some(Value::Null));
        }
        if spec.lazy.is_empty() {
            let picked = self.host.choose(&spec);
            return Ok(Some(choose_answer(&spec, picked)));
        }
        if self.live_choose.is_some() {
            return Err("liste de choix : une autre liste est déjà ouverte".into());
        }
        let spec = Arc::new(spec);
        let (tx, rx) = mpsc::channel();
        let (host, s2) = (self.host.clone(), spec.clone());
        std::thread::Builder::new()
            .name("comicrust-script-choix".into())
            .spawn(move || {
                let _ = tx.send(host.choose(&s2));
            })
            .map_err(|e| format!("liste de choix : {e}"))?;
        self.live_choose = Some(LiveChoose { id, spec, answer: rx, total: 0 });
        Ok(None)
    }

    /// Traite un message du script. `Err` = protocole rompu.
    fn handle(&mut self, line: &[u8]) -> Result<(), String> {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.iter().all(u8::is_ascii_whitespace) {
            return Ok(());
        }
        let msg: FromScript = serde_json::from_slice(line).map_err(|e| format!("message illisible du script : {e}"))?;
        match msg {
            FromScript::Hello { protocol, python } => {
                if protocol != PROTOCOL_VERSION {
                    let age = if protocol < PROTOCOL_VERSION { "plus ancien" } else { "plus récent" };
                    return Err(format!(
                        "module Python comicrust {age} que ComicRust (protocole {protocol}, {PROTOCOL_VERSION} \
                         attendu) : un autre fichier comicrust.py est-il importé à la place de celui de ComicRust ?"
                    ));
                }
                self.hello = true;
                self.python_version = Some(python);
                let settings = self.host.load_settings(&self.entry.settings_key());
                let lib_dirs: Vec<String> = self
                    .opts
                    .lib_dirs
                    .iter()
                    .cloned()
                    .chain(self.opts.scripts_dir.iter().map(|d| d.join("lib")))
                    .filter(|d| d.is_dir())
                    .map(|d| d.display().to_string())
                    .collect();
                let run = json!({
                    "t": "run",
                    "protocol": PROTOCOL_VERSION,
                    "version": env!("CARGO_PKG_VERSION"),
                    "script": self.entry.file.display().to_string(),
                    "function": self.entry.function,
                    "name": self.entry.name,
                    "hook": self.ctx.hook.name(),
                    "book_ids": self.ctx.book_ids,
                    "interactive": self.ctx.interactive,
                    "live": self.ctx.live,
                    "read_only_reason": self.host.motif_lecture_seule(),
                    "args": self.ctx.args,
                    "settings": settings,
                    "fields": {
                        "editable": &*EDITABLE_FIELDS,
                        "read_only": &*READ_ONLY_FIELDS,
                        "custom_prefix": crate::edit::CUSTOM_VALUE_PREFIX,
                    },
                    "lib_dirs": lib_dirs,
                });
                self.send(&run);
            }
            FromScript::Req { id, m, params } => {
                if !self.hello {
                    return Err("demande avant la présentation".into());
                }
                let result = if m == "choose" {
                    match self.choose(id, &params) {
                        Ok(Some(v)) => Ok(v),
                        // Réponse plus tard (vignettes chargées après coup).
                        Ok(None) => return Ok(()),
                        Err(e) => Err(e),
                    }
                } else {
                    self.request(&m, &params)
                };
                let reply = match result {
                    Ok(value) => json!({"t": "reply", "id": id, "ok": true, "value": value}),
                    Err(error) => json!({"t": "reply", "id": id, "ok": false, "error": error}),
                };
                self.send(&reply);
            }
            FromScript::Log { level, text } => {
                let kind = match level.as_str() {
                    "warning" => JournalKind::Warning,
                    "error" => JournalKind::Error,
                    _ => JournalKind::Info,
                };
                for l in text.lines() {
                    self.log(kind, l.to_string());
                }
            }
            FromScript::Progress { fraction, text, detail, image } => {
                let f = fraction.filter(|f| f.is_finite()).map(|f| f.clamp(0.0, 1.0) as f32);
                self.host.progress(f, &text);
                match ProgressDetails::parse(detail, image.as_ref()) {
                    Ok(d) if d.is_empty() => {}
                    Ok(d) => self.host.progress_details(&d),
                    Err(e) => self.log(JournalKind::Warning, format!("progression : {e}")),
                }
            }
            FromScript::ChooseImage { id, index, image } => {
                // Liste déjà fermée (image envoyée juste avant la réponse) : ignorée.
                let Some(lc) = self.live_choose.as_mut().filter(|lc| lc.id == id) else { return Ok(()) };
                match lc.spec.read_lazy_image(index, &image, &mut lc.total) {
                    Ok(img) => self.host.choose_image(index, img),
                    Err(e) => {
                        self.log(JournalKind::Warning, format!("liste de choix : {e}"));
                        self.host.choose_image(index, None);
                    }
                }
            }
            FromScript::Done { value } => self.end = Some((RunState::Finished, None, value)),
            FromScript::Error { kind, message, traceback } => {
                self.end = Some((RunState::Failed, Some(ScriptFailure { kind, message, traceback }), Value::Null))
            }
            FromScript::Cancelled => self.end = Some((RunState::Cancelled, None, Value::Null)),
        }
        Ok(())
    }

    fn request(&mut self, method: &str, p: &Map<String, Value>) -> Result<Value, String> {
        match method {
            "books" => {
                let ids = id_list(p)?;
                if ids.len() > MAX_BOOKS_PER_REQUEST {
                    return Err(format!("au plus {MAX_BOOKS_PER_REQUEST} livres par demande"));
                }
                if let Some(bad) = ids.iter().find(|id| !self.allowed.contains(*id)) {
                    return Err(format!("livre {bad} hors du contexte du script"));
                }
                Ok(Value::Array(self.host.books(&ids)))
            }
            "library_ids" => Ok(json!(self.library_ids()?.0)),
            "library_books" => {
                let ids = id_list(p)?;
                if ids.len() > MAX_BOOKS_PER_REQUEST {
                    return Err(format!("au plus {MAX_BOOKS_PER_REQUEST} livres par demande"));
                }
                self.library_ids()?;
                let library = &self.library.as_ref().expect("identifiants lus").1;
                if let Some(bad) = ids.iter().find(|id| !library.contains(*id) && !self.allowed.contains(*id)) {
                    return Err(format!("livre {bad} absent de la bibliothèque"));
                }
                Ok(Value::Array(self.host.books(&ids)))
            }
            "applied_renames" => Ok(self.host.applied_renames(&self.entry.settings_key())),
            "ask" => {
                let kind = match p.get("kind").and_then(Value::as_str).unwrap_or("text") {
                    "choice" => QuestionKind::Choice,
                    "confirm" => QuestionKind::Confirm,
                    _ => QuestionKind::Text,
                };
                let q = Question {
                    kind,
                    text: p.get("question").and_then(Value::as_str).unwrap_or_default().to_string(),
                    default: p.get("default").cloned().unwrap_or(Value::Null),
                    choices: p
                        .get("choices")
                        .and_then(Value::as_array)
                        .map(|a| {
                            a.iter().map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string())).collect()
                        })
                        .unwrap_or_default(),
                    secret: p.get("secret").and_then(Value::as_bool).unwrap_or(false),
                };
                let answer = if self.ctx.interactive { self.host.ask(&q) } else { None };
                let valid = match (&answer, kind) {
                    (Some(Value::String(_)), QuestionKind::Text) => true,
                    (Some(Value::String(s)), QuestionKind::Choice) => q.choices.contains(s),
                    (Some(Value::Bool(_)), QuestionKind::Confirm) => true,
                    _ => false,
                };
                Ok(if valid { answer.unwrap_or_default() } else { q.default })
            }
            "message" => {
                let text = p.get("text").and_then(Value::as_str).unwrap_or_default();
                if self.ctx.interactive {
                    self.host.message(text);
                } else {
                    self.log(JournalKind::Info, text.to_string());
                }
                Ok(Value::Null)
            }
            "changes" => self.changes(p),
            "empty_dir_candidates" => self.empty_dir_candidates(p),
            "form" => {
                let spec = FormSpec::parse(p).map_err(|e| format!("formulaire : {e}"))?;
                if !self.ctx.interactive {
                    self.log(
                        JournalKind::Info,
                        format!("formulaire « {} » non affiché : script sans interface (None)", spec.title),
                    );
                    return Ok(Value::Null);
                }
                let Some(answer) = self.host.form(&spec) else { return Ok(Value::Null) };
                match spec.check_button(&answer.button) {
                    Ok(true) => Ok(json!({"button": answer.button, "values": spec.sanitize(&answer.values)})),
                    Ok(false) => Ok(Value::Null),
                    Err(e) => Err(format!("formulaire : {e}")),
                }
            }
            "open_url" => {
                let url = check_url(p.get("url").and_then(Value::as_str).unwrap_or_default())?;
                if !self.ctx.interactive {
                    self.log(JournalKind::Info, format!("adresse non ouverte (script sans interface) : {url}"));
                    return Ok(Value::Bool(false));
                }
                Ok(Value::Bool(self.host.open_url(&url)))
            }
            "clipboard_set" => {
                let text = p.get("text").and_then(Value::as_str).unwrap_or_default();
                if text.len() > MAX_CLIPBOARD {
                    return Err(format!("texte trop long pour le presse-papiers (plus de {MAX_CLIPBOARD} octets)"));
                }
                if !self.ctx.interactive {
                    self.log(JournalKind::Info, "presse-papiers non modifié : script sans interface".into());
                    return Ok(Value::Bool(false));
                }
                Ok(Value::Bool(self.host.clipboard_set(text)))
            }
            "save_settings" => {
                let values = p.get("values").and_then(Value::as_object).cloned().unwrap_or_default();
                let secret = p
                    .get("secret")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
                    .unwrap_or_default();
                let settings = ScriptSettings { values, secret };
                self.host.save_settings(&self.entry.settings_key(), &settings).map(|_| Value::Null)
            }
            other => Err(format!("demande inconnue « {other} »")),
        }
    }

    /// Identifiants de toute la bibliothèque (demandés une fois à l'hôte, dans son ordre).
    fn library_ids(&mut self) -> Result<&(Vec<String>, HashSet<String>), String> {
        if self.library.is_none() {
            let ids = self.host.library_ids().ok_or("lecture de toute la bibliothèque non prise en charge ici")?;
            let set = ids.iter().cloned().collect();
            self.library = Some((ids, set));
        }
        Ok(self.library.as_ref().expect("identifiants lus"))
    }

    fn changes(&mut self, p: &Map<String, Value>) -> Result<Value, String> {
        let items = p.get("items").and_then(Value::as_array).ok_or("liste « items » attendue")?;
        let mut accepted = Vec::new();
        let mut rejected = Vec::new();
        let mut traduits = 0usize;
        for (index, raw) in items.iter().enumerate() {
            self.retenus += taille_json(raw);
            match self.check_change(raw).map(|c| self.traduire(c, &mut traduits)) {
                Ok(c) if self.changes.len() + accepted.len() < MAX_CHANGES => accepted.push(c),
                Ok(_) => rejected.push((index, "trop de modifications pour une exécution".to_string())),
                Err(reason) => rejected.push((index, reason)),
            }
        }
        if traduits > 0 {
            self.log(JournalKind::Info, format!("traduction automatique : {traduits} texte(s) traduit(s)"));
        }
        for (index, reason) in &rejected {
            self.log(JournalKind::Warning, format!("modification refusée : {reason}"));
            if self.rejected.len() >= MAX_REJECTED {
                continue;
            }
            self.rejected.push(RejectedChange { item: items[*index].clone(), reason: reason.clone() });
        }
        let mut live_error = Value::Null;
        if self.ctx.live && !accepted.is_empty() {
            match self.host.apply_live(&accepted) {
                Ok(()) => self.applied_live = true,
                Err(e) => {
                    self.log(JournalKind::Error, format!("application des modifications : {e}"));
                    live_error = Value::String(e);
                }
            }
        }
        let n = accepted.len();
        self.changes.extend(accepted);
        Ok(json!({
            "accepted": n,
            "rejected": rejected.iter().map(|(i, r)| json!({"index": i, "reason": r})).collect::<Vec<_>>(),
            "live_error": live_error,
        }))
    }

    /// `empty_dir_candidates` : dossiers à supprimer après l'application, s'ils sont vides
    /// (liste cumulée, sans doublon). Rien n'est touché ici : l'hôte revérifie après coup.
    fn empty_dir_candidates(&mut self, p: &Map<String, Value>) -> Result<Value, String> {
        let dirs = p.get("dirs").and_then(Value::as_array).ok_or("liste « dirs » attendue")?;
        let mut accepted = 0usize;
        for d in dirs {
            let Some(d) = d.as_str().map(str::trim) else { continue };
            if d.is_empty() || d.len() > 4096 || d.contains('\0') {
                continue;
            }
            if self.empty_dir_candidates.len() >= MAX_EMPTY_DIR_CANDIDATES {
                self.log(JournalKind::Warning, "trop de dossiers candidats à la suppression : liste tronquée".into());
                break;
            }
            if !self.empty_dir_candidates.iter().any(|x| x == d) {
                self.empty_dir_candidates.push(d.to_string());
                accepted += 1;
            }
        }
        Ok(json!({ "accepted": accepted }))
    }

    /// Passe un texte libre écrit par le script par la traduction automatique de l'hôte. Le texte
    /// d'origine est gardé si l'hôte ne traduit pas, échoue, ou rend une valeur que la
    /// validation refuserait. Ni le texte ni les clés d'accès ne vont au journal.
    fn traduire(&self, c: ScriptChange, traduits: &mut usize) -> ScriptChange {
        let ScriptChange::SetField { book_id, field, value } = c else { return c };
        let texte = match &value {
            Value::String(t) if TRANSLATABLE_FIELDS.contains(&field.as_str()) && !t.trim().is_empty() => t.clone(),
            _ => return ScriptChange::SetField { book_id, field, value },
        };
        match self.host.translate_field(&field, &texte) {
            Ok(Some(t)) if t != texte => {
                let neuf = Value::String(t);
                if crate::edit::validate(&super::field_edit(&book_id, &field, &neuf)).is_ok() {
                    *traduits += 1;
                    return ScriptChange::SetField { book_id, field, value: neuf };
                }
                self.log(
                    JournalKind::Warning,
                    format!("traduction de « {field} » refusée par la validation : texte d'origine gardé"),
                );
            }
            Ok(_) => {}
            Err(e) => self.log(
                JournalKind::Warning,
                format!("traduction de « {field} » impossible ({e}) : texte d'origine gardé"),
            ),
        }
        ScriptChange::SetField { book_id, field, value }
    }

    fn check_change(&self, raw: &Value) -> Result<ScriptChange, String> {
        let item: ChangeItem = serde_json::from_value(raw.clone()).map_err(|e| format!("demande illisible : {e}"))?;
        let book = match &item {
            ChangeItem::Set { book, .. } | ChangeItem::Rename { book, .. } | ChangeItem::WriteInfo { book } => book,
        };
        if !self.allowed.contains(book) {
            return Err(format!("livre {book} hors du contexte du script"));
        }
        Ok(match item {
            ChangeItem::Set { book, field, value } => {
                let custom = field.starts_with(crate::edit::CUSTOM_VALUE_PREFIX);
                if !custom && !EDITABLE_FIELDS.contains(&field.as_str()) {
                    return Err(if READ_ONLY_FIELDS.contains(&field.as_str()) {
                        format!("champ « {field} » non modifiable")
                    } else {
                        format!("champ inconnu « {field} »")
                    });
                }
                if matches!(value, Value::Array(_) | Value::Object(_)) {
                    return Err(format!("valeur de « {field} » : texte, nombre, booléen ou None attendu"));
                }
                // Même validation que l'application des modifications : une valeur refusée
                // l'est tout de suite (journal du script), pas seulement à l'aperçu.
                crate::edit::validate(&super::field_edit(&book, &field, &value)).map_err(|e| e.message)?;
                ScriptChange::SetField { book_id: book, field, value }
            }
            ChangeItem::Rename { book, path } => {
                let path = path.trim().to_string();
                if path.is_empty() || path.len() > 4096 || path.contains('\0') {
                    return Err("nouveau chemin vide ou invalide".into());
                }
                ScriptChange::Rename { book_id: book, new_path: path }
            }
            ChangeItem::WriteInfo { book } => ScriptChange::WriteInfo { book_id: book },
        })
    }
}
