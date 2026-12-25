//! Famille « traduction » : traduction automatique des textes des scripts
//! (`docs/tauri/ipc-traduction.md`). La logique (testée sans Tauri) est dans `traduction.rs` et
//! `reglages.rs` ; elle passe par le service des scripts, qui sait chiffrer les clés sur le serveur web. Les clés d'API entrent par ces commandes mais n'en ressortent **jamais**.

use super::macros::{commande, tranche};
use crate::reglages::{ReglagesTraduction, ReglagesTraductionComplets};
use crate::scripts::Scripts;
use crate::traduction::Service;
use serde::Deserialize;

/// Partie « options » envoyée par l'interface (les clés voyagent à part).
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EntreeTraduction {
    pub actif: Option<bool>,
    pub service: Option<Service>,
}

commande! {
    /// Réglages de la traduction automatique, sans les clés (désactivée par défaut).
    lire_reglages_traduction(scripts: &Scripts;) -> Result<ReglagesTraductionComplets, String>
    { famille: "traduction", ecrit: false, local: false, mode: async, chemins: [] }
    {
        scripts.traduction_lire()
    }
}

commande! {
    /// Enregistre (fusionne) les réglages. Clé : absente = inchangée, chaîne vide = effacée, autre =
    /// remplacée. Renvoie l'état à jour, sans clé.
    enregistrer_reglages_traduction(scripts: &Scripts; reglages: EntreeTraduction, cle_deepl: Option<String>, cle_google: Option<String>) -> Result<ReglagesTraductionComplets, String>
    { famille: "traduction", ecrit: true, local: false, mode: async, chemins: [] }
    {
        let m = ReglagesTraduction { actif: reglages.actif, service: reglages.service, cle_deepl, cle_google, ..Default::default() };
        scripts.traduction_enregistrer(m)
    }
}

commande! {
    /// Bouton « Tester la connexion » : traduit une phrase d'essai avec le service et la clé enregistrés.
    tester_traduction(scripts: &Scripts;) -> Result<String, String>
    { famille: "traduction", ecrit: false, local: false, mode: async, chemins: [] }
    {
        scripts.traduction_tester()
    }
}

tranche!(lire_reglages_traduction, enregistrer_reglages_traduction, tester_traduction);
