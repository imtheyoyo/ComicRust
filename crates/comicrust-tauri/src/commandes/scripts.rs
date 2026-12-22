//! Famille « scripts » : Scripts Python (contrat : docs/tauri/ipc-scripts.md, module [`crate::scripts`]).
//! Toutes les commandes sont `async` : une question du script bloque le fil du script, jamais l'IPC.
//! Les événements `script:*` et `scripts:auto` sont émis par le service `Scripts` lui-même, branché
//! sur l'`Emetteur` à l'assemblage (`services.rs`) : aucune commande n'émet directement.

use super::macros::{commande, tranche};
use crate::scripts::apercu::{Apercu as ApercuScript, Bilan as BilanScript};
use crate::scripts::{EtatScripts, Scripts};
use serde_json::{Map, Value};

commande! {
    /// État des scripts (Python, scripts découverts, automatismes, écriture autorisée).
    scripts_lister(scripts: &Scripts; ) -> Result<EtatScripts, String>
    { famille: "scripts", ecrit: false, local: false, mode: async, chemins: [] }
    {
        Ok(scripts.lister())
    }
}

commande! {
    /// Relit le dossier des scripts.
    scripts_recharger(scripts: &Scripts; ) -> Result<EtatScripts, String>
    { famille: "scripts", ecrit: false, local: false, mode: async, chemins: [] }
    {
        Ok(scripts.recharger())
    }
}

commande! {
    /// Active ou désactive un script.
    scripts_activer(scripts: &Scripts; id: String, actif: bool) -> Result<EtatScripts, String>
    { famille: "scripts", ecrit: true, local: false, mode: async, chemins: [] }
    {
        scripts.activer(&id, actif)
    }
}

commande! {
    /// Active ou coupe les automatismes (désactivés par défaut).
    scripts_auto(scripts: &Scripts; actif: bool) -> Result<EtatScripts, String>
    { famille: "scripts", ecrit: true, local: false, mode: async, chemins: [] }
    {
        scripts.regler_auto(actif)
    }
}

commande! {
    /// Lance un script depuis un menu ; rend l'identifiant de l'exécution.
    script_lancer(scripts: &Scripts; id: String, hook: String, ids: Option<Vec<String>>) -> Result<String, String>
    { famille: "scripts", ecrit: true, local: false, mode: async, chemins: [] }
    {
        scripts.lancer(&id, &hook, ids.unwrap_or_default())
    }
}

commande! {
    /// Réponse à une question, un message, un formulaire ou une liste de choix.
    script_repondre(scripts: &Scripts; run_id: String, req_id: u64, valeur: Option<Value>) -> Result<(), String>
    { famille: "scripts", ecrit: false, local: false, mode: async, chemins: [] }
    {
        scripts.repondre(&run_id, req_id, valeur.unwrap_or(Value::Null))
    }
}

commande! {
    /// Vignettes attendues d'une liste de choix (lignes survolées ou choisies).
    script_vignettes_voulues(scripts: &Scripts; run_id: String, req_id: u64, rangs: Vec<usize>) -> Result<(), String>
    { famille: "scripts", ecrit: false, local: false, mode: async, chemins: [] }
    {
        scripts.vignettes_voulues(&run_id, req_id, &rangs)
    }
}

commande! {
    /// Arrêt poli, puis forcé après 3 s.
    script_arreter(scripts: &Scripts; run_id: String) -> Result<(), String>
    { famille: "scripts", ecrit: false, local: false, mode: async, chemins: [] }
    {
        scripts.arreter(&run_id)
    }
}

commande! {
    /// Aperçu des modifications d'une exécution terminée.
    script_apercu(scripts: &Scripts; run_id: String) -> Result<ApercuScript, String>
    { famille: "scripts", ecrit: false, local: false, mode: async, chemins: [] }
    {
        scripts.apercu(&run_id)
    }
}

commande! {
    /// Applique les lignes choisies de l'aperçu (refusé en lecture seule).
    script_appliquer(scripts: &Scripts; run_id: String, cles: Vec<String>) -> Result<BilanScript, String>
    { famille: "scripts", ecrit: true, local: false, mode: async, chemins: [] }
    {
        scripts.appliquer(&run_id, &cles)
    }
}

commande! {
    /// Réponse à la proposition de supprimer les dossiers laissés vides (après `script_appliquer`) :
    /// `confirmer = false` conserve tout ; sinon `rmdir` seulement, jamais de fichier supprimé.
    script_dossiers_vides(scripts: &Scripts; run_id: String, confirmer: bool)
        -> Result<crate::scripts::apercu::ResultatDossiersVides, String>
    { famille: "scripts", ecrit: true, local: false, mode: async, chemins: [] }
    {
        scripts.dossiers_vides(&run_id, confirmer)
    }
}

commande! {
    /// Hook Editor de la fenêtre Infos : champs proposés dans `script:fin.champs`.
    script_hook_editeur(scripts: &Scripts; id: String, livre_id: String, champs: Option<Map<String, Value>>)
        -> Result<String, String>
    { famille: "scripts", ecrit: false, local: false, mode: async, chemins: [] }
    {
        scripts.hook_editeur(&id, &livre_id, &champs.unwrap_or_default())
    }
}

commande! {
    /// Réglages d'un script (valeurs secrètes masquées).
    script_reglages_lire(scripts: &Scripts; id: String) -> Result<Map<String, Value>, String>
    { famille: "scripts", ecrit: false, local: false, mode: async, chemins: [] }
    {
        scripts.reglages_lire(&id)
    }
}

commande! {
    /// Fusionne des réglages d'un script (une valeur secrète laissée masquée reste inchangée).
    script_reglages_ecrire(scripts: &Scripts; id: String, valeurs: Map<String, Value>)
        -> Result<Map<String, Value>, String>
    { famille: "scripts", ecrit: true, local: false, mode: async, chemins: [] }
    {
        scripts.reglages_ecrire(&id, &valeurs)
    }
}

tranche!(
    scripts_lister,
    scripts_recharger,
    scripts_activer,
    scripts_auto,
    script_lancer,
    script_repondre,
    script_vignettes_voulues,
    script_arreter,
    script_apercu,
    script_appliquer,
    script_dossiers_vides,
    script_hook_editeur,
    script_reglages_lire,
    script_reglages_ecrire,
);
