//! Protocole entre ComicRust et le processus Python : un objet JSON par ligne (UTF-8).
//!
//! Canaux :
//! - **stdin** du processus : ComicRust → script ;
//! - **sortie standard d'origine** (dupliquée par le module Python avant de rediriger
//!   `sys.stdout` vers stderr) : script → ComicRust ;
//! - **stderr** : journal libre du script (`print()`, tracebacks imprévus…).
//!
//! Déroulement :
//! 1. le script envoie `{"t":"hello","protocol":3,"python":"3.13.1"}` ; une autre version
//!    est refusée (module plus ancien ou plus récent que ComicRust) ;
//! 2. ComicRust répond `{"t":"run", "protocol":3, "script":…, "function":…, "hook":…,
//!    "book_ids":[…], "interactive":…, "live":…, "read_only_reason":…, "settings":{"values":{…},"secret":[…]},
//!    "fields":{"editable":[…],"read_only":[…]}, "lib_dirs":[…], "args":…}` ;
//! 3. pendant l'exécution, le script envoie des **demandes** `{"t":"req","id":N,"m":…}`
//!    auxquelles ComicRust répond `{"t":"reply","id":N,"ok":true,"value":…}` ou
//!    `{"t":"reply","id":N,"ok":false,"error":"…"}` :
//!    - `books` `{"ids":[…]}` → fiches JSON ([`book_json`](super::book_json)) ;
//!    - `library_ids` `{}` → identifiants de **toute** la bibliothèque (lecture seule ; les
//!      modifications restent limitées aux livres du contexte) ;
//!    - `library_books` `{"ids":[…]}` → fiches de livres de la bibliothèque (5 000 au plus
//!      par demande) ;
//!    - `applied_renames` `{}` → bilan des renommages réellement appliqués lors de la
//!      dernière application d'une exécution de ce script, ou `null`
//!      ([`AppliedRenames`](super::AppliedRenames)) ;
//!    - `ask` `{"kind":"text"|"choice"|"confirm","question":…,"default":…,"choices":[…]}` ;
//!    - `message` `{"text":…}` ;
//!    - `changes` `{"items":[{"op":"set","book":…,"field":…,"value":…},
//!      {"op":"rename","book":…,"path":…}, {"op":"write_info","book":…}]}` →
//!      `{"accepted":N,"rejected":[{"index":i,"reason":…}],"live_error":…}` ;
//!    - `empty_dir_candidates` `{"dirs":[…]}` → `{"accepted":N}` : dossiers à supprimer après
//!      l'application des renommages **s'ils sont alors vides** (v1.0.13). Simples candidats :
//!      l'hôte revérifie, demande confirmation et ne fait que des `rmdir` (voir
//!      [`super::dossiers_vides`]) ;
//!    - `save_settings` `{"values":{…},"secret":[…]}` ;
//!    - `form` `{"title":…,"message":…,"controls":[{"type":…,"key":…,…}],"buttons":[…],
//!      "cancel":…,"values":{…},"width":…}` → `{"button":…,"values":{…}}` ou `null`
//!      (annulé, arrêté, script sans interface) ; voir [`super::forms::FormSpec`] ;
//!    - `choose` `{"title":…,"columns":[…],"rows":[[…]],"images":[base64|null…],
//!      "multi":…,"default":…,"filter":…,"timeout":…,"lazy":[rangs],"on_demand":[rangs]}`
//!      → rang, liste de rangs ou `null`. Avec `lazy`/`on_demand` (vignettes chargées après
//!      coup), la fenêtre s'ouvre tout de suite ; tant que la réponse n'est pas partie, le
//!      script envoie `{"t":"choose_image","id":N,"index":i,"image":base64|""}` (N : numéro
//!      de la demande `choose`) et ComicRust lui signale les lignes attendues (survolées,
//!      choisies) par `{"t":"choose_want","id":N,"index":i}` ;
//!    - `open_url` `{"url":…}` → booléen (http/https seulement) ;
//!    - `clipboard_set` `{"text":…}` → booléen ;
//! 4. et des **notifications** sans réponse : `{"t":"log","level":…,"text":…}`,
//!    `{"t":"progress","fraction":0.5,"text":…,"detail":…,"image":base64}` (`detail` et
//!    `image` facultatifs : absents = inchangés ; image `""` = retirée) ;
//! 5. fin : `{"t":"done","value":…}`, `{"t":"error","type":…,"message":…,"traceback":…}`
//!    ou `{"t":"cancelled"}`.
//!
//! ComicRust peut envoyer à tout moment `{"t":"cancel"}` : `comicrust.cancelled()` devient
//! vrai tout de suite ; si le script n'a pas fini 1 s plus tard, le module lève
//! `KeyboardInterrupt` dans son fil principal ; sans réaction après le délai de grâce, le
//! processus est tué.

use serde::Deserialize;
use serde_json::{Map, Value};

/// Message reçu du script.
#[derive(Debug, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum FromScript {
    Hello {
        protocol: u32,
        #[serde(default)]
        python: String,
    },
    Req {
        id: u64,
        m: String,
        #[serde(flatten)]
        params: Map<String, Value>,
    },
    Log {
        #[serde(default)]
        level: String,
        #[serde(default)]
        text: String,
    },
    Progress {
        #[serde(default)]
        fraction: Option<f64>,
        #[serde(default)]
        text: String,
        #[serde(default)]
        detail: Option<String>,
        #[serde(default)]
        image: Option<Value>,
    },
    /// Vignette d'une liste de choix ouverte (demande `choose` numéro `id`), envoyée après
    /// coup ; `image` vide ou absente : pas d'image pour cette ligne.
    ChooseImage {
        id: u64,
        index: usize,
        #[serde(default)]
        image: Value,
    },
    Done {
        #[serde(default)]
        value: Value,
    },
    Error {
        #[serde(rename = "type", default)]
        kind: String,
        #[serde(default)]
        message: String,
        #[serde(default)]
        traceback: String,
    },
    Cancelled,
}

/// Élément d'une demande `changes`.
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ChangeItem {
    Set {
        book: String,
        field: String,
        #[serde(default)]
        value: Value,
    },
    Rename {
        book: String,
        path: String,
    },
    WriteInfo {
        book: String,
    },
}
