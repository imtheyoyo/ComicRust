//! Famille « pages » : onglet « Pages » de la fiche (pages du livre, séance de vignettes,
//! opérations sans enregistrement). Contrat : `docs/tauri/ipc-pages.md`. Les vignettes sont servies
//! par le protocole `cr-page` : aucune commande ne renvoie d'octets.

use super::macros::{commande, tranche};
use crate::edition::Edition;
use crate::pages_livre::{OperationPages, PageLivre, PagesLivre};

commande! {
    /// Onglet « Pages » : pages du livre et séance de vignettes (`docs/tauri/ipc-pages.md`).
    lire_pages(edition: &Edition; id: String, remplace: Option<String>) -> Result<PagesLivre, String>
    { famille: "pages", ecrit: false, local: false, mode: async, chemins: [] }
    {
        edition.lire_pages(&id, remplace.as_deref())
    }
}

commande! {
    /// Ferme une séance de vignettes de l'onglet « Pages ».
    fermer_pages(edition: &Edition; jeton: String) -> Result<(), String>
    { famille: "pages", ecrit: false, local: false, mode: async, chemins: [] }
    {
        edition.fermer_pages(&jeton);
        Ok(())
    }
}

commande! {
    /// Opération de l'onglet « Pages » (rien n'est enregistré) : nouvelle liste.
    transformer_pages(; pages: Vec<PageLivre>, operation: OperationPages) -> Result<Vec<PageLivre>, String>
    { famille: "pages", ecrit: false, local: false, mode: async, chemins: [] }
    {
        crate::pages_livre::transformer(&pages, &operation)
    }
}

tranche!(lire_pages, fermer_pages, transformer_pages);
