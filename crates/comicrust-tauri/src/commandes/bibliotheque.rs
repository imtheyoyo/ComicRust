//! Famille « bibliotheque » : ouverture de la bibliothèque, connexions MySQL, liste des livres,
//! dossiers surveillés et état de la base. Contrats : `docs/tauri/ipc-bibliotheque.md` et
//! `docs/tauri/ipc-surveillance.md`. Les commandes `async` s'exécutent hors du fil principal
//! (ouverture MySQL, lecture de fichiers : ne jamais figer la fenêtre).

use super::macros::{commande, tranche};
use super::services::DossierData;
use crate::biblio::{Biblio, ChoixPremierDemarrage, EtatBiblio, LivreDetail, PageLivres, PagePiles, RequeteLivres};
use crate::lecteur::Lecteur;
use crate::scripts::Scripts;
use crate::surveillance::{EtatBase, Surveillance};

commande! {
    /// Ouvre la bibliothèque choisie (ou signale le premier démarrage).
    ouvrir_bibliotheque(biblio: &Biblio, scripts: &Scripts;) -> Result<EtatBiblio, String>
    { famille: "bibliotheque", ecrit: true, local: false, mode: async, chemins: [] }
    {
        let etat = biblio.reprendre()?;
        if !etat.premier_demarrage {
            // Automatismes `Startup` des scripts (une fois par session, s'ils sont activés).
            scripts.bibliotheque_ouverte();
        }
        Ok(etat)
    }
}

commande! {
    /// Enregistre le choix du premier démarrage (autonome ou lié à ComicRack) et ouvre la base.
    configurer_premier_demarrage(biblio: &Biblio, scripts: &Scripts; choix: ChoixPremierDemarrage) -> Result<EtatBiblio, String>
    { famille: "bibliotheque", ecrit: true, local: false, mode: async, chemins: [] }
    {
        let etat = biblio.configurer(&choix)?;
        scripts.bibliotheque_ouverte();
        Ok(etat)
    }
}

commande! {
    /// État de la connexion à la base (en ligne / hors ligne), pour l'affichage initial.
    etat_base(biblio: &Biblio;) -> Result<EtatBase, String>
    { famille: "bibliotheque", ecrit: false, local: false, mode: async, chemins: [] }
    {
        Ok(biblio.etat_base())
    }
}

commande! {
    /// Bouton « Réessayer » : sondage immédiat de la base ; renvoie l'état à jour.
    reessayer_base(surveillance: &Surveillance;) -> Result<EtatBase, String>
    { famille: "bibliotheque", ecrit: false, local: false, mode: async, chemins: [] }
    {
        Ok(surveillance.reessayer())
    }
}

commande! {
    /// Teste une connexion MySQL saisie (mot de passe jamais renvoyé ni inclus dans les erreurs).
    test_connexion_mysql(data: &DossierData; cible: crate::connexion::CibleTest, parametres: crate::connexion::ParametresMysql) -> Result<crate::connexion::ResultatTest, String>
    // `ecrit` : la cible « autonome » crée le schéma de ComicRust dans la base testée.
    { famille: "bibliotheque", ecrit: true, local: false, mode: async, chemins: [] }
    {
        crate::connexion::tester(&data.0, cible, &parametres)
    }
}

commande! {
    /// Connexions MySQL enregistrées, sans mot de passe (« défini oui / non » seulement).
    lire_connexions_mysql(data: &DossierData;) -> Result<crate::connexion::ConnexionsMysql, String>
    { famille: "bibliotheque", ecrit: false, local: false, mode: async, chemins: [] }
    {
        crate::connexion::lire_connexions(&data.0)
    }
}

commande! {
    /// Premier démarrage avec MySQL : base de ComicRust (SQLite ou MySQL) ou base ComicRack saisie.
    configurer_mysql(biblio: &Biblio, scripts: &Scripts; choix: crate::connexion::ChoixMysql) -> Result<EtatBiblio, String>
    { famille: "bibliotheque", ecrit: true, local: false, mode: async, chemins: [] }
    {
        let etat = biblio.configurer_mysql(&choix)?;
        scripts.bibliotheque_ouverte();
        Ok(etat)
    }
}

commande! {
    /// Une fenêtre de la liste (recherche, tri et regroupement faits ici).
    lister_livres(biblio: &Biblio; requete: RequeteLivres) -> Result<PageLivres, String>
    { famille: "bibliotheque", ecrit: false, local: false, mode: async, chemins: [] }
    {
        biblio.lister(&requete)
    }
}

commande! {
    /// Piles de la vue empilée par série (même requête que `lister_livres`).
    lister_piles(biblio: &Biblio; requete: RequeteLivres) -> Result<PagePiles, String>
    { famille: "bibliotheque", ecrit: false, local: false, mode: async, chemins: [] }
    {
        biblio.lister_piles(&requete)
    }
}

commande! {
    /// Fiche complète d'un livre.
    detail_livre(biblio: &Biblio, lecteur: &Lecteur; id: String) -> Result<LivreDetail, String>
    { famille: "bibliotheque", ecrit: false, local: false, mode: async, chemins: [] }
    {
        let mut d = biblio.detail(&id)?;
        // La lecture faite dans ComicRust prime quand elle est plus avancée (parité avec egui).
        lecteur.completer_detail(&mut d);
        Ok(d)
    }
}

commande! {
    /// Dossiers de BD surveillés.
    lister_dossiers(biblio: &Biblio;) -> Result<Vec<String>, String>
    { famille: "bibliotheque", ecrit: false, local: false, mode: async, chemins: [] }
    {
        biblio.dossiers()
    }
}

commande! {
    /// Ajoute un dossier surveillé ; renvoie la liste à jour.
    ajouter_dossier(biblio: &Biblio; chemin: String) -> Result<Vec<String>, String>
    { famille: "bibliotheque", ecrit: true, local: false, mode: async, chemins: ["chemin" => Lecture] }
    {
        biblio.ajouter_dossier(&chemin)
    }
}

commande! {
    /// Retire un dossier surveillé ; renvoie la liste à jour.
    retirer_dossier(biblio: &Biblio; chemin: String) -> Result<Vec<String>, String>
    { famille: "bibliotheque", ecrit: true, local: false, mode: async, chemins: [] }
    {
        biblio.retirer_dossier(&chemin)
    }
}

tranche!(
    ouvrir_bibliotheque,
    configurer_premier_demarrage,
    etat_base,
    reessayer_base,
    test_connexion_mysql,
    lire_connexions_mysql,
    configurer_mysql,
    lister_livres,
    lister_piles,
    detail_livre,
    lister_dossiers,
    ajouter_dossier,
    retirer_dossier
);
