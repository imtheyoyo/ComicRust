//! Configuration du serveur, lue dans les variables d'environnement (`docs/docker/API.md`, section 7).

use std::path::PathBuf;
use std::time::Duration;

/// Délais accordés aux clients lents ou muets.
#[derive(Debug, Clone, Copy)]
pub struct Delais {
    /// Réception complète du corps d'une requête.
    pub corps: Duration,
    /// Attente maximale **sans aucun progrès** pendant l'envoi d'une réponse.
    pub ecriture: Duration,
}

impl Default for Delais {
    fn default() -> Self {
        Delais { corps: Duration::from_secs(15), ecriture: Duration::from_secs(120) }
    }
}

/// Réglages du serveur.
#[derive(Debug, Clone)]
pub struct Config {
    /// Comptes et profils.
    pub data: PathBuf,
    /// Adresse d'écoute.
    pub ecoute: String,
    /// Racines de bibliothèque (lecture seule).
    pub bibliotheques: Vec<PathBuf>,
    /// Racine d'écriture des pages extraites.
    pub extraction: PathBuf,
    /// URL vue par l'utilisateur (`Host`, `Origin`, cookie `Secure`).
    pub url_publique: Option<String>,
    /// Fichier contenant le mot de passe MySQL de la base commune, et seul serveur qui le reçoit.
    pub mysql_mot_de_passe_fichier: Option<PathBuf>,
    pub mysql_serveur: Option<String>,
    /// Clé de chiffrement d'un mot de passe saisi dans l'interface.
    pub cle_fichier: Option<PathBuf>,
    /// Front compilé.
    pub statique: PathBuf,
    /// Délais (pas de variable d'environnement).
    pub delais: Delais,
}

impl Config {
    /// Lit l'environnement du processus.
    pub fn depuis_environnement() -> Config {
        Self::depuis(|nom| std::env::var(nom).ok())
    }

    /// Construit la configuration depuis une fonction de lecture (testable).
    pub fn depuis(lire: impl Fn(&str) -> Option<String>) -> Config {
        let v = |nom: &str| lire(nom).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let chemin = |nom: &str, defaut: &str| PathBuf::from(v(nom).unwrap_or_else(|| defaut.into()));
        Config {
            data: chemin("COMICRUST_DATA", "/data"),
            ecoute: v("COMICRUST_ECOUTE").unwrap_or_else(|| "0.0.0.0:8080".into()),
            bibliotheques: v("COMICRUST_BIBLIOTHEQUES")
                .unwrap_or_else(|| "/bd".into())
                .split(':')
                .filter(|s| !s.trim().is_empty())
                .map(|s| PathBuf::from(s.trim()))
                .collect(),
            extraction: chemin("COMICRUST_EXTRACTION", "/extraction"),
            url_publique: v("COMICRUST_URL_PUBLIQUE").map(|u| u.trim_end_matches('/').to_string()),
            mysql_mot_de_passe_fichier: v("COMICRUST_MYSQL_MOT_DE_PASSE_FICHIER").map(PathBuf::from),
            mysql_serveur: v("COMICRUST_MYSQL_SERVEUR"),
            cle_fichier: v("COMICRUST_CLE_FICHIER").map(PathBuf::from),
            statique: chemin("COMICRUST_STATIQUE", "/app/web"),
            delais: Delais::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defauts_et_listes() {
        let c = Config::depuis(|_| None);
        assert_eq!(c.data, PathBuf::from("/data"));
        assert_eq!(c.bibliotheques, vec![PathBuf::from("/bd")]);
        assert_eq!(c.url_publique, None);
        let c = Config::depuis(|n| match n {
            "COMICRUST_BIBLIOTHEQUES" => Some("/a: /b :".into()),
            "COMICRUST_URL_PUBLIQUE" => Some("http://nas:8080/".into()),
            _ => None,
        });
        assert_eq!(c.bibliotheques, vec![PathBuf::from("/a"), PathBuf::from("/b")]);
        assert_eq!(c.url_publique.as_deref(), Some("http://nas:8080"));
    }
}
