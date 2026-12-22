//! Famille « application » : informations générales et préférences d'affichage.
//! Les commandes de cette famille sont toutes dans le registre ; la logique est dans
//! [`crate::reglages`] et [`crate::infos_application`].

use super::macros::{commande, tranche};
use super::services::DossierData;
use crate::reglages::{self, PreferencesVue};
use crate::{infos_application, InfosApplication};

commande! {
    /// Version, dossier `data\` portable et dossiers dérivés.
    infos(data: &DossierData;) -> Result<InfosApplication, String>
    { famille: "application", ecrit: false, local: false, mode: sync, chemins: [] }
    {
        Ok(infos_application(&data.0))
    }
}

commande! {
    /// Préférences d'affichage mémorisées dans `data\comicrust-tauri.json` (section `vue`).
    lire_preferences_vue(data: &DossierData;) -> Result<PreferencesVue, String>
    { famille: "application", ecrit: false, local: false, mode: async, chemins: [] }
    {
        reglages::lire_preferences_vue(&data.0)
    }
}

commande! {
    /// Fusionne les champs fournis dans la section `vue` (écriture atomique) ; renvoie l'ensemble à
    /// jour. Les valeurs inconnues sont ignorées.
    enregistrer_preferences_vue(data: &DossierData; preferences: PreferencesVue) -> Result<PreferencesVue, String>
    { famille: "application", ecrit: true, local: false, mode: async, chemins: [] }
    {
        reglages::enregistrer_preferences_vue(&data.0, preferences)
    }
}

tranche!(infos, lire_preferences_vue, enregistrer_preferences_vue);
