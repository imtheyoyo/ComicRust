//! Famille « fenetre » : nature d'un chemin déposé et rapport de plantage (logique dans
//! [`crate::fenetre`] et [`crate::plantage`]).
//!
//! **Restent en Tauri seul** (`cmd_fenetre.rs`, listés avec leur raison dans `tauri_seul.txt`) :
//! `definir_titre_fenetre` (fenêtre native), `lancement_initial` et `fichiers_transmis` (état de
//! lancement de la fenêtre principale : argument de la ligne de commande, lancements transmis).

use super::macros::{commande, tranche};
use super::services::DossierData;
use crate::fenetre::{self, GenreChemin};
use crate::plantage::{self, RapportPlantage};
use std::path::Path;

commande! {
    /// Nature d'un chemin déposé sur la fenêtre : `livre`, `dossier`, `liste` ou `absent`.
    classer_chemin(; chemin: String) -> Result<GenreChemin, String>
    { famille: "fenetre", ecrit: false, local: true, mode: async, chemins: [] }
    {
        Ok(fenetre::classer_chemin(Path::new(chemin.trim())))
    }
}

commande! {
    /// Rapports de plantage non vus (sessions précédentes), s'il y en a.
    lire_plantage(data: &DossierData;) -> Result<Option<RapportPlantage>, String>
    { famille: "fenetre", ecrit: false, local: false, mode: async, chemins: [] }
    {
        Ok(plantage::lire(&data.0))
    }
}

commande! {
    /// Les rapports ont été vus : une marque est ajoutée au journal (gardé), ils ne seront plus signalés.
    acquitter_plantage(data: &DossierData;) -> Result<(), String>
    { famille: "fenetre", ecrit: true, local: false, mode: async, chemins: [] }
    {
        plantage::acquitter(&data.0)
    }
}

commande! {
    /// Erreur JavaScript non rattrapée de la fenêtre : ajoutée au journal `data\plantage.txt` (tailles
    /// bornées, débit limité ; `false` : ignorée par la limitation).
    noter_erreur_js(data: &DossierData; erreur: plantage::ErreurJs) -> Result<bool, String>
    { famille: "fenetre", ecrit: true, local: false, mode: async, chemins: [] }
    {
        Ok(plantage::noter_erreur_js(&data.0, &erreur))
    }
}

commande! {
    /// « Ouvrir le rapport » : `data\plantage.txt` dans l'éditeur de texte associé (chemin fixe, aucun
    /// argument venu de la page). Sous Windows, `explorer.exe <fichier>` ; ailleurs, `xdg-open`.
    ouvrir_rapport_plantage(data: &DossierData;) -> Result<(), String>
    { famille: "fenetre", ecrit: false, local: true, mode: async, chemins: [] }
    {
        let p = plantage::chemin(&data.0);
        if !p.is_file() {
            return Err("aucun rapport de plantage".into());
        }
        let programme = if cfg!(windows) { "explorer" } else { "xdg-open" };
        std::process::Command::new(programme)
            .arg(&p)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(drop)
            .map_err(|e| format!("impossible d'ouvrir {} : {e}", p.display()))
    }
}

tranche!(classer_chemin, lire_plantage, acquitter_plantage, noter_erreur_js, ouvrir_rapport_plantage);
