//! Famille « lecteur » : ouverture et fermeture des livres, avancement, état lu / non lu, fichiers
//! récents, extraction de pages. Contrats : `docs/tauri/ipc-lecteur.md`, `docs/tauri/ipc-lecture-etat.md`.
//! Les pages elles-mêmes sont servies par le protocole `cr-page` (pas par une commande).
//! La logique (testée sans Tauri) est dans [`crate::lecteur`], [`crate::reglages`],
//! [`crate::extraction`] et [`crate::lecture_etat`].

#[cfg(feature = "app")]
use super::emetteur::Emetteur;
use super::macros::{commande, tranche};
use super::services::DossierData;
use crate::biblio::Biblio;
use crate::edition::Edition;
use crate::extraction::{self, RapportExtraction};
use crate::lecteur::{Lecteur, LivreOuvert};
use crate::lecture_etat::{self, BilanLecture};
use crate::reglages::{self, Recent};
use crate::scripts::Scripts;
use comicrust_core::scripting::Hook;

commande! {
    /// Ouvre un livre de la bibliothèque (ordre des pages de sa fiche, page de reprise).
    ouvrir_livre(lecteur: &Lecteur, scripts: &Scripts; id: String) -> Result<LivreOuvert, String>
    { famille: "lecteur", ecrit: false, local: false, mode: async, chemins: [] }
    {
        let l = lecteur.ouvrir_livre(&id)?;
        if let Some(id) = &l.id {
            scripts.declencher(Hook::BookOpened, vec![id.clone()]);
        }
        Ok(l)
    }
}

commande! {
    /// Ouvre un fichier ou un dossier d'images hors bibliothèque.
    ouvrir_fichier(lecteur: &Lecteur, scripts: &Scripts; chemin: String) -> Result<LivreOuvert, String>
    { famille: "lecteur", ecrit: false, local: false, mode: async, chemins: ["chemin" => Lecture] }
    {
        let l = lecteur.ouvrir_fichier(&chemin)?;
        // Automatisme `BookOpened` : livres de la bibliothèque seulement (comme la version egui).
        if let Some(id) = &l.id {
            scripts.declencher(Hook::BookOpened, vec![id.clone()]);
        }
        Ok(l)
    }
}

commande! {
    /// Préfixe des URL de pages d'un livre ouvert (`urlBase` de `LivreOuvert`).
    url_page_base(lecteur: &Lecteur; jeton: String) -> Result<String, String>
    { famille: "lecteur", ecrit: false, local: false, mode: sync, chemins: [] }
    {
        lecteur.url_page_base(&jeton)
    }
}

commande! {
    /// Note la page courante ; `termine` : livre lu jusqu'au bout.
    enregistrer_avancement(lecteur: &Lecteur; jeton: String, page: usize, termine: bool) -> Result<(), String>
    { famille: "lecteur", ecrit: true, local: false, mode: async, chemins: [] }
    {
        lecteur.enregistrer_avancement(&jeton, page, termine)
    }
}

commande! {
    /// Ferme un livre (lecture écrite dans la base en mode autonome).
    fermer_livre(lecteur: &Lecteur, scripts: &Scripts; jeton: String) -> Result<(), String>
    { famille: "lecteur", ecrit: true, local: false, mode: async, chemins: [] }
    {
        let id = lecteur.livre_de_seance(&jeton);
        let r = lecteur.fermer_livre(&jeton);
        if let Some(id) = id {
            scripts.declencher(Hook::BookClosed, vec![id]);
        }
        r
    }
}

commande! {
    /// Marque les livres `ids` comme lus (`lu` vrai) ou non lus. Émet `bibliotheque-modifiee` (comme
    /// l'édition) pour que les vues, filtres et listes intelligentes se rafraîchissent. `async` :
    /// l'écriture dans une base distante peut prendre du temps.
    marquer_lecture(
        emetteur: &Emetteur, biblio: &Biblio, edition: &Edition, lecteur: &Lecteur;
        ids: Vec<String>, lu: bool
    ) -> Result<BilanLecture, String>
    { famille: "lecteur", ecrit: true, local: false, mode: async, chemins: [] }
    {
        let bilan = lecture_etat::marquer_lecture(biblio, edition, lecteur, &ids, lu)?;
        if !bilan.modifies.is_empty() {
            emetteur.emettre("bibliotheque-modifiee", serde_json::json!({ "ids": bilan.modifies }));
        }
        Ok(bilan)
    }
}

commande! {
    /// Fichiers récents (le plus récent d'abord), chacun vérifié (`existe`). `async` : vérifier
    /// qu'un fichier existe encore peut attendre un disque réseau éteint.
    lire_recents(data: &DossierData;) -> Result<Vec<Recent>, String>
    { famille: "lecteur", ecrit: false, local: false, mode: async, chemins: [] }
    {
        reglages::lire_recents(&data.0)
    }
}

commande! {
    /// Un fichier vient d'être ouvert : il passe en tête. Renvoie la liste à jour.
    ajouter_recent(data: &DossierData; chemin: String) -> Result<Vec<Recent>, String>
    { famille: "lecteur", ecrit: true, local: false, mode: async, chemins: [] }
    {
        reglages::ajouter_recent(&data.0, &chemin)
    }
}

commande! {
    /// Retire un fichier de la liste (il ne s'ouvre plus). Renvoie la liste à jour.
    retirer_recent(data: &DossierData; chemin: String) -> Result<Vec<Recent>, String>
    { famille: "lecteur", ecrit: true, local: false, mode: async, chemins: [] }
    {
        reglages::retirer_recent(&data.0, &chemin)
    }
}

commande! {
    /// Vide la liste.
    vider_recents(data: &DossierData;) -> Result<Vec<Recent>, String>
    { famille: "lecteur", ecrit: true, local: false, mode: async, chemins: [] }
    {
        reglages::vider_recents(&data.0)
    }
}

commande! {
    /// Extrait des pages d'un livre vers un dossier (v1.0.22). `images` : rang des images dans le
    /// fichier (`PageInfo::image`). Les pages sont écrites telles quelles, sans jamais remplacer un
    /// fichier existant. `async` : lire une archive sur un disque réseau peut être long.
    extraire_pages(; fichier: String, images: Vec<usize>, dossier: String) -> Result<RapportExtraction, String>
    { famille: "lecteur", ecrit: true, local: false, mode: async, chemins: ["fichier" => Lecture, "dossier" => Ecriture] }
    {
        extraction::extraire_fichier(&fichier, &images, &dossier)
    }
}

tranche!(
    ouvrir_livre,
    ouvrir_fichier,
    url_page_base,
    enregistrer_avancement,
    fermer_livre,
    marquer_lecture,
    lire_recents,
    ajouter_recent,
    retirer_recent,
    vider_recents,
    extraire_pages
);
