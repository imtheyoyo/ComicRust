//! ComicRust, version Tauri 2 : couche fine au-dessus de `comicrust-core`.
//!
//! Règle : **aucune logique métier ici ni dans le front**. Ce crate ne contient que
//! - l'emplacement portable des données ([`portable`]),
//! - les thèmes CSS de l'utilisateur ([`themes`]),
//! - la connexion MySQL ([`connexion`] : formulaire, test, base de ComicRust, source ComicRack saisie),
//! - la bibliothèque ([`biblio`] : ouverture, liste, détail, dossiers, scan ; [`couvertures`] ;
//!   [`tri`] ; [`reglages`]),
//! - le lecteur ([`lecteur`] : livres ouverts, pages du protocole `cr-page`, avancement ;
//!   [`avancement`] : mémoire locale de lecture),
//! - l'onglet Pages ([`pages_livre`] : pages d'un livre, opérations, vignettes) et la libération
//!   des fichiers avant écriture ([`liberation`]),
//! - l'édition ([`edition`] : infos des livres, ComicInfo.xml, conversion en CBZ, renommage),
//! - les listes ComicRack ([`listes`] : arbre, gestion, livres des listes de lecture ;
//!   [`listes_criteres`] : éditeur de listes intelligentes ; [`listes_cbl`] : import / export `.cbl`),
//! - les livres manquants ([`manquants`] : vérification des fichiers, liste « Livres manquants »,
//!   retrouver le fichier, chercher dans un dossier, retirer de la bibliothèque),
//! - le transfert de la bibliothèque ComicRack vers la base de ComicRust ([`transfert`]),
//! - la surveillance de la base et l'état hors ligne ([`surveillance`]),
//! - les scripts Python ([`scripts`] : hôte de scripts du cœur, aperçu, application, automatismes),
//! - la mise à jour intégrée depuis les releases `tauri-v*` ([`maj`]) et celle des scripts d'exemple
//!   seuls depuis la branche `main` ([`scripts_maj`]),
//! - l'aide et la configuration ([`diagnostic`] : À propos, diagnostic copiable sans secret, assistant
//!   rejouable, « Copier les livres »),
//! - les commandes IPC ([`commandes`] : une définition par commande, appelable sans fenêtre ; enveloppes
//!   Tauri dans le module `app`, fonction `app` uniquement) qui appellent `comicrust-core`.
//!
//! Le code sans dépendance à Tauri est compilé et testé partout (Linux compris) ; la fenêtre
//! n'est compilée qu'avec `--features app`.

pub mod avancement;
pub mod biblio;
/// Rangs de livres dans la vue (suivi de la sélection par identifiant, commande `rangs_vue`).
pub mod cmd_vue;
/// Couche de commandes neutre (registre, `Services`, `Emetteur`), sans dépendance à Tauri.
pub mod commandes;
pub mod commune;
pub mod connexion;
pub mod couvertures;
/// Cache de couvertures commun aux comptes du serveur web.
pub mod couvertures_communes;
pub mod deplacements;
pub mod diagnostic;
pub mod edition;
pub mod extraction;
pub mod fenetre;
pub mod fichier;
pub mod historique;
pub mod historique_fiches;
/// Nom et version du programme hôte (serveur web).
pub mod hote;
pub mod jauges;
pub mod lecteur;
pub mod lecture_compte;
pub mod lecture_etat;
pub mod liberation;
pub mod listes;
pub mod listes_cbl;
pub mod listes_criteres;
pub mod maj;
pub mod manquants;
pub mod memoire;
pub mod pages_livre;
pub mod plantage;
pub mod plantage_pile;
pub mod portable;
pub mod reglages;
pub mod scripts;
pub mod scripts_maj;
pub mod surveillance;
pub mod themes;
pub mod themes_css;
pub mod themes_integres;
pub mod traduction;
pub mod transfert;
pub mod tri;
pub mod urls;

#[cfg(test)]
mod tests_accessibilite;
#[cfg(test)]
mod tests_biblio;
#[cfg(test)]
mod tests_cible_evenement;
#[cfg(test)]
mod tests_connexion;
#[cfg(test)]
mod tests_diagnostic;
#[cfg(test)]
mod tests_formulaires;
#[cfg(test)]
mod tests_historique;
#[cfg(test)]
mod tests_historique_fiches;
#[cfg(test)]
mod tests_jauges;
#[cfg(test)]
mod tests_lecture_etat;
#[cfg(test)]
mod tests_listes;
#[cfg(test)]
mod tests_permissions;
#[cfg(test)]
mod tests_registre;
#[cfg(test)]
mod tests_scan;
#[cfg(test)]
mod tests_scripts;
#[cfg(test)]
mod tests_traduction;
#[cfg(test)]
mod tests_transfert;

use serde::Serialize;
use std::path::Path;

/// Informations générales affichées par la page d'accueil.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InfosApplication {
    /// Nom du programme hôte (serveur web : « ComicRust Docker ») ; absent dans l'application.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub application: Option<String>,
    /// Version de ComicRust (celle du workspace).
    pub version: String,
    /// Dossier `data\` portable (à côté de l'exécutable).
    pub dossier_data: String,
    /// Dossier des thèmes CSS (`data\themes`).
    pub dossier_themes: String,
    /// Dossier du profil WebView2 (`data\webview2`) ; vide sur le serveur web.
    pub dossier_webview: String,
}

/// Rassemble les informations de l'application pour un dossier `data` donné.
pub fn infos_application(data: &Path) -> InfosApplication {
    InfosApplication {
        application: hote::nom_declare().map(str::to_string),
        version: hote::version().to_string(),
        dossier_data: data.display().to_string(),
        dossier_themes: portable::dossier_themes(data).display().to_string(),
        dossier_webview: if hote::declare() {
            String::new()
        } else {
            portable::dossier_webview(data).display().to_string()
        },
    }
}

#[cfg(feature = "app")]
pub mod app;
#[cfg(feature = "app")]
mod cmd_fenetre;
#[cfg(feature = "mcp")]
pub mod mcp;
// Garde des requêtes du serveur MCP (origine, hôte, type du corps) : testable sans WebView2.
#[cfg(any(test, feature = "mcp"))]
#[path = "mcp/garde.rs"]
mod garde_mcp;
// Logique de la passerelle MCP stdio (testable sans WebView2, donc aussi hors fonction `mcp`).
#[cfg(any(test, feature = "mcp"))]
mod pont_mcp;
