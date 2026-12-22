//! Famille « manquants » : Livres manquants. Contrat : `docs/tauri/ipc-manquants.md`.
//!
//! Fines comme les autres familles : elles appellent [`Manquants`] (module `manquants`, où est toute
//! la logique, testée sans Tauri). Les commandes qui parcourent des disques (vérification,
//! recherche, examen d'un fichier, retrait) sont `async` : elles s'exécutent hors du fil
//! principal (un NAS éteint ne fige jamais la fenêtre).

use super::macros::{commande, tranche};
use crate::manquants::{
    BilanOperation, BilanVerification, DemandeRelocalisation, EtatManquants, Manquants, PreparationRetrait,
    Proposition, ResultatRecherche, SondeLivre,
};

commande! {
    /// État léger : nombre de livres manquants, avancement de la vérification ou de la recherche en
    /// cours, dernier bilan, raison éventuelle de lecture seule.
    etat_manquants(manquants: &Manquants; ) -> Result<EtatManquants, String>
    { famille: "manquants", ecrit: false, local: false, mode: async, chemins: [] }
    {
        Ok(manquants.etat())
    }
}

commande! {
    /// Vérifie les fichiers de tous les livres (long : avancement par `etat_manquants`).
    verifier_manquants(manquants: &Manquants; ) -> Result<BilanVerification, String>
    { famille: "manquants", ecrit: true, local: false, mode: async, chemins: [] }
    {
        manquants.verifier()
    }
}

commande! {
    /// Arrête la vérification et la recherche en cours.
    arreter_manquants(manquants: &Manquants; ) -> Result<(), String>
    { famille: "manquants", ecrit: false, local: false, mode: sync, chemins: [] }
    {
        manquants.arreter();
        Ok(())
    }
}

commande! {
    /// Examine le fichier d'un livre avant de l'ouvrir (marque le livre manquant si besoin).
    sonder_livre(manquants: &Manquants; id: String) -> Result<SondeLivre, String>
    { famille: "manquants", ecrit: true, local: false, mode: async, chemins: [] }
    {
        manquants.sonder_livre(&id)
    }
}

commande! {
    /// Examine un fichier saisi pour « Retrouver le fichier » : taille, doublon, ressemblance.
    proposer_fichier(manquants: &Manquants; id: String, chemin: String) -> Result<Proposition, String>
    { famille: "manquants", ecrit: false, local: false, mode: async, chemins: ["chemin" => Lecture] }
    {
        manquants.proposer_fichier(&id, &chemin)
    }
}

commande! {
    /// « Chercher dans un dossier » : propositions pour les livres `ids` (long : arrêt possible).
    chercher_manquants(manquants: &Manquants; ids: Vec<String>, dossier: String) -> Result<ResultatRecherche, String>
    { famille: "manquants", ecrit: false, local: false, mode: async, chemins: ["dossier" => Lecture] }
    {
        manquants.chercher(&ids, &dossier)
    }
}

commande! {
    /// Met à jour les fiches vers les nouveaux fichiers confirmés.
    appliquer_relocalisations(manquants: &Manquants; demandes: Vec<DemandeRelocalisation>)
        -> Result<BilanOperation, String>
    { famille: "manquants", ecrit: true, local: false, mode: async, chemins: [] }
    {
        manquants.appliquer_relocalisations(&demandes)
    }
}

commande! {
    /// Fenêtre « Retirer de la bibliothèque » : légendes et vérification des fichiers.
    preparer_retrait(manquants: &Manquants; ids: Vec<String>) -> Result<PreparationRetrait, String>
    { famille: "manquants", ecrit: false, local: false, mode: async, chemins: [] }
    {
        manquants.preparer_retrait(&ids)
    }
}

commande! {
    /// Retire les fiches de la bibliothèque (jamais les fichiers).
    retirer_livres(manquants: &Manquants; ids: Vec<String>, confirme: bool) -> Result<BilanOperation, String>
    { famille: "manquants", ecrit: true, local: false, mode: async, chemins: [] }
    {
        manquants.retirer(&ids, confirme)
    }
}

tranche!(
    etat_manquants,
    verifier_manquants,
    arreter_manquants,
    sonder_livre,
    proposer_fichier,
    chercher_manquants,
    appliquer_relocalisations,
    preparer_retrait,
    retirer_livres
);
