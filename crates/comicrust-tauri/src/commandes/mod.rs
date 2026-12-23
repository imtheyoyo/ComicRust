//! Couche de commandes neutre (sans aucune dépendance à Tauri, compilée avec ou sans la fonction `app`).
//!
//! Chaque commande IPC est définie **une seule fois**, dans le fichier de sa famille
//! (`commandes/<famille>.rs`), par la macro `commande!` (`macros.rs`). La macro produit :
//! - la fonction neutre `<commande>::executer(services…, arguments…)`, appelable directement ;
//! - l'enveloppe `#[tauri::command]` `<famille>::<commande>` (fonction `app` seulement), identique à
//!   l'ancienne commande : mêmes noms d'arguments côté JS, même type de retour, `async` si elle l'était ;
//! - l'entrée du registre ([`registre`]) : nom, famille, métadonnées, appel JSON.
//!
//! Éléments : [`services::Services`] (tous les services partagés), [`emetteur::Emetteur`]
//! (remplace `AppHandle` pour émettre un événement), [`registre::Descripteur`] et
//! [`registre::registre`] (appel par nom avec des arguments JSON, sans fenêtre : tests, serveur web).
//!
//! # Recette de portage d'une famille (ou d'une commande)
//!
//! Exemples complets : `themes.rs` (un seul service), `jauges_vue.rs` (arguments structurés).
//!
//! 1. **Ouvrir** `commandes/<famille>.rs` (le fichier existe déjà, avec `tranche!();` vide). Ne pas
//!    toucher à `mod.rs`, `registre.rs` ni `macros.rs` : si le besoin d'une nouvelle capacité de la
//!    macro apparaît, le signaler plutôt que de la modifier seul.
//! 2. **Pour chaque commande**, recopier le corps de l'ancienne fonction dans un bloc `commande!`
//!    (voir `macros.rs` pour la syntaxe) :
//!    - les paramètres `tauri::State<'_, T>` deviennent des services `nom: &T` avant le `;` ;
//!      `DossierData` vient de `super::services`, l'émetteur est `nom: &Emetteur` (il remplace
//!      `AppHandle`, voir plus bas) ;
//!    - les autres paramètres deviennent les arguments après le `;`, **mêmes noms et mêmes types**
//!      (le JS les envoie en camelCase) ;
//!    - le retour devient `Result<T, String>` (une commande qui rendait `T` rend `Ok(...)`) ;
//!    - `#[tauri::command(async)]` donne `mode: async`, `#[tauri::command]` donne `mode: sync`
//!      (attention : une commande `sync` s'exécute sur le fil principal de la fenêtre) ;
//!    - métadonnées : `famille` (nom du fichier), `ecrit` (modifie la bibliothèque, les réglages ou
//!      des fichiers), `local` (n'a de sens que sur le poste : explorateur, fenêtre, dialogue natif),
//!      `chemins` (arguments qui sont des chemins du disque, en camelCase, avec `Lecture` ou
//!      `Ecriture`) ;
//!    - le corps ne change pas ; aucun `tauri::` dans le fichier.
//! 3. **Lister** les commandes dans `tranche!(a, b, c);` à la fin du fichier (sinon elles restent
//!    absentes du registre : le test `tests_registre` le signale).
//! 4. **Supprimer l'ancienne fonction** de `app.rs` (ou de `cmd_*.rs`, et le fichier s'il est vide,
//!    avec sa ligne `mod cmd_…;` dans `lib.rs`), ainsi que les `use` devenus inutiles.
//! 5. **`app.rs`, `generate_handler!`** : remplacer l'ancienne entrée par le chemin de l'enveloppe,
//!    `crate::commandes::<famille>::<commande>,`. Le nom de la commande ne change pas.
//! 6. **`commandes.txt` et `capabilities/default.json` ne changent pas** (le nom est le même).
//! 7. **`tauri_seul.txt`** : si la commande y figurait, l'en retirer (le test de conformité l'exige : une
//!    commande est soit dans le registre, soit dans cette liste « Tauri seul », jamais les deux). Une commande
//!    qui ne peut vraiment pas être portée y est ajoutée avec sa raison (`nom : Tauri seul : raison`).
//! 8. **Test** : ajouter, dans `src/tests_registre.rs`, la comparaison « appel du registre ==
//!    appel direct » de la famille (modèle : `themes_identiques_via_le_registre`).
//! 9. **Vérifier** : `cargo test -p comicrust-tauri tests_registre tests_permissions`,
//!    `cargo clippy --all-targets -- -D warnings` et la même avec
//!    `-p comicrust-tauri --features app,mcp`.
//!
//! Une nouvelle commande suit la même voie, avec en plus la ligne de `commandes.txt` et
//! `allow-<nom>` dans `capabilities/default.json` (`docs/tauri/permissions.md`).
//!
//! # Cas particuliers
//!
//! - **Événements** (`AppHandle::emit`) : prendre `emetteur: &Emetteur` et appeler
//!   `emetteur.emettre("nom", json)` ; pour brancher un service, `emetteur.sortie::<EvenementX>()`
//!   (utilise son `pour_le_front()`). L'état Tauri `Emetteur` est géré par `app.rs`
//!   (`pont_tauri::emetteur_tauri`).
//! - **Fenêtre** (`WebviewWindow`, `EtatFenetre`) et **requête brute** (`tauri::ipc::Request`, utilisée
//!   par `maj_regler`) : pas de forme neutre ; garder la commande Tauri et l'ajouter, avec sa
//!   raison, à `tauri_seul.txt`, ou la faire passer par un argument JSON explicite si le contrat le permet.
//! - Un service absent de [`services::Services`] s'y ajoute (champ, `depuis_services!`, câblage
//!   de `assembler`) : un seul fichier, `services.rs`.

pub mod emetteur;
pub(crate) mod macros;
pub mod occupation;
pub mod registre;
pub mod services;

#[cfg(feature = "app")]
pub mod pont_tauri;

pub mod application;
pub mod bibliotheque;
pub mod diagnostic;
pub mod edition;
pub mod fenetre;
pub mod jauges_vue;
pub mod lecteur;
pub mod listes;
pub mod maj;
pub mod manquants;
pub mod pages;
pub mod scan;
pub mod scripts;
pub mod themes;
pub mod traduction;
pub mod transfert;

#[cfg(test)]
mod tests_lot2;

#[cfg(test)]
mod tests_lot1;

#[cfg(test)]
mod tests_lot3;

#[cfg(test)]
mod tests_lot4;

#[cfg(test)]
mod tests_lot5;

use registre::Descripteur;

/// Tranches du registre, une par famille. Une famille portée y est déjà (fichier créé vide) : le
/// portage n'ajoute rien ici.
pub(crate) const TRANCHES: &[fn() -> Vec<Descripteur>] = &[
    application::tranche,
    bibliotheque::tranche,
    diagnostic::tranche,
    edition::tranche,
    fenetre::tranche,
    jauges_vue::tranche,
    lecteur::tranche,
    listes::tranche,
    manquants::tranche,
    maj::tranche,
    pages::tranche,
    scan::tranche,
    scripts::tranche,
    themes::tranche,
    traduction::tranche,
    transfert::tranche,
];
