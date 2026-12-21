//! Commandes IPC de la traduction automatique des textes des scripts (`docs/tauri/ipc-traduction.md`).
//! Compilé avec la feature `app` seulement ; la logique (testée sans Tauri) est dans `traduction.rs`
//! et `reglages.rs`. Les clés d'API entrent par ces commandes mais n'en ressortent **jamais**.

use crate::biblio::Biblio;
use crate::reglages::{self, ReglagesTraduction, ReglagesTraductionComplets};
use crate::traduction::{self, Service};
use serde::Deserialize;

/// Partie « options » envoyée par l'interface (les clés voyagent à part).
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EntreeTraduction {
    pub actif: Option<bool>,
    pub service: Option<Service>,
}

/// Réglages de la traduction automatique, sans les clés (désactivée par défaut).
#[tauri::command(async)]
pub fn lire_reglages_traduction(biblio: tauri::State<'_, Biblio>) -> Result<ReglagesTraductionComplets, String> {
    reglages::lire_reglages_traduction(biblio.data())
}

/// Enregistre (fusionne) les réglages. Clé : absente = inchangée, chaîne vide = effacée, autre =
/// remplacée. Renvoie l'état à jour, sans clé.
#[tauri::command(async)]
pub fn enregistrer_reglages_traduction(
    biblio: tauri::State<'_, Biblio>,
    reglages: EntreeTraduction,
    cle_deepl: Option<String>,
    cle_google: Option<String>,
) -> Result<ReglagesTraductionComplets, String> {
    let m = ReglagesTraduction { actif: reglages.actif, service: reglages.service, cle_deepl, cle_google };
    reglages::enregistrer_reglages_traduction(biblio.data(), m)
}

/// Bouton « Tester la connexion » : traduit une phrase d'essai avec le service et la clé enregistrés.
#[tauri::command(async)]
pub fn tester_traduction(biblio: tauri::State<'_, Biblio>) -> Result<String, String> {
    let r = reglages::lire(biblio.data())?.traduction;
    let client = traduction::client(r.service.unwrap_or_default(), r.cle())?;
    traduction::tester(client)
}
