//! `Services` : tous les services partagés par les commandes, sans aucune dépendance à Tauri.
//!
//! Application Tauri : chaque service est aussi un `tauri::State` (gardé par `app.rs`), ce qui
//! permet aux enveloppes générées de les recevoir ; les commandes neutres ne voient que
//! `&Biblio`, `&DossierData`… Serveur web : un seul [`Services`] est créé au démarrage
//! ([`Services::assembler`]) et le registre y prend ce dont chaque commande a besoin.

use super::emetteur::Emetteur;
use crate::biblio::Biblio;
use crate::commune::CompteCommun;
use crate::couvertures_communes::CacheCommun;
use crate::edition::Edition;
use crate::historique::Historique;
use crate::lecteur::Lecteur;
use crate::manquants::Manquants;
use crate::scripts::{ConfigScripts, Scripts};
use crate::surveillance::{self, Surveillance};
use crate::transfert::Transfert;
use crate::urls::BaseUrlImages;
#[cfg(any(test, feature = "app"))]
use crate::{maj::Maj, scripts_maj::MajScripts};
use comicrust_core::confinement::Perimetre;
use std::path::PathBuf;
use std::sync::Arc;

/// Dossier `data\` portable, résolu une fois au démarrage.
#[derive(Clone, Debug)]
pub struct DossierData(pub PathBuf);

/// Tous les services partagés. Clonable : chaque champ est un identifiant de ressource partagée.
#[derive(Clone)]
pub struct Services {
    /// Dossier `data\` (ou le volume de données du serveur).
    pub data: DossierData,
    /// Bibliothèque (lecture, listes, réglages…).
    pub biblio: Biblio,
    /// Lecteur (livres ouverts, pages).
    pub lecteur: Lecteur,
    /// Édition des fiches, conversion, renommage.
    pub edition: Edition,
    /// Transfert de la bibliothèque ComicRack.
    pub transfert: Transfert,
    /// Pile des actions annulables.
    pub historique: Historique,
    /// Scripts Python.
    pub scripts: Scripts,
    /// Livres manquants.
    pub manquants: Manquants,
    /// Surveillance de la base (`Arc` : le service s'arrête quand le dernier clone est libéré).
    pub surveillance: Arc<Surveillance>,
    /// Mise à jour intégrée.
    #[cfg(any(test, feature = "app"))]
    pub maj: Maj,
    /// Mise à jour des scripts d'exemple seuls.
    #[cfg(any(test, feature = "app"))]
    pub maj_scripts: MajScripts,
}

impl Services {
    /// Crée tous les services comme le fait `app.rs` au démarrage, les événements allant à
    /// `emetteur`. `data` : dossier de données ; `dossier_app` : dossier de l'exécutable.
    ///
    /// Utilisé par les tests du registre et par le futur serveur web ; l'application Tauri garde
    /// pour l'instant son propre câblage (états Tauri), à faire converger ensuite.
    pub fn assembler(data: PathBuf, dossier_app: PathBuf, emetteur: &Emetteur) -> Services {
        let scripts = ConfigScripts::portable(data.clone());
        Self::assembler_avec(
            data,
            dossier_app,
            emetteur,
            BaseUrlImages::tauri_plateforme(),
            scripts,
            None,
            Perimetre::illimite(),
            None,
        )
    }

    /// Comme [`Services::assembler`], avec la forme des adresses d'images et l'emplacement des
    /// scripts choisis, un cache de couvertures partagé, ce que le compte peut lire et la base
    /// commune qu'il utilise (serveur web).
    #[cfg_attr(not(any(test, feature = "app")), allow(unused_variables))]
    #[allow(clippy::too_many_arguments)]
    pub fn assembler_avec(
        data: PathBuf,
        dossier_app: PathBuf,
        emetteur: &Emetteur,
        urls: BaseUrlImages,
        config_scripts: ConfigScripts,
        couvertures: Option<Arc<CacheCommun>>,
        perimetre: Perimetre,
        commune: Option<CompteCommun>,
    ) -> Services {
        let biblio = Biblio::avec_urls(data.clone(), urls)
            .avec_couvertures_communes(couvertures)
            .avec_perimetre(perimetre)
            .avec_protection(config_scripts.protection())
            .avec_commune(commune);
        let lecteur = Lecteur::nouveau(data.clone(), biblio.clone());
        biblio.brancher_lecteur(lecteur.clone());
        let edition = Edition::nouvelle(biblio.clone(), lecteur.clone());
        let transfert = Transfert::nouveau(biblio.clone());
        let historique = biblio.historique();
        let rappel = emetteur.clone();
        historique.definir_notification(move |taille| {
            rappel.emettre("historique-change", serde_json::json!({ "taille": taille }));
        });
        let scripts =
            Scripts::nouveau(config_scripts, biblio.clone(), edition.clone(), lecteur.clone(), emetteur.sortie());
        let manquants = Manquants::nouveau(biblio.clone(), emetteur.sortie());
        let surveillance =
            Arc::new(Surveillance::demarrer(biblio.clone(), surveillance::PERIODE_SONDAGE, emetteur.sortie()));
        Services {
            #[cfg(any(test, feature = "app"))]
            maj: Maj::nouveau(data.clone(), dossier_app.clone(), crate::maj::installable(), emetteur.sortie()),
            #[cfg(any(test, feature = "app"))]
            maj_scripts: MajScripts::nouveau(dossier_app),
            data: DossierData(data),
            biblio,
            lecteur,
            edition,
            transfert,
            historique,
            scripts,
            manquants,
            surveillance,
        }
    }

    /// Remplace ces services (serveur web : droits du compte changés, compte supprimé) : demande l'arrêt des
    /// travaux et ferme les livres ouverts, lecture enregistrée. Rappelable.
    pub fn arreter(&self) {
        self.scripts.annuler_tout();
        self.biblio.arreter_scan();
        self.manquants.arreter();
        self.edition.annuler();
        self.lecteur.fermer_tout();
    }

    /// Après [`Services::arreter`], quand plus rien ne s'en sert : arrête la surveillance de la base et rompt
    /// le lien entre lecteur et bibliothèque, pour que la mémoire et les fils soient rendus.
    pub fn liberer(&self) {
        self.surveillance.arreter();
        self.biblio.debrancher_lecteur();
    }
}

/// Ce qu'une commande peut demander dans sa signature : un service (ou l'émetteur), pris dans
/// [`Services`] par le registre et dans l'état Tauri par l'enveloppe générée.
pub trait DepuisServices {
    /// Référence au service dans `services` (ou à `emetteur` pour [`Emetteur`]).
    fn prendre<'a>(services: &'a Services, emetteur: &'a Emetteur) -> &'a Self;
}

/// Implémente [`DepuisServices`] pour un type de service : `Type => champ`.
macro_rules! depuis_services {
    ($($(#[$cfg:meta])* $type:ty => $champ:ident),* $(,)?) => {$(
        $(#[$cfg])*
        impl DepuisServices for $type {
            fn prendre<'a>(services: &'a Services, _emetteur: &'a Emetteur) -> &'a Self {
                &services.$champ
            }
        }
    )*};
}

depuis_services!(
    DossierData => data,
    Biblio => biblio,
    Lecteur => lecteur,
    Edition => edition,
    Transfert => transfert,
    Historique => historique,
    Scripts => scripts,
    Manquants => manquants,
    #[cfg(any(test, feature = "app"))]
    Maj => maj,
    #[cfg(any(test, feature = "app"))]
    MajScripts => maj_scripts,
);

impl DepuisServices for Surveillance {
    fn prendre<'a>(services: &'a Services, _emetteur: &'a Emetteur) -> &'a Self {
        &services.surveillance
    }
}

impl DepuisServices for Emetteur {
    fn prendre<'a>(_services: &'a Services, emetteur: &'a Emetteur) -> &'a Self {
        emetteur
    }
}
