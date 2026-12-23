//! Famille « themes » : thèmes CSS de l'utilisateur (`data\themes`). Contrat : `docs/tauri/ipc-themes.md`.
//! La logique (testée sans Tauri) est dans [`crate::themes`] ; ici, une définition par commande.
//! Serveur web ([`hote`] déclaré) : thèmes livrés servis sans copie ([`crate::themes_integres`]).

use super::macros::{commande, tranche};
use super::services::DossierData;
use crate::{hote, portable, themes, themes_integres};

commande! {
    /// Thèmes disponibles dans `data\themes` (les thèmes livrés manquants sont recopiés d'abord,
    /// pour qu'un fichier supprimé par erreur revienne).
    lister_themes(data: &DossierData;) -> Result<Vec<themes::ThemeInfo>, String>
    // `ecrit` : la recopie des thèmes livrés écrit dans `data\themes`.
    { famille: "themes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        let dossier = portable::dossier_themes(&data.0);
        if hote::declare() {
            return themes_integres::lister_themes(&dossier).map_err(|e| e.to_string());
        }
        themes::installer_themes_livres(&dossier).map_err(|e| e.to_string())?;
        themes::lister_themes(&dossier).map_err(|e| e.to_string())
    }
}

commande! {
    /// CSS assaini d'un thème et ses avertissements (le front injecte le CSS dans la page).
    charger_theme(data: &DossierData; id: String) -> Result<themes::ThemeCharge, String>
    { famille: "themes", ecrit: false, local: false, mode: async, chemins: [] }
    {
        let dossier = portable::dossier_themes(&data.0);
        let r = if hote::declare() { themes_integres::charger_theme(&dossier, &id) } else { themes::charger_theme(&dossier, &id) };
        r.map_err(|e| e.to_string())
    }
}

commande! {
    /// Importe un thème (CSS validé et assaini) sous un identifiant libre ; n'écrase jamais un fichier.
    importer_theme(data: &DossierData; nom: String, css: String) -> Result<themes::ThemeInfo, String>
    { famille: "themes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        themes::importer_theme(&portable::dossier_themes(&data.0), &nom, &css).map_err(|e| e.to_string())
    }
}

commande! {
    /// CSS assaini d'un thème, avec un en-tête de commentaire, pour l'exporter.
    exporter_theme(data: &DossierData; id: String) -> Result<String, String>
    { famille: "themes", ecrit: false, local: false, mode: async, chemins: [] }
    {
        let dossier = portable::dossier_themes(&data.0);
        let r = if hote::declare() { themes_integres::exporter_theme(&dossier, &id) } else { themes::exporter_theme(&dossier, &id) };
        r.map_err(|e| e.to_string())
    }
}

commande! {
    /// Supprime un thème (refusé pour un thème livré).
    supprimer_theme(data: &DossierData; id: String) -> Result<(), String>
    { famille: "themes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        themes::supprimer_theme(&portable::dossier_themes(&data.0), &id).map_err(|e| e.to_string())
    }
}

commande! {
    /// Recopie les thèmes livrés ; un fichier différent est conservé en `<id>.css.avant`.
    reinitialiser_themes_livres(data: &DossierData;) -> Result<Vec<String>, String>
    { famille: "themes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        let dossier = portable::dossier_themes(&data.0);
        let r = if hote::declare() { themes_integres::reinitialiser_themes_livres(&dossier) } else { themes::reinitialiser_themes_livres(&dossier) };
        r.map_err(|e| e.to_string())
    }
}

commande! {
    /// Ouvre `data\themes` dans l'explorateur de fichiers.
    reveler_dossier_themes(data: &DossierData;) -> Result<(), String>
    // `local` : explorateur du poste, sans objet pour un serveur.
    { famille: "themes", ecrit: false, local: true, mode: async, chemins: [] }
    {
        themes::reveler_dossier(&portable::dossier_themes(&data.0))
    }
}

tranche!(
    lister_themes,
    charger_theme,
    importer_theme,
    exporter_theme,
    supprimer_theme,
    reinitialiser_themes_livres,
    reveler_dossier_themes
);
