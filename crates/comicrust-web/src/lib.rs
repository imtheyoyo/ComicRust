//! ComicRust, serveur web (version Docker) au-dessus de la couche de commandes neutre de
//! `comicrust-tauri`. Contrat : `docs/docker/API.md`.
//!
//! - [`config`] : variables d'environnement ;
//! - [`analyses`] : analyse périodique des dossiers, sans page ouverte ;
//! - [`bac`] : bac à sable de chemins (tout chemin reçu du réseau y passe) ;
//! - [`base_commune`] : base MySQL de ComicRack partagée par les comptes, son mot de passe, le choix de chacun ;
//! - [`comptes`] : comptes, jetons MCP, sessions, limitation des essais ;
//! - [`scripts`] : scripts Python des administrateurs, enfermés ;
//! - [`profils`] : un jeu de services par compte, sous `<data>/profils/<nom aléatoire>/` ;
//! - [`commandes`] : politique et exécution des commandes (communes à l'API et à MCP) ;
//! - [`flux`] : délai d'écriture et plafonds de connexions ;
//! - [`http`] : routes, gardes (Host, Origin, CSRF), images, événements, statiques ;
//! - [`migration`] : ménage des profils d'une version précédente ;
//! - [`mcp`] : point d'accès `/mcp`.
//!
//! Serveur Unix seulement (liens symboliques, droits, signaux) : sous Windows, la crate est vide
//! pour que la CI de l'application Windows (`--workspace`) reste verte.

#![cfg(unix)]

pub mod analyses;
pub mod bac;
pub mod base_commune;
pub mod commandes;
pub mod comptes;
pub mod config;
pub mod flux;
pub mod http;
pub mod mcp;
pub mod migration;
pub mod profils;
pub mod scripts;

use std::fmt;

/// Nom donné dans les rapports et le diagnostic.
pub const NOM: &str = "ComicRust Docker";

/// Erreur rendue au client : statut HTTP et texte français.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Erreur {
    pub statut: u16,
    pub message: String,
    /// Valeur de l'en-tête `Retry-After` (429, 503).
    pub attendre: Option<u64>,
}

impl Erreur {
    pub fn nouvelle(statut: u16, message: impl Into<String>) -> Self {
        Erreur { statut, message: message.into(), attendre: None }
    }
    pub fn invalide(message: impl Into<String>) -> Self {
        Self::nouvelle(400, message)
    }
    pub fn refus(message: impl Into<String>) -> Self {
        Self::nouvelle(403, message)
    }
    pub fn indisponible() -> Self {
        Self::nouvelle(501, "Cette fonction n'est pas disponible dans la version Docker.")
    }
    pub fn interne(message: impl Into<String>) -> Self {
        Self::nouvelle(500, message)
    }
}

impl fmt::Display for Erreur {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.statut, self.message)
    }
}

impl std::error::Error for Erreur {}
