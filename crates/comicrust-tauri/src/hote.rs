//! Programme hôte de la couche de commandes. L'application Windows n'en déclare pas : textes et
//! comportements habituels. Le serveur web (version Docker) déclare son nom et sa version au
//! démarrage ([`definir`]) ; réglage du processus entier, posé une seule fois.
//!
//! Avec un hôte déclaré :
//! - les rapports, le diagnostic et `infos` portent son nom et sa version ;
//! - il n'y a pas de WebView2 : son profil n'est pas mentionné ;
//! - les thèmes livrés sont servis depuis le programme ([`crate::themes_integres`]), sans copie dans
//!   le dossier de données.

use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Hote {
    nom: &'static str,
    version: &'static str,
}

static HOTE: OnceLock<Hote> = OnceLock::new();

/// Déclare le programme hôte. Sans effet s'il l'est déjà.
pub fn definir(nom: &'static str, version: &'static str) {
    let _ = HOTE.set(Hote { nom, version });
}

/// Un programme hôte (serveur) est-il déclaré ?
pub fn declare() -> bool {
    HOTE.get().is_some()
}

/// Nom de l'hôte, sinon `defaut` (le nom que chaque texte de l'application Windows emploie).
pub fn nom(defaut: &'static str) -> &'static str {
    HOTE.get().map_or(defaut, |h| h.nom)
}

/// Nom de l'hôte déclaré.
pub fn nom_declare() -> Option<&'static str> {
    HOTE.get().map(|h| h.nom)
}

/// Version de l'hôte, sinon celle de l'application.
pub fn version() -> &'static str {
    HOTE.get().map_or(env!("CARGO_PKG_VERSION"), |h| h.version)
}

/// « nom vX.Y.Z » : hôte, sinon `defaut` et la version de l'application.
pub fn signature(defaut: &'static str) -> String {
    format!("{} v{}", nom(defaut), version())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sans hôte (application Windows), rien ne change. L'autre cas est testé par le serveur web, dans
    /// un autre processus.
    #[test]
    fn sans_hote_l_application_garde_ses_textes() {
        assert!(!declare() && nom_declare().is_none());
        assert_eq!(signature("ComicRust-Tauri"), format!("ComicRust-Tauri v{}", env!("CARGO_PKG_VERSION")));
    }
}
