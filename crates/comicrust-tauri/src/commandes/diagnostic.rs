//! Famille « diagnostic » : fenêtre « À propos / Aide », diagnostic copiable, description de la
//! bibliothèque pour l'assistant rejouable, « Relire », « Copier les livres » et mesure de la mémoire
//! (`diagnostic_memoire`). Contrat : `docs/tauri/ipc-reglages-aide.md`. La logique (testée sans Tauri)
//! est dans [`crate::diagnostic`] et [`crate::memoire`].
//!
//! Aucune commande n'est `local` : toutes lisent des services et des fichiers du dossier de données,
//! sans fenêtre ni dialogue natif (le rapport de plantage et le journal JS sont dans « fenetre »).

use super::macros::{commande, tranche};
use crate::biblio::{Biblio, EtatBiblio, RequeteLivres, SourceBiblio};
use crate::diagnostic::{self, ConfigurationBiblio, InfosDiagnostic, SessionDiagnostic};
use crate::lecteur::Lecteur;
use crate::memoire::{self, DiagnosticMemoire, EtatCache};
use crate::reglages::Mode;
use comicrust_core::store::StoreConfig;

/// Ce que la session sait de la bibliothèque ouverte (mode, source, nombre de livres).
fn session(biblio: &Biblio) -> SessionDiagnostic {
    let source = match biblio.source() {
        SourceBiblio::Autonome(StoreConfig::MySql(_)) | SourceBiblio::ComicrackMysql(_) => "mysql",
        SourceBiblio::Autonome(_) => "sqlite",
        SourceBiblio::ComicrackXml => "xml",
        SourceBiblio::Aucune => "",
    };
    let mode = if source.is_empty() { None } else { biblio.mode() };
    SessionDiagnostic { mode, source: source.into(), nb_livres: biblio.base().ok().map(|b| b.len()) }
}

commande! {
    /// Informations de la fenêtre « À propos » : version, système, mode, chemins, état de PDFium.
    /// Aucun secret (jamais de mot de passe, d'identifiant ni de serveur MySQL).
    infos_diagnostic(biblio: &Biblio; ) -> Result<InfosDiagnostic, String>
    { famille: "diagnostic", ecrit: false, local: false, mode: async, chemins: [] }
    {
        Ok(diagnostic::collecter(biblio.data(), &session(biblio), diagnostic::etat_pdfium()))
    }
}

commande! {
    /// Texte « Copier les informations de diagnostic » (même contenu que la fenêtre, sans secret).
    texte_diagnostic(biblio: &Biblio; ) -> Result<String, String>
    { famille: "diagnostic", ecrit: false, local: false, mode: async, chemins: [] }
    {
        Ok(diagnostic::texte_diagnostic(&diagnostic::collecter(biblio.data(), &session(biblio), diagnostic::etat_pdfium())))
    }
}

commande! {
    /// Bibliothèque enregistrée (mode, fichier ComicRack, base SQLite) : préremplit l'assistant en mode
    /// « modification ». Ne crée ni ne modifie rien.
    configuration_biblio(biblio: &Biblio; ) -> Result<ConfigurationBiblio, String>
    { famille: "diagnostic", ecrit: false, local: false, mode: async, chemins: [] }
    {
        let mut c = diagnostic::configuration(biblio.data())?;
        // Compte restreint : la taille de la base trahirait les livres qu'il ne voit pas.
        c.base_sqlite_taille = c.base_sqlite_taille.filter(|_| !biblio.perimetre().est_restreint());
        if let Some(commune) = biblio.commune() {
            // Base commune du serveur : sans rapport avec les réglages du compte.
            let comicrack = commune.est_comicrack();
            c.mode = Some(if comicrack { Mode::Comicrack } else { Mode::Autonome });
            (c.comicrack_mysql, c.store_mysql) = (comicrack, !comicrack);
        }
        Ok(c)
    }
}

commande! {
    /// « ⟳ Relire » : recharge toute la bibliothèque depuis sa source (base SQLite, MySQL ou
    /// `ComicDb.xml`). Refusé pendant une analyse ou une opération d'édition.
    relire_bibliotheque(biblio: &Biblio; ) -> Result<EtatBiblio, String>
    { famille: "diagnostic", ecrit: false, local: false, mode: async, chemins: [] }
    {
        biblio.ouvrir()
    }
}

commande! {
    /// « 📋 Copier les livres » : rapport texte des livres affichés (série, numéro, volume, année, fichier).
    rapport_livres(biblio: &Biblio; requete: RequeteLivres, titre: String) -> Result<String, String>
    { famille: "diagnostic", ecrit: false, local: false, mode: async, chemins: [] }
    {
        diagnostic::rapport_livres(biblio, &requete, &titre)
    }
}

commande! {
    /// Mesure de la mémoire (lecture seule, autorisée au pilotage MCP) : processus principal et
    /// processus WebView2 enfants, nombre de livres, cache des pages et des couvertures. Protocole :
    /// `docs/tauri/memoire.md`.
    diagnostic_memoire(biblio: &Biblio, lecteur: &Lecteur; ) -> Result<DiagnosticMemoire, String>
    { famille: "diagnostic", ecrit: false, local: false, mode: async, chemins: [] }
    {
        let (octets, entrees) = lecteur.etat_cache();
        let nb_livres = session(biblio).nb_livres;
        Ok(memoire::diagnostic(&biblio.dossier_couvertures(), nb_livres, EtatCache { entrees, octets: octets as u64 }))
    }
}

tranche!(
    infos_diagnostic,
    texte_diagnostic,
    configuration_biblio,
    relire_bibliotheque,
    rapport_livres,
    diagnostic_memoire
);
