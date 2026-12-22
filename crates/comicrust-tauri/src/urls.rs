//! Adresses des images servies à l'interface (couvertures et pages du lecteur).
//!
//! L'application Tauri les sert par des protocoles personnalisés (`cr-couv`, `cr-page`) dont
//! l'adresse dépend du moteur de la WebView ; un serveur web les servira par des routes HTTP
//! ordinaires. La forme choisie est donc un **paramètre porté par les services** ([`crate::biblio::Biblio`]
//! pour les couvertures, [`crate::lecteur::Lecteur`] pour les pages : il reprend celui de la
//! bibliothèque) et non un `cfg!(windows)` enfoui dans le code.
//!
//! Valeur par défaut ([`BaseUrlImages::tauri_plateforme`]) : exactement l'ancien comportement,
//! `http://<protocole>.localhost/…` sous Windows (WebView2), `<protocole>://localhost/…` ailleurs.

/// Nom du protocole de ressources des couvertures.
pub const PROTOCOLE_COUVERTURES: &str = "cr-couv";
/// Nom du protocole de ressources des pages.
pub const PROTOCOLE_PAGES: &str = "cr-page";

/// Bases des adresses d'images, sans barre finale : `<base>/<id>` pour une couverture,
/// `<base>/<jeton>` pour les pages d'une séance de lecture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaseUrlImages {
    couvertures: String,
    pages: String,
}

impl BaseUrlImages {
    /// Protocoles Tauri. `windows` : WebView2 sert les protocoles personnalisés sous
    /// `http://<protocole>.localhost` ; les autres moteurs sous `<protocole>://localhost`
    /// (voir la doc Tauri, `convertFileSrc`). Fonction pure, pour tester les deux formes.
    pub fn tauri(windows: bool) -> Self {
        let base = |protocole: &str| {
            if windows {
                format!("http://{protocole}.localhost")
            } else {
                format!("{protocole}://localhost")
            }
        };
        Self { couvertures: base(PROTOCOLE_COUVERTURES), pages: base(PROTOCOLE_PAGES) }
    }

    /// Forme de l'application Tauri sur la plateforme courante (valeur par défaut des services).
    pub fn tauri_plateforme() -> Self {
        Self::tauri(cfg!(windows))
    }

    /// Bases HTTP explicites (serveur web) : `couvertures` et `pages` sont des préfixes absolus
    /// ou relatifs à la racine du site (`/api/couverture`) ; la barre finale éventuelle est retirée.
    pub fn http(couvertures: &str, pages: &str) -> Self {
        Self {
            couvertures: couvertures.trim_end_matches('/').to_string(),
            pages: pages.trim_end_matches('/').to_string(),
        }
    }

    /// Adresse de la couverture d'un livre ; `id` doit déjà être encodé (`%XX`).
    pub(crate) fn couverture(&self, id_encode: &str) -> String {
        format!("{}/{id_encode}", self.couvertures)
    }

    /// Base des adresses de pages d'une séance (`.../<jeton>`, sans barre finale).
    pub fn pages(&self, jeton: &str) -> String {
        format!("{}/{jeton}", self.pages)
    }
}

impl Default for BaseUrlImages {
    fn default() -> Self {
        Self::tauri_plateforme()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formes_tauri_des_deux_plateformes() {
        let w = BaseUrlImages::tauri(true);
        assert_eq!(w.couverture("abc"), "http://cr-couv.localhost/abc");
        assert_eq!(w.pages("j1"), "http://cr-page.localhost/j1");
        let u = BaseUrlImages::tauri(false);
        assert_eq!(u.couverture("abc"), "cr-couv://localhost/abc");
        assert_eq!(u.pages("j1"), "cr-page://localhost/j1");
    }

    #[test]
    fn defaut_selon_la_plateforme() {
        assert_eq!(BaseUrlImages::default(), BaseUrlImages::tauri(cfg!(windows)));
    }

    #[test]
    fn bases_http_sans_barre_finale() {
        let h = BaseUrlImages::http("/api/couverture/", "https://h.example/api/page");
        assert_eq!(h.couverture("a%20b"), "/api/couverture/a%20b");
        assert_eq!(h.pages("j1"), "https://h.example/api/page/j1");
    }
}
