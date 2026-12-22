//! Famille « jauges_vue » : jauges des listes et rang des livres dans la vue.
//! Contrats : `docs/tauri/ipc-jauges.md` ; rangs : [`crate::cmd_vue`] (logique et tests).

use super::macros::{commande, tranche};
use crate::biblio::{Biblio, RequeteLivres};
use crate::jauges::JaugesListes;

commande! {
    /// Nouveaux / non lus / total de la bibliothèque et de chaque liste. `async` : la première
    /// demande après un changement résout le contenu des listes intelligentes.
    jauges_listes(biblio: &Biblio;) -> Result<JaugesListes, String>
    { famille: "jauges_vue", ecrit: false, local: false, mode: async, chemins: [] }
    {
        biblio.jauges_listes().map(|j| (*j).clone())
    }
}

commande! {
    /// Rangs des identifiants dans la vue affichée (voir [`Biblio::rangs_dans_vue`]).
    rangs_vue(biblio: &Biblio; requete: RequeteLivres, ids: Vec<String>) -> Result<Vec<Option<usize>>, String>
    { famille: "jauges_vue", ecrit: false, local: false, mode: async, chemins: [] }
    {
        biblio.rangs_dans_vue(&requete, &ids)
    }
}

tranche!(jauges_listes, rangs_vue);
