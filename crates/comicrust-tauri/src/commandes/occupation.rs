//! Refus « occupé » : la commande est valable, mais une analyse ou une autre opération est en cours.
//! Le serveur web y répond 409. Les textes sont ici pour que [`est_occupation`] les reconnaisse tous ;
//! ceux qui contiennent [`DEJA_EN_COURS`] le sont sans être listés.

/// Changer ou relire la bibliothèque pendant une analyse.
pub const ANALYSE_AVANT_CHANGEMENT: &str = "analyse en cours : attends sa fin avant de changer de bibliothèque";
/// Changer ou relire la bibliothèque pendant une opération d'édition.
pub const EDITION_AVANT_CHANGEMENT: &str =
    "opération d'édition en cours : attends sa fin avant de changer de bibliothèque";
/// Analyser pendant une opération d'édition.
pub const EDITION_AVANT_ANALYSE: &str =
    "une opération d'édition est en cours : attends sa fin pour analyser les dossiers";
/// Modifier la bibliothèque pendant une analyse.
pub const ANALYSE_EN_COURS: &str = "analyse des dossiers en cours : attends sa fin";
/// Base commune : une seule analyse ou migration à la fois, tous comptes et tous serveurs confondus.
pub const BASE_COMMUNE_OCCUPEE: &str =
    "une analyse ou une migration de la bibliothèque commune est déjà en cours : attends sa fin";
/// Vérifier les fichiers pendant une analyse.
pub const ANALYSE_VERIFIE_DEJA: &str = "analyse des dossiers en cours : la vérification des fichiers en fait partie";
/// Commun aux autres refus (« une analyse est déjà en cours », « … des listes est déjà en cours »…).
pub const DEJA_EN_COURS: &str = "déjà en cours";

/// `message` (erreur d'une commande) est-il un refus « occupé » ?
pub fn est_occupation(message: &str) -> bool {
    [
        ANALYSE_AVANT_CHANGEMENT,
        EDITION_AVANT_CHANGEMENT,
        EDITION_AVANT_ANALYSE,
        ANALYSE_EN_COURS,
        ANALYSE_VERIFIE_DEJA,
        DEJA_EN_COURS,
    ]
    .iter()
    .any(|m| message.contains(m))
}
