//! Registre des commandes : une entrée ([`Descripteur`]) par commande portée, avec ses
//! métadonnées et une fonction d'appel JSON. Aucune dépendance à Tauri : le serveur web et les
//! tests appellent les commandes par leur nom, avec des arguments JSON comme `invoke`.
//!
//! Le registre complet est la concaténation des tranches par famille ([`registre`]). Les
//! entrées sont produites par la macro `commande!` (voir `macros.rs`), jamais à la main.

use super::emetteur::Emetteur;
use super::services::Services;
use serde_json::Value;
use std::sync::OnceLock;

/// Fonction d'appel d'une commande : services, émetteur, arguments JSON (objet en camelCase,
/// comme `invoke`) vers la valeur JSON du résultat ou le texte d'erreur (français).
pub type Appel = fn(&Services, &Emetteur, Value) -> Result<Value, String>;

/// Usage d'un argument de type chemin (pour le futur bac à sable de chemins du serveur).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeChemin {
    /// Le chemin est lu (fichier ou dossier existant).
    Lecture,
    /// Le chemin est écrit, créé ou supprimé.
    Ecriture,
}

/// Argument qui désigne un chemin du système de fichiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArgChemin {
    /// Nom JSON de l'argument (camelCase, comme côté front).
    pub nom: &'static str,
    /// Lecture ou écriture.
    pub mode: ModeChemin,
}

/// Description d'une commande portée.
#[derive(Clone, Copy)]
pub struct Descripteur {
    /// Nom de la commande (identique à `commandes.txt` et au `invoke` du front).
    pub nom: &'static str,
    /// Famille (une famille = un fichier de `commandes/`).
    pub famille: &'static str,
    /// Modifie des données (bibliothèque, réglages, fichiers) : refusée en mode lecture seule.
    pub ecrit: bool,
    /// N'a de sens que sur le poste de l'utilisateur (explorateur, fenêtre, dialogue natif) :
    /// refusée par le serveur web.
    pub local: bool,
    /// Exécutée hors du fil principal côté Tauri (`#[tauri::command(async)]`).
    pub asynchrone: bool,
    /// Noms des arguments JSON (camelCase).
    pub arguments: &'static [&'static str],
    /// Arguments qui sont des chemins, avec leur mode.
    pub chemins: &'static [ArgChemin],
    /// Appel avec des arguments JSON.
    pub appel: Appel,
}

impl Descripteur {
    /// Appelle la commande. `args` : objet JSON des arguments (`null` accepté pour « aucun »).
    pub fn appeler(&self, services: &Services, emetteur: &Emetteur, args: Value) -> Result<Value, String> {
        (self.appel)(services, emetteur, args)
    }
}

/// Registre complet : concaténation des tranches de toutes les familles (ordre de `TRANCHES`).
pub fn registre() -> &'static [Descripteur] {
    static REGISTRE: OnceLock<Vec<Descripteur>> = OnceLock::new();
    REGISTRE.get_or_init(|| super::TRANCHES.iter().flat_map(|tranche| tranche()).collect())
}

/// Commande du registre par son nom.
pub fn chercher(nom: &str) -> Option<&'static Descripteur> {
    registre().iter().find(|d| d.nom == nom)
}

/// Un objet JSON vide remplace `null` (appel sans argument).
pub fn normaliser_arguments(args: Value) -> Value {
    if args.is_null() {
        Value::Object(Default::default())
    } else {
        args
    }
}
