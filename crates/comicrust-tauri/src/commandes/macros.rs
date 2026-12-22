//! Macro `commande!` : UNE définition par commande, deux produits.
//!
//! Syntaxe (voir la recette dans `commandes/mod.rs`) :
//!
//! ```text
//! commande! {
//!     /// Documentation (reprise sur l'enveloppe et sur la fonction).
//!     charger_theme(data: &DossierData; id: String) -> Result<ThemeCharge, String>
//!     { famille: "themes", ecrit: false, local: false, mode: async, chemins: [] }
//!     {
//!         themes::charger_theme(&portable::dossier_themes(&data.0), &id).map_err(|e| e.to_string())
//!     }
//! }
//! ```
//!
//! - avant le `;` : les **services** (`nom: &Type`), pris dans `Services` côté registre et dans
//!   `tauri::State<Type>` côté Tauri ; `&Emetteur` en fait partie ;
//! - après le `;` : les **arguments JSON** (`nom: Type`), noms en snake_case, lus en camelCase ;
//! - `mode: async` ou `mode: sync` : `#[tauri::command(async)]` ou `#[tauri::command]` ;
//! - le corps rend `Result<T, String>` (une commande qui rendait `T` rend `Ok(...)`).
//!
//! Produit, dans le module de la famille :
//! - `pub mod <commande> { pub fn executer(..) ; pub fn descripteur() }` : la fonction neutre,
//!   appelable directement (tests) ;
//! - `pub fn <commande>(..)` derrière `cfg(feature = "app")` : l'enveloppe `#[tauri::command]`
//!   à mettre dans `generate_handler!`.

macro_rules! commande {
    (
        $(#[$meta:meta])*
        $nom:ident ( $( $svc:ident : & $svct:ty ),* ; $( $arg:ident : $argt:ty ),* )
            -> Result<$ok:ty, String>
        {
            famille: $famille:literal,
            ecrit: $ecrit:literal,
            local: $local:literal,
            mode: $mode:ident,
            chemins: [ $( $chemin:literal => $mode_chemin:ident ),* $(,)? ] $(,)?
        }
        $corps:block
    ) => {
        $(#[$meta])*
        #[allow(clippy::module_inception)]
        pub mod $nom {
            #[allow(unused_imports)]
            use super::*;
            #[allow(unused_imports)]
            use $crate::commandes::emetteur::Emetteur;
            #[allow(unused_imports)]
            use $crate::commandes::registre::{ArgChemin, Descripteur, ModeChemin};
            #[allow(unused_imports)]
            use $crate::commandes::services::{DepuisServices, Services};

            /// Fonction neutre : aucune dépendance à Tauri.
            #[allow(clippy::too_many_arguments)]
            pub fn executer($( $svc: &$svct, )* $( $arg: $argt ),*) -> Result<$ok, String> $corps

            /// Arguments JSON de la commande (clés en camelCase, comme `invoke`).
            #[derive(serde::Deserialize)]
            #[serde(rename_all = "camelCase")]
            #[allow(dead_code)]
            struct Arguments {
                $( $arg: $argt, )*
            }

            /// Appel JSON : désérialise les arguments, exécute, sérialise le résultat.
            fn appeler(
                services: &Services,
                emetteur: &Emetteur,
                args: serde_json::Value,
            ) -> Result<serde_json::Value, String> {
                let _ = (services, emetteur);
                let Arguments { $( $arg ),* } =
                    serde_json::from_value($crate::commandes::registre::normaliser_arguments(args))
                        .map_err(|e| format!("arguments invalides pour {} : {e}", stringify!($nom)))?;
                let resultat = executer($( <$svct as DepuisServices>::prendre(services, emetteur), )* $( $arg ),*)?;
                serde_json::to_value(&resultat).map_err(|e| e.to_string())
            }

            /// Entrée du registre.
            pub fn descripteur() -> Descripteur {
                Descripteur {
                    nom: stringify!($nom),
                    famille: $famille,
                    ecrit: $ecrit,
                    local: $local,
                    asynchrone: stringify!($mode) == "async",
                    arguments: &[$( stringify!($arg) ),*],
                    chemins: &[$( ArgChemin { nom: $chemin, mode: ModeChemin::$mode_chemin } ),*],
                    appel: appeler,
                }
            }
        }

        $crate::commandes::macros::enveloppe_tauri! {
            $mode,
            $(#[$meta])*
            $nom ( $( $svc : $svct ),* ; $( $arg : $argt ),* ) -> $ok
        }
    };
}

/// Enveloppe `#[tauri::command]` (fonction `app` seulement) : mêmes noms d'arguments côté JS,
/// même type de retour et même mode (`async` ou fil principal) que l'ancienne commande.
macro_rules! enveloppe_tauri {
    (async, $(#[$meta:meta])* $nom:ident ( $( $svc:ident : $svct:ty ),* ; $( $arg:ident : $argt:ty ),* ) -> $ok:ty) => {
        $(#[$meta])*
        #[cfg(feature = "app")]
        #[tauri::command(async)]
        #[allow(clippy::too_many_arguments)]
        pub fn $nom( $( $svc: tauri::State<'_, $svct>, )* $( $arg: $argt ),* ) -> Result<$ok, String> {
            $nom::executer($( &$svc, )* $( $arg ),*)
        }
    };
    (sync, $(#[$meta:meta])* $nom:ident ( $( $svc:ident : $svct:ty ),* ; $( $arg:ident : $argt:ty ),* ) -> $ok:ty) => {
        $(#[$meta])*
        #[cfg(feature = "app")]
        #[tauri::command]
        #[allow(clippy::too_many_arguments)]
        pub fn $nom( $( $svc: tauri::State<'_, $svct>, )* $( $arg: $argt ),* ) -> Result<$ok, String> {
            $nom::executer($( &$svc, )* $( $arg ),*)
        }
    };
}

/// Déclare la tranche d'une famille : `pub fn tranche() -> Vec<Descripteur>` listant ses commandes.
macro_rules! tranche {
    ($($nom:ident),* $(,)?) => {
        /// Entrées du registre pour cette famille.
        pub fn tranche() -> Vec<$crate::commandes::registre::Descripteur> {
            vec![$( $nom::descripteur() ),*]
        }
    };
}

pub(crate) use {commande, enveloppe_tauri, tranche};
