//! Famille « listes » : Listes ComicRack, historique, groupes de la vue, critères, import/export .cbl.
//! La logique est dans [`crate::biblio`], [`crate::listes`], [`crate::listes_criteres`] et
//! [`crate::listes_cbl`] ; ici, une définition par commande.

#[cfg(feature = "app")]
use super::emetteur::Emetteur;
use super::macros::{commande, tranche};
use crate::biblio::{Biblio, RequeteLivres};
use crate::listes::{
    ArbreListes, Combinaison, DemandeCreation, Destination, EtatListes, GroupeVue, InfosConversion, InfosSuppression,
    PlaceDepot, ResultatListes,
};
use crate::listes_cbl::{ExportCbl, ImportCbl, RapportCbl};
use crate::listes_criteres::{self, Apercu, CatalogueCriteres, Critere, CriteresListe, EditeurListe};

commande! {
    /// État de l'historique : annulation possible, libellé de la dernière action, taille de la pile.
    etat_historique(biblio: &Biblio; ) -> Result<crate::historique::EtatHistorique, String>
    { famille: "listes", ecrit: false, local: false, mode: async, chemins: [] }
    {
        Ok(biblio.etat_historique())
    }
}

commande! {
    /// Annule la dernière action de l'historique (`ok = false` et un message si elle est impossible).
    /// Les livres dont la fiche a changé sont annoncés par `bibliotheque-modifiee` (origine `historique`),
    /// comme après l'action d'origine : les vues se rechargent.
    annuler_derniere_action(emetteur: &Emetteur, biblio: &Biblio; ) -> Result<crate::historique::ResultatAnnulation, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        let r = biblio.annuler_derniere_action()?;
        if !r.livres.is_empty() {
            emetteur.emettre("bibliotheque-modifiee", serde_json::json!({ "ids": r.livres, "origine": "historique" }));
        }
        Ok(r)
    }
}

commande! {
    /// État des listes (source, lecture seule, ComicRack lancé, version).
    etat_listes(biblio: &Biblio; ) -> Result<EtatListes, String>
    { famille: "listes", ecrit: false, local: false, mode: async, chemins: [] }
    {
        Ok(biblio.etat_listes())
    }
}

commande! {
    /// Arbre des listes avec leurs comptes.
    arbre_listes(biblio: &Biblio; ) -> Result<ArbreListes, String>
    { famille: "listes", ecrit: false, local: false, mode: async, chemins: [] }
    {
        biblio.arbre_listes()
    }
}

commande! {
    /// Bilan texte ComicRust / ComicRack de chaque liste.
    bilan_listes(biblio: &Biblio; ) -> Result<String, String>
    { famille: "listes", ecrit: false, local: false, mode: async, chemins: [] }
    {
        biblio.bilan_listes()
    }
}

commande! {
    /// Crée une liste (simple ou intelligente).
    creer_liste(biblio: &Biblio; demande: DemandeCreation) -> Result<ResultatListes, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        biblio.creer_liste(&demande)
    }
}

commande! {
    /// Renomme une liste.
    renommer_liste(biblio: &Biblio; id: String, nom: String) -> Result<ResultatListes, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        biblio.renommer_liste(&id, &nom)
    }
}

commande! {
    /// Modifie le nom, la description ou la combinaison d'une liste.
    modifier_liste(biblio: &Biblio; id: String, nom: Option<String>, description: Option<String>, combinaison: Option<Combinaison>) -> Result<ResultatListes, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        biblio.modifier_liste(&id, nom, description, combinaison)
    }
}

commande! {
    /// Duplique une liste.
    dupliquer_liste(biblio: &Biblio; id: String) -> Result<ResultatListes, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        biblio.dupliquer_liste(&id)
    }
}

commande! {
    /// Informations affichées avant la suppression d'une liste.
    infos_suppression(biblio: &Biblio; id: String) -> Result<InfosSuppression, String>
    { famille: "listes", ecrit: false, local: false, mode: async, chemins: [] }
    {
        biblio.infos_suppression(&id)
    }
}

commande! {
    /// Supprime une liste (`liste_affichee` : la liste actuellement affichée, pour rediriger la vue).
    supprimer_liste(biblio: &Biblio; id: String, liste_affichee: Option<String>) -> Result<ResultatListes, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        biblio.supprimer_liste(&id, liste_affichee.as_deref())
    }
}

commande! {
    /// Destinations possibles pour déplacer une liste.
    destinations_liste(biblio: &Biblio; id: String) -> Result<Vec<Destination>, String>
    { famille: "listes", ecrit: false, local: false, mode: async, chemins: [] }
    {
        biblio.destinations_liste(&id)
    }
}

commande! {
    /// Déplace une liste sous un parent, à une position.
    deplacer_liste(biblio: &Biblio; id: String, parent: Option<String>, position: Option<usize>) -> Result<ResultatListes, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        biblio.deplacer_liste(&id, parent, position)
    }
}

commande! {
    /// Décale une liste d'un cran vers le haut ou le bas.
    decaler_liste(biblio: &Biblio; id: String, haut: bool) -> Result<ResultatListes, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        biblio.decaler_liste(&id, haut)
    }
}

commande! {
    /// Le dépôt d'une liste glissée sur une cible, à cette place, est-il possible ?
    place_depot_liste(biblio: &Biblio; glissee: String, cible: String, place: PlaceDepot) -> Result<bool, String>
    { famille: "listes", ecrit: false, local: false, mode: async, chemins: [] }
    {
        Ok(biblio.place_depot_liste(&glissee, &cible, place))
    }
}

commande! {
    /// Dépose une liste glissée sur une cible, à la place indiquée.
    deposer_liste(biblio: &Biblio; glissee: String, cible: String, place: PlaceDepot) -> Result<ResultatListes, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        biblio.deposer_liste(&glissee, &cible, place)
    }
}

commande! {
    /// Informations affichées avant la conversion d'une liste intelligente en liste de lecture.
    infos_conversion(biblio: &Biblio; id: String) -> Result<InfosConversion, String>
    { famille: "listes", ecrit: false, local: false, mode: async, chemins: [] }
    {
        biblio.infos_conversion(&id)
    }
}

commande! {
    /// Convertit une liste intelligente en liste de lecture.
    convertir_en_lecture(biblio: &Biblio; id: String) -> Result<ResultatListes, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        biblio.convertir_en_lecture(&id)
    }
}

commande! {
    /// Ajoute des livres à une liste de lecture.
    ajouter_livres_liste(biblio: &Biblio; id: String, livres: Vec<String>, position: Option<usize>) -> Result<ResultatListes, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        biblio.ajouter_livres_liste(&id, livres, position)
    }
}

commande! {
    /// Raison pour laquelle on ne peut pas déposer de livres sur cette liste (`None` : dépôt possible).
    depot_livres_possible(biblio: &Biblio; id: String, liste_affichee: Option<String>) -> Result<Option<String>, String>
    { famille: "listes", ecrit: false, local: false, mode: async, chemins: [] }
    {
        biblio.depot_livres_possible(&id, liste_affichee.as_deref())
    }
}

commande! {
    /// Retire des livres d'une liste de lecture.
    retirer_livres_liste(biblio: &Biblio; id: String, livres: Vec<String>) -> Result<ResultatListes, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        biblio.retirer_livres_liste(&id, livres)
    }
}

commande! {
    /// Décale des livres d'une liste de lecture d'un cran.
    decaler_livres_liste(biblio: &Biblio; id: String, livres: Vec<String>, haut: bool) -> Result<ResultatListes, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        biblio.decaler_livres_liste(&id, livres, haut)
    }
}

commande! {
    /// Déplace des livres dans une liste de lecture, à une position d'insertion de la vue.
    deplacer_livres_liste(biblio: &Biblio; id: String, livres: Vec<String>, requete: RequeteLivres, insertion: usize) -> Result<ResultatListes, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        biblio.deplacer_livres_liste(&id, livres, &requete, insertion)
    }
}

commande! {
    /// Déplace des groupes dans une liste de lecture.
    deplacer_groupes_liste(biblio: &Biblio; id: String, requete: RequeteLivres, groupes: Vec<String>, insertion: usize) -> Result<ResultatListes, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        biblio.deplacer_groupes_liste(&id, &requete, &groupes, insertion)
    }
}

commande! {
    /// Décale un groupe d'une liste de lecture d'un cran.
    decaler_groupe_liste(biblio: &Biblio; id: String, requete: RequeteLivres, groupe: String, haut: bool) -> Result<ResultatListes, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        biblio.decaler_groupe_liste(&id, &requete, &groupe, haut)
    }
}

commande! {
    /// Déplace des piles (séries) dans une liste de lecture.
    deplacer_piles_liste(biblio: &Biblio; id: String, requete: RequeteLivres, series: Vec<String>, insertion: usize) -> Result<ResultatListes, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        biblio.deplacer_piles_liste(&id, &requete, &series, insertion)
    }
}

commande! {
    /// Décale une pile (série) d'une liste de lecture d'un cran.
    decaler_pile_liste(biblio: &Biblio; id: String, requete: RequeteLivres, serie: String, haut: bool) -> Result<ResultatListes, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        biblio.decaler_pile_liste(&id, &requete, &serie, haut)
    }
}

commande! {
    /// Groupes de la vue (requête de livres).
    groupes_vue(biblio: &Biblio; requete: RequeteLivres) -> Result<Vec<GroupeVue>, String>
    { famille: "listes", ecrit: false, local: false, mode: async, chemins: [] }
    {
        biblio.groupes_vue(&requete)
    }
}

commande! {
    /// Catalogue des critères disponibles (aucun service).
    catalogue_criteres(; ) -> Result<CatalogueCriteres, String>
    { famille: "listes", ecrit: false, local: false, mode: async, chemins: [] }
    {
        Ok(listes_criteres::catalogue_criteres())
    }
}

commande! {
    /// Nouveau critère d'un type donné, en reprenant si possible l'ancien.
    nouveau_critere(; type_critere: String, ancien: Option<Critere>) -> Result<Critere, String>
    { famille: "listes", ecrit: false, local: false, mode: async, chemins: [] }
    {
        listes_criteres::nouveau_critere(&type_critere, ancien)
    }
}

commande! {
    /// Critères d'une liste existante (`id`) ou d'une nouvelle liste (`None`).
    lire_criteres(biblio: &Biblio; id: Option<String>) -> Result<EditeurListe, String>
    { famille: "listes", ecrit: false, local: false, mode: async, chemins: [] }
    {
        biblio.lire_criteres(id.as_deref())
    }
}

commande! {
    /// Aperçu du résultat des critères.
    apercu_criteres(biblio: &Biblio; id: Option<String>, criteres: CriteresListe) -> Result<Apercu, String>
    { famille: "listes", ecrit: false, local: false, mode: async, chemins: [] }
    {
        biblio.apercu_criteres(id.as_deref(), &criteres)
    }
}

commande! {
    /// Enregistre les critères d'une liste (création ou modification).
    enregistrer_criteres(biblio: &Biblio; id: Option<String>, criteres: CriteresListe, parent: Option<String>, position: Option<usize>, apres_liste: Option<String>) -> Result<ResultatListes, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: [] }
    {
        biblio.enregistrer_criteres(id.as_deref(), &criteres, parent, position, apres_liste.as_deref())
    }
}

commande! {
    /// Analyse un fichier .cbl (lecture seule) et rend le rapport de correspondance.
    analyser_cbl(biblio: &Biblio; chemin: String) -> Result<RapportCbl, String>
    { famille: "listes", ecrit: false, local: false, mode: async, chemins: ["chemin" => Lecture] }
    {
        biblio.analyser_cbl(&chemin)
    }
}

commande! {
    /// Importe un fichier .cbl comme liste de lecture.
    importer_cbl(biblio: &Biblio; chemin: String, nom: Option<String>, parent: Option<String>, position: Option<usize>, apres_liste: Option<String>) -> Result<ImportCbl, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: ["chemin" => Lecture] }
    {
        biblio.importer_cbl(&chemin, nom, parent, position, apres_liste.as_deref())
    }
}

commande! {
    /// Exporte une liste dans un fichier .cbl.
    exporter_cbl(biblio: &Biblio; id: String, chemin: String) -> Result<ExportCbl, String>
    { famille: "listes", ecrit: true, local: false, mode: async, chemins: ["chemin" => Ecriture] }
    {
        biblio.exporter_cbl(&id, &chemin)
    }
}

tranche!(
    etat_historique,
    annuler_derniere_action,
    etat_listes,
    arbre_listes,
    bilan_listes,
    creer_liste,
    renommer_liste,
    modifier_liste,
    dupliquer_liste,
    infos_suppression,
    supprimer_liste,
    destinations_liste,
    deplacer_liste,
    decaler_liste,
    place_depot_liste,
    deposer_liste,
    infos_conversion,
    convertir_en_lecture,
    ajouter_livres_liste,
    depot_livres_possible,
    retirer_livres_liste,
    decaler_livres_liste,
    deplacer_livres_liste,
    deplacer_groupes_liste,
    decaler_groupe_liste,
    deplacer_piles_liste,
    decaler_pile_liste,
    groupes_vue,
    catalogue_criteres,
    nouveau_critere,
    lire_criteres,
    apercu_criteres,
    enregistrer_criteres,
    analyser_cbl,
    importer_cbl,
    exporter_cbl
);
