//! Famille « edition » : fiches, modifications, écriture des infos dans les fichiers, conversion,
//! renommage. Contrat : `docs/tauri/ipc-edition.md`. Les lots s'exécutent hors du fil principal
//! (commandes `async`) ; la progression et les changements arrivent par événements, émis par
//! l'[`Emetteur`] (`emetteur.sortie::<EvenementEdition>()`, qui remplace l'ancienne `sortie_edition`).
//! La logique (testée sans Tauri) est dans [`crate::edition`] et [`crate::reglages`].

#[cfg(feature = "app")]
use super::emetteur::Emetteur;
use super::macros::{commande, tranche};
use super::services::DossierData;
use crate::edition::{
    self, BilanOperation, ChampFiche, ChampModifie, DemandeModification, DemandeRenommage, Edition, ErreurChamp,
    EtatOperation, EvenementEdition, FicheEdition, LancementOperation, ModeleNom, Proposition, ResultatRenommage,
};
use crate::reglages::{self, ReglagesEdition, ReglagesEditionComplets};

commande! {
    /// Réglages de l'édition (section `edition` de `data\comicrust-tauri.json`).
    lire_reglages_edition(data: &DossierData;) -> Result<ReglagesEditionComplets, String>
    { famille: "edition", ecrit: false, local: false, mode: async, chemins: [] }
    {
        reglages::lire_reglages_edition(&data.0)
    }
}

commande! {
    /// Fusionne les champs fournis dans les réglages de l'édition.
    enregistrer_reglages_edition(data: &DossierData; reglages: ReglagesEdition) -> Result<ReglagesEditionComplets, String>
    { famille: "edition", ecrit: true, local: false, mode: async, chemins: [] }
    {
        reglages::enregistrer_reglages_edition(&data.0, reglages)
    }
}

commande! {
    /// Fiche(s) à modifier (valeurs communes / multiples, onglets, lecture seule).
    lire_fiches(edition: &Edition; ids: Vec<String>) -> Result<FicheEdition, String>
    { famille: "edition", ecrit: false, local: false, mode: async, chemins: [] }
    {
        edition.lire_fiches(&ids)
    }
}

commande! {
    /// Valeurs de la bibliothèque proposées pendant la saisie.
    proposer_valeurs(
        edition: &Edition;
        champ: String, texte: String, tout: Option<bool>, max: Option<usize>
    ) -> Result<Vec<Proposition>, String>
    { famille: "edition", ecrit: false, local: false, mode: async, chemins: [] }
    {
        edition.proposer_valeurs(&champ, &texte, tout.unwrap_or(false), max)
    }
}

commande! {
    /// Erreurs des valeurs saisies (vide : tout est accepté).
    verifier_champs(; champs: Vec<ChampModifie>) -> Result<Vec<ErreurChamp>, String>
    { famille: "edition", ecrit: false, local: false, mode: sync, chemins: [] }
    {
        Ok(edition::verifier_champs(&champs))
    }
}

commande! {
    /// Nouvelle valeur personnalisée (vide).
    ajouter_valeur_perso(; cle: String, existantes: Vec<String>) -> Result<ChampFiche, String>
    { famille: "edition", ecrit: false, local: false, mode: sync, chemins: [] }
    {
        edition::nouvelle_valeur_perso(&cle, &existantes)
    }
}

commande! {
    /// Enregistre les champs modifiés (et les infos dans les fichiers si demandé).
    appliquer_modifications(emetteur: &Emetteur, edition: &Edition; demande: DemandeModification)
        -> Result<BilanOperation, String>
    { famille: "edition", ecrit: true, local: false, mode: async, chemins: [] }
    {
        edition.appliquer_modifications(&demande, &*emetteur.sortie::<EvenementEdition>())
    }
}

commande! {
    /// Écrit les infos dans le ComicInfo.xml des CBZ.
    ecrire_infos_fichiers(emetteur: &Emetteur, edition: &Edition; ids: Vec<String>, confirme: Option<bool>)
        -> Result<BilanOperation, String>
    { famille: "edition", ecrit: true, local: false, mode: async, chemins: [] }
    {
        edition.ecrire_infos_fichiers(&ids, confirme.unwrap_or(false), &*emetteur.sortie::<EvenementEdition>())
    }
}

commande! {
    /// Lance l'écriture des infos dans les CBZ **en arrière-plan** : la commande revient tout de suite
    /// (`demarre`), la progression arrive par `edition-progression` et le bilan par `edition-terminee`.
    /// Confirmation demandée ou rien à faire : `bilan` tout de suite, rien n'est lancé.
    lancer_ecriture_infos(emetteur: &Emetteur, edition: &Edition; ids: Vec<String>, confirme: Option<bool>)
        -> Result<LancementOperation, String>
    { famille: "edition", ecrit: true, local: false, mode: async, chemins: [] }
    {
        edition.lancer_ecriture_infos(&ids, confirme.unwrap_or(false), emetteur.sortie::<EvenementEdition>())
    }
}

commande! {
    /// État de l'opération en arrière-plan (en cours, progression, dernier bilan) : lecture seule.
    etat_operation(edition: &Edition;) -> Result<EtatOperation, String>
    { famille: "edition", ecrit: false, local: false, mode: sync, chemins: [] }
    {
        Ok(edition.etat_operation())
    }
}

commande! {
    /// Convertit les CBR / CB7 / CBT en CBZ.
    convertir_cbr_cbz(
        emetteur: &Emetteur, edition: &Edition;
        ids: Vec<String>, ranger_original: Option<bool>, confirme: Option<bool>
    ) -> Result<BilanOperation, String>
    { famille: "edition", ecrit: true, local: false, mode: async, chemins: [] }
    {
        edition.convertir_cbr_cbz(
            &ids,
            ranger_original,
            confirme.unwrap_or(false),
            &*emetteur.sortie::<EvenementEdition>(),
        )
    }
}

commande! {
    /// Modèles de nom proposés.
    modeles_de_nom(;) -> Result<Vec<ModeleNom>, String>
    { famille: "edition", ecrit: false, local: false, mode: sync, chemins: [] }
    {
        Ok(edition::modeles_de_nom())
    }
}

commande! {
    /// Renomme / déplace d'après un modèle (aperçu d'abord).
    renommer_deplacer(emetteur: &Emetteur, edition: &Edition; demande: DemandeRenommage)
        -> Result<ResultatRenommage, String>
    { famille: "edition", ecrit: true, local: false, mode: async, chemins: [] }
    {
        edition.renommer_deplacer(&demande, &*emetteur.sortie::<EvenementEdition>())
    }
}

commande! {
    /// Montre le fichier du livre dans son dossier (Explorateur de Windows, fichier sélectionné).
    ouvrir_dossier_fichier(edition: &Edition; id: String) -> Result<(), String>
    // `local` : explorateur du poste, sans objet pour un serveur.
    { famille: "edition", ecrit: false, local: true, mode: async, chemins: [] }
    {
        edition.ouvrir_dossier_fichier(&id)
    }
}

commande! {
    /// Demande l'arrêt du lot en cours (entre deux livres).
    annuler_operation(edition: &Edition;) -> Result<(), String>
    { famille: "edition", ecrit: false, local: false, mode: sync, chemins: [] }
    {
        edition.annuler();
        Ok(())
    }
}

tranche!(
    lire_reglages_edition,
    enregistrer_reglages_edition,
    lire_fiches,
    proposer_valeurs,
    verifier_champs,
    ajouter_valeur_perso,
    appliquer_modifications,
    ecrire_infos_fichiers,
    lancer_ecriture_infos,
    etat_operation,
    convertir_cbr_cbz,
    modeles_de_nom,
    renommer_deplacer,
    ouvrir_dossier_fichier,
    annuler_operation
);
