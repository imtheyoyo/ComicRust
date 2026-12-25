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

/// Scripts Python (`docs/docker/API.md`, section 12.8).
#[derive(Debug, Clone)]
pub struct ConfigServeurScripts {
    pub actifs: bool,
    /// Écriture dans les fichiers des livres, par les scripts seulement.
    pub ecriture: bool,
    /// Lancer sans enfermement si le noyau ne le permet pas.
    pub sans_protection: bool,
    pub python: PathBuf,
    /// Scripts de l'image.
    pub fournis: PathBuf,
    /// Scripts déposés sur le serveur (facultatif).
    pub personnels: PathBuf,
    pub delai: Duration,
    /// Octets.
    pub memoire: u64,
    /// Programme lanceur ; `None` : ce programme (pas de variable d'environnement, essais).
    pub lanceur: Option<PathBuf>,
    /// Faire comme si le noyau n'avait pas Landlock (essais).
    pub sans_landlock: bool,
    /// Faux dépôt de scripts et faux service de traduction (essais, pas de variable d'environnement) ; `None` : les vrais.
    pub depot: Option<String>,
    pub traduction: Option<String>,
}

impl Default for ConfigServeurScripts {
    fn default() -> Self {
        ConfigServeurScripts {
            actifs: false,
            ecriture: false,
            sans_protection: false,
            python: "python3".into(),
            fournis: "/app/scripts".into(),
            personnels: "/scripts".into(),
            delai: Duration::from_secs(240 * 60),
            memoire: 2048 << 20,
            lanceur: None,
            sans_landlock: false,
            depot: None,
            traduction: None,
        }
    }
}

impl ConfigServeurScripts {
    fn depuis(v: impl Fn(&str) -> Option<String>) -> Self {
        let d = Self::default();
        let oui = |nom: &str| v(nom).as_deref() == Some("1");
        // Valeur illisible ou trop petite pour servir : le défaut.
        let nombre = |nom: &str, minimum: u64, defaut: u64| {
            v(nom).and_then(|t| t.parse::<u64>().ok()).filter(|n| (minimum..=1 << 20).contains(n)).unwrap_or(defaut)
        };
        ConfigServeurScripts {
            actifs: oui("COMICRUST_SCRIPTS_ACTIFS"),
            ecriture: oui("COMICRUST_ECRITURE_BIBLIOTHEQUE"),
            sans_protection: oui("COMICRUST_SCRIPTS_SANS_PROTECTION"),
            python: v("COMICRUST_PYTHON").map_or(d.python, PathBuf::from),
            fournis: v("COMICRUST_SCRIPTS_FOURNIS").map_or(d.fournis, PathBuf::from),
            personnels: v("COMICRUST_SCRIPTS").map_or(d.personnels, PathBuf::from),
            delai: Duration::from_secs(60 * nombre("COMICRUST_SCRIPTS_DELAI", 1, 240)),
            memoire: nombre("COMICRUST_SCRIPTS_MEMOIRE", 256, 2048) << 20,
            ..d
        }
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
    pub scripts: ConfigServeurScripts,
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
            scripts: ConfigServeurScripts::depuis(v),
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
        assert!(!c.scripts.actifs && !c.scripts.ecriture && !c.scripts.sans_protection);
        assert_eq!((c.scripts.delai.as_secs(), c.scripts.memoire), (14400, 2 << 30));
        let c = Config::depuis(|n| match n {
            "COMICRUST_SCRIPTS_ACTIFS" => Some(" 1 ".into()),
            // Seul `1` active : ni `oui`, ni `true`.
            "COMICRUST_ECRITURE_BIBLIOTHEQUE" => Some("true".into()),
            "COMICRUST_SCRIPTS_MEMOIRE" => Some("12".into()),
            "COMICRUST_SCRIPTS_DELAI" => Some("30".into()),
            _ => None,
        });
        assert!(c.scripts.actifs && !c.scripts.ecriture);
        assert_eq!((c.scripts.delai.as_secs(), c.scripts.memoire), (1800, 2 << 30));
        let c = Config::depuis(|n| match n {
            "COMICRUST_BIBLIOTHEQUES" => Some("/a: /b :".into()),
            "COMICRUST_URL_PUBLIQUE" => Some("http://nas:8080/".into()),
            _ => None,
        });
        assert_eq!(c.bibliotheques, vec![PathBuf::from("/a"), PathBuf::from("/b")]);
        assert_eq!(c.url_publique.as_deref(), Some("http://nas:8080"));
    }
}
