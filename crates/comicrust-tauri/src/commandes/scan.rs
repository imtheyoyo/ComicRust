//! Famille « scan » : analyse des dossiers, arrêt, analyse automatique du démarrage et réglages
//! « Analyse et suivi » (`docs/tauri/ipc-scan.md`). La logique (testée sans Tauri) est dans
//! `biblio.rs` et `reglages.rs`.

// Nécessaire à l'enveloppe Tauri (hors du module de la commande) : fonction `app` seulement.
#[cfg(feature = "app")]
use super::emetteur::Emetteur;
use super::macros::{commande, tranche};
use crate::biblio::{self, Biblio};
use crate::reglages::{self, ReglagesAnalyse, ReglagesAnalyseComplets};
use crate::scripts::Scripts;
use comicrust_core::scripting::Hook;
use std::sync::Arc;

commande! {
    /// Lance l'analyse des dossiers et rend la main ; la suite arrive par les événements
    /// `scan-progression`, `scan-termine` et `scan-erreur`.
    lancer_scan(biblio: &Biblio, scripts: &Scripts, emetteur: &Emetteur;) -> Result<(), String>
    { famille: "scan", ecrit: true, local: false, mode: async, chemins: [] }
    {
        let (bib, sc, em) = (biblio.clone(), scripts.clone(), emetteur.clone());
        biblio.lancer_scan(Arc::new(move |evenement| {
            let (nom, charge) = evenement.pour_le_front();
            em.emettre(nom, charge);
            // Analyse qui a ajouté des livres : automatismes `NewBooks` des scripts.
            if let biblio::EvenementScan::Termine { ajoutes, .. } = &evenement {
                let ids = bib.prendre_ajoutes();
                if *ajoutes > 0 && !ids.is_empty() {
                    sc.declencher(Hook::NewBooks, ids);
                }
            }
        }))
    }
}

commande! {
    /// « Arrêter l'analyse » : vrai si une analyse était en cours. La suite (bilan partiel, fin) arrive
    /// par `scan-bilan` (`arretee` vrai) puis `scan-termine`.
    arreter_scan(biblio: &Biblio;) -> Result<bool, String>
    { famille: "scan", ecrit: false, local: false, mode: sync, chemins: [] }
    {
        Ok(biblio.arreter_scan())
    }
}

commande! {
    /// Analyse du démarrage : même événements que `lancer_scan`. Renvoie faux (sans erreur) quand elle
    /// n'a pas lieu : mode lié, hors ligne, sans dossier, ou désactivée dans les réglages.
    lancer_scan_auto(biblio: &Biblio, scripts: &Scripts, emetteur: &Emetteur;) -> Result<bool, String>
    { famille: "scan", ecrit: true, local: false, mode: async, chemins: [] }
    {
        let (bib, sc, em) = (biblio.clone(), scripts.clone(), emetteur.clone());
        biblio.lancer_scan_auto(Arc::new(move |evenement| {
            let (nom, charge) = evenement.pour_le_front();
            em.emettre(nom, charge);
            if let biblio::EvenementScan::Termine { ajoutes, .. } = &evenement {
                let ids = bib.prendre_ajoutes();
                if *ajoutes > 0 && !ids.is_empty() {
                    sc.declencher(Hook::NewBooks, ids);
                }
            }
        }))
    }
}

commande! {
    /// Réglages « Analyse et suivi » (valeurs par défaut appliquées).
    lire_reglages_analyse(biblio: &Biblio;) -> Result<ReglagesAnalyseComplets, String>
    { famille: "scan", ecrit: false, local: false, mode: async, chemins: [] }
    {
        reglages::lire_reglages_analyse(biblio.data())
    }
}

commande! {
    /// Enregistre (fusionne) les réglages « Analyse et suivi » ; renvoie l'ensemble à jour.
    enregistrer_reglages_analyse(biblio: &Biblio; reglages: ReglagesAnalyse) -> Result<ReglagesAnalyseComplets, String>
    { famille: "scan", ecrit: true, local: false, mode: async, chemins: [] }
    {
        reglages::enregistrer_reglages_analyse(biblio.data(), reglages)
    }
}

tranche!(lancer_scan, arreter_scan, lancer_scan_auto, lire_reglages_analyse, enregistrer_reglages_analyse);
