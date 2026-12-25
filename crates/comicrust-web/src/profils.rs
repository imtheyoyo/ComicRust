//! Un profil par compte : dossier de données propre, jeu de services, droits et canal d'événements.
//!
//! Les droits d'un compte sont fixés à l'ouverture de son profil ([`Bac`], [`Perimetre`]). Les changer
//! ([`Profils::changer_droits`]) remplace le profil entier, donc tous ses caches et fils de fond :
//! 1. la place du compte est verrouillée, aucune nouvelle requête n'obtient de profil ;
//! 2. l'ancien périmètre est révoqué : ses fils ne lisent plus aucun fichier, ses événements et les
//!    réponses des commandes en cours sont jetés ;
//! 3. les nouveaux droits sont enregistrés ;
//! 4. les travaux en cours sont arrêtés et attendus (délai borné), les livres ouverts fermés avec leur
//!    avancement ;
//! 5. la requête suivante ouvre un profil neuf, avec les nouveaux droits. Le front n'est prévenu
//!    qu'à ce moment : ce qu'il demande ensuite suit déjà les nouveaux droits.
//!
//! [`Perimetre`]: comicrust_core::confinement::Perimetre

use crate::analyses::exclusions::{Cle, Exclusions};
use crate::bac::Bac;
use crate::base_commune::Source;
use crate::scripts::suivi::Suivi;
use crate::scripts::ServiceScripts;
use crate::Erreur;
use comicrust_core::confinement::Perimetre;
use comicrust_tauri::commandes::emetteur::Emetteur;
use comicrust_tauri::commandes::services::Services;
use comicrust_tauri::commune::CompteCommun;
use comicrust_tauri::couvertures_communes::{CacheCommun, Limites};
use comicrust_tauri::urls::BaseUrlImages;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Once, PoisonError, RwLock, RwLockReadGuard, TryLockError};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

const PROGRESSION: &str = "script:progression";
/// Événements gardés pour un abonné lent avant d'en perdre.
const FILE_EVENEMENTS: usize = 1024;
/// Attente des travaux en cours d'un profil remplacé. Au-delà, ils finissent sans rien pouvoir lire.
const DELAI_ARRET: Duration = Duration::from_secs(15);
/// Idem sur la base commune, où une commande peut attendre un serveur MySQL muet.
const DELAI_ARRET_COMMUNE: Duration = Duration::from_secs(3);

/// Arrêt du conteneur : attente des scripts, puis du livre en cours d'écriture. Le `stop_grace_period` du compose est plus
/// long.
const ARRET_SCRIPTS: Duration = Duration::from_secs(10);
const ARRET_FICHIERS: Duration = Duration::from_secs(30);

/// Événement prêt à envoyer : nom et charge JSON en texte.
#[derive(Clone)]
pub struct Evenement {
    pub nom: String,
    pub charge: String,
    /// Droits du profil qui l'a émis (`None` : le serveur).
    source: Option<Perimetre>,
}

impl Evenement {
    /// Faux si les droits du compte ont changé depuis l'émission.
    pub fn est_valable(&self) -> bool {
        !self.source.as_ref().is_some_and(Perimetre::est_revoque)
    }
}

/// Services, droits et événements d'un compte.
pub struct Profil {
    pub services: Services,
    pub emetteur: Emetteur,
    pub evenements: broadcast::Sender<Evenement>,
    pub bac: Bac,
    /// Bibliothèque de ce compte. Ne change en place que lorsqu'un compte qui devait choisir configure sa
    /// bibliothèque personnelle ; tout autre changement remplace le profil.
    source: Mutex<Arc<Source>>,
    dossier: PathBuf,
    /// Exécutions de scripts récentes, pour une page rechargée.
    pub suivi: Arc<Suivi>,
    /// Tenue en lecture par chaque commande en cours.
    porte: RwLock<()>,
    /// Premier chargement de la base commune.
    preparation: Once,
}

fn droits_changes() -> Erreur {
    Erreur::nouvelle(
        409,
        "Les dossiers ou la bibliothèque de ce compte viennent de changer : recharger puis réessayer.",
    )
}

impl Profil {
    fn creer(
        data: PathBuf,
        couvertures: Arc<CacheCommun>,
        bac: Bac,
        evenements: broadcast::Sender<Evenement>,
        ouverture: &Ouverture,
    ) -> Result<Profil, Erreur> {
        std::fs::create_dir_all(&data).map_err(|e| Erreur::interne(format!("profil inutilisable : {e}")))?;
        let source = (ouverture.source)(&data);
        let commune = match &source {
            Source::Commune { source, suit_comicrack } => {
                let abonnes = evenements.clone();
                let presence = Box::new(move || abonnes.receiver_count() > 0);
                Some(CompteCommun::nouveau(source.clone(), &data, ouverture.admin, *suit_comicrack, presence))
            }
            _ => None,
        };
        let (tx, perimetre) = (evenements.clone(), bac.perimetre().clone());
        let suivi = Arc::new(Suivi::default());
        let memoire = suivi.clone();
        let transmettre = move |nom: &str, charge: Value| {
            if !perimetre.est_revoque() {
                // Personne à l'écoute : sans importance.
                let _ = tx.send(Evenement {
                    nom: nom.to_string(),
                    charge: charge.to_string(),
                    source: Some(perimetre.clone()),
                });
            }
        };
        let emetteur = Emetteur::nouveau(move |nom, charge| {
            let run = charge.get("runId").filter(|_| nom == PROGRESSION).and_then(Value::as_str).map(str::to_string);
            if let Some(charge) = memoire.noter(nom, charge) {
                transmettre(nom, charge);
            }
            // Progression retenue parce que trop rapprochée : transmise un peu plus tard, même sans suite.
            let Some((run, delai)) = run.and_then(|r| memoire.a_rappeler(&r).map(|d| (r, d))) else { return };
            let (memoire, transmettre) = (memoire.clone(), transmettre.clone());
            std::thread::spawn(move || {
                let mut suite = Some(delai);
                while let Some(d) = suite {
                    std::thread::sleep(d);
                    suite = memoire.rappeler(&run, |charge| transmettre(PROGRESSION, charge));
                }
            });
        });
        let scripts = ouverture.scripts.config_du_compte(data.clone(), &bac, ouverture.admin);
        let services = Services::assembler_avec(
            data.clone(),
            PathBuf::new(),
            &emetteur,
            BaseUrlImages::http("/api/couverture/", "/api/page/"),
            scripts,
            Some(couvertures),
            bac.perimetre().clone(),
            commune,
        );
        // Bibliothèque déjà configurée : ouverte tout de suite (les appels MCP n'ont pas d'étape
        // d'ouverture). Une erreur sera redonnée par `ouvrir_bibliotheque`. Base commune : voir `preparer`.
        if matches!(source, Source::Personnelle) {
            let _ = services.biblio.reprendre();
        }
        let source = Mutex::new(Arc::new(source));
        Ok(Profil {
            services,
            emetteur,
            evenements,
            bac,
            source,
            dossier: data,
            suivi,
            porte: RwLock::new(()),
            preparation: Once::new(),
        })
    }

    /// Charge la base commune à la première demande. Ni la place du compte ni la porte ne sont tenues : un serveur
    /// MySQL muet ne retarde pas un changement de droits. Les demandes simultanées attendent la première.
    pub fn preparer(&self) {
        // `force` : une panique pendant un premier essai ne condamne pas le profil.
        self.preparation.call_once_force(|_| {
            if matches!(&*self.source(), Source::Commune { .. }) {
                let _ = self.services.biblio.reprendre();
            }
        });
    }

    /// Bibliothèque choisie par ce compte.
    pub fn source(&self) -> Arc<Source> {
        self.source.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Le compte, qui devait choisir, vient de configurer sa bibliothèque personnelle.
    pub fn devenir_personnelle(&self) {
        *self.source.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(Source::Personnelle);
    }

    /// Dossier de données du compte.
    pub fn dossier(&self) -> &Path {
        &self.dossier
    }

    /// Les droits du compte ont-ils changé depuis l'ouverture de ce profil ?
    pub fn est_revoque(&self) -> bool {
        self.bac.perimetre().est_revoque()
    }

    fn entrer(&self) -> Option<RwLockReadGuard<'_, ()>> {
        let garde = self.porte.read().unwrap_or_else(PoisonError::into_inner);
        (!self.est_revoque()).then_some(garde)
    }

    /// Rend `r` s'il a été obtenu avec des droits toujours valables.
    pub fn valider<T>(&self, r: T) -> Result<T, Erreur> {
        if self.est_revoque() {
            return Err(droits_changes());
        }
        Ok(r)
    }

    /// Arrête les travaux et enregistre la lecture en cours.
    pub fn fermer(&self) {
        self.services.arreter();
    }

    /// Le profil est remplacé ou supprimé : attend ses travaux (au plus [`DELAI_ARRET`]), puis le libère.
    fn terminer(&self) {
        self.bac.perimetre().revoquer();
        self.fermer();
        let commune = matches!(&*self.source(), Source::Commune { .. });
        // Un script a le temps de s'arrêter, puis d'être tué.
        let court = commune && !self.services.scripts.occupe();
        let fin = Instant::now() + if court { DELAI_ARRET_COMMUNE } else { DELAI_ARRET };
        loop {
            let commandes_finies = !matches!(self.porte.try_write(), Err(TryLockError::WouldBlock));
            if commandes_finies && !self.services.biblio.est_occupee() && !self.services.scripts.occupe() {
                break;
            }
            if Instant::now() >= fin {
                eprintln!("profil remplacé alors qu'un travail n'est pas fini");
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        // Une commande qui finissait a pu ouvrir un livre ou noter une lecture.
        self.fermer();
        self.services.liberer();
    }
}

/// De quoi ouvrir un profil : droits et bibliothèque actuels du compte.
pub struct Ouverture<'a> {
    pub bac: Bac,
    pub admin: bool,
    pub scripts: Arc<ServiceScripts>,
    /// Bibliothèque choisie, d'après le dossier du profil.
    pub source: Box<dyn Fn(&Path) -> Source + 'a>,
}

/// Place d'un compte : son profil ouvert et son canal d'événements, qui survit au remplacement.
struct Place {
    profil: Mutex<Option<Arc<Profil>>>,
    evenements: broadcast::Sender<Evenement>,
}

impl Place {
    fn verrou(&self) -> MutexGuard<'_, Option<Arc<Profil>>> {
        self.profil.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Profils ouverts.
pub struct Profils {
    data: PathBuf,
    /// Une seule image par fichier, pour tous les comptes. Le droit de voir un livre se vérifie avant.
    couvertures: Arc<CacheCommun>,
    /// Verrou bref : ouvrir ou remplacer un profil ne bloque que son compte.
    places: Mutex<HashMap<String, Arc<Place>>>,
    /// Analyse automatique d'une bibliothèque, qui ne passe pas par un profil : arrêtée avant tout remplacement.
    exclusions: Exclusions,
}

impl Profils {
    pub fn nouveaux(data: PathBuf) -> Profils {
        let couvertures = CacheCommun::nouveau(data.join("commun").join("couvertures"), Limites::default());
        couvertures.lancer_menage();
        Profils { data, couvertures, places: Mutex::default(), exclusions: Exclusions::default() }
    }

    pub fn exclusions(&self) -> &Exclusions {
        &self.exclusions
    }

    /// Profil du compte, s'il est ouvert.
    pub fn ouvert(&self, cle: &str) -> Option<Arc<Profil>> {
        let place = self.verrou().get(cle).cloned();
        place.and_then(|p| p.verrou().clone())
    }

    /// Cache de couvertures commun aux comptes.
    pub fn couvertures(&self) -> &CacheCommun {
        &self.couvertures
    }

    fn verrou(&self) -> MutexGuard<'_, HashMap<String, Arc<Place>>> {
        self.places.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn place(&self, cle: &str) -> Arc<Place> {
        let nouvelle =
            || Arc::new(Place { profil: Mutex::default(), evenements: broadcast::channel(FILE_EVENEMENTS).0 });
        self.verrou().entry(cle.to_string()).or_insert_with(nouvelle).clone()
    }

    /// Profil du compte, créé au premier besoin (bloquant). `cle` : nom du dossier, aléatoire et
    /// jamais réutilisé (`Utilisateur::profil`). `ouverture` donne les droits actuels du compte, lus sous le
    /// verrou de sa place ; `None` : un compte supprimé entre-temps ne rouvre pas son profil. Une
    /// requête encore en cours pendant la suppression peut au pire recréer un dossier orphelin, que
    /// personne ne reprendra.
    pub fn obtenir<'a>(
        &self,
        cle: &str,
        ouverture: impl FnOnce() -> Option<Ouverture<'a>>,
    ) -> Result<Arc<Profil>, Erreur> {
        let place = self.place(cle);
        let mut g = place.verrou();
        if let Some(p) = g.as_ref() {
            return Ok(p.clone());
        }
        let Some(ouverture) = ouverture() else {
            self.verrou().remove(cle);
            return Err(Erreur::nouvelle(401, "Session expirée."));
        };
        let p = Arc::new(Profil::creer(
            self.dossier(cle),
            self.couvertures.clone(),
            ouverture.bac.clone(),
            place.evenements.clone(),
            &ouverture,
        )?);
        *g = Some(p.clone());
        Ok(p)
    }

    /// Change les droits du compte : `enregistrer` est appelé quand l'ancien profil ne peut plus rien
    /// lire ni répondre. Voir l'en-tête du module.
    pub fn changer_droits(&self, cle: &str, enregistrer: impl FnOnce() -> Result<(), Erreur>) -> Result<(), Erreur> {
        // Avant le verrou de la place, que l'analyse automatique peut demander.
        let analyse = self.exclusions.revoquer(Cle::Compte(cle.into()));
        let place = self.place(cle);
        let mut g = place.verrou();
        let ancien = g.take();
        if let Some(p) = &ancien {
            p.bac.perimetre().revoquer();
        }
        let r = enregistrer();
        if let Some(p) = ancien {
            p.terminer();
        }
        analyse.attendre(DELAI_ARRET);
        // Même en cas d'échec : le profil a été fermé, le front doit tout relire.
        let evenement = Evenement { nom: "dossiers-partages-modifies".into(), charge: "{}".into(), source: None };
        let _ = place.evenements.send(evenement);
        r
    }

    /// Dossier de données d'un compte.
    pub fn dossier(&self, cle: &str) -> PathBuf {
        self.data.join("profils").join(cle)
    }

    /// Change la bibliothèque du compte. Comme [`Profils::changer_droits`], sauf que `changer` n'est appelé
    /// qu'une fois l'ancien profil terminé, avancement enregistré.
    pub fn remplacer(&self, cle: &str, changer: impl FnOnce() -> Result<(), Erreur>) -> Result<(), Erreur> {
        let analyse = self.exclusions.reserver(Some(Cle::Compte(cle.into())));
        analyse.attendre(DELAI_ARRET);
        let place = self.place(cle);
        let mut g = place.verrou();
        if let Some(p) = g.take() {
            p.terminer();
        }
        let r = changer();
        let evenement = Evenement { nom: "bibliotheque-remplacee".into(), charge: "{}".into(), source: None };
        let _ = place.evenements.send(evenement);
        r
    }

    /// Travail (analyse, édition) en cours dans le profil ouvert de ce compte ?
    pub fn est_occupe(&self, cle: &str) -> bool {
        self.ouvert(cle).is_some_and(|p| p.services.biblio.est_occupee())
    }

    /// Envoie un événement du serveur à un compte, s'il a une page ouverte.
    pub fn emettre(&self, cle: &str, nom: &str, charge: &serde_json::Value) {
        if let Some(p) = self.verrou().get(cle) {
            let _ = p.evenements.send(Evenement { nom: nom.into(), charge: charge.to_string(), source: None });
        }
    }

    /// Bibliothèque de ce profil, pour [`Exclusions`].
    pub fn cle_analyse(profil: &Profil) -> Cle {
        match &*profil.source() {
            Source::Commune { .. } => Cle::Commune,
            _ => Cle::Compte(profil.dossier.file_name().unwrap_or_default().to_string_lossy().into_owned()),
        }
    }

    /// Compte supprimé : ferme ses services et met son dossier de côté, sans l'effacer.
    pub fn retirer(&self, identifiant: &str, cle: &str) -> Result<(), Erreur> {
        let analyse = self.exclusions.revoquer(Cle::Compte(cle.into()));
        analyse.attendre(DELAI_ARRET);
        let place = self.place(cle);
        let mut g = place.verrou();
        if let Some(p) = g.take() {
            p.terminer();
        }
        self.verrou().remove(cle);
        let dossier = self.dossier(cle);
        if !dossier.exists() {
            return Ok(());
        }
        let archives = self.data.join("profils-supprimes");
        let cible = archives.join(format!("{identifiant}-{cle}"));
        std::fs::create_dir_all(&archives)
            .and_then(|_| std::fs::rename(&dossier, cible))
            .map_err(|e| Erreur::interne(format!("profil non mis de côté : {e}")))
    }

    pub fn fermer_tout(&self) {
        let places: Vec<Arc<Place>> = self.verrou().values().cloned().collect();
        let profils: Vec<Arc<Profil>> = places.iter().filter_map(|p| p.verrou().clone()).collect();
        for p in &profils {
            p.fermer();
        }
        // Tous sont prévenus : l'attente est commune. Un fichier en cours de déplacement garde sa fiche à jour.
        let fin = Instant::now() + ARRET_FICHIERS;
        for p in &profils {
            let reste = fin.saturating_duration_since(Instant::now());
            p.services.scripts.fermer_borne(reste.min(ARRET_SCRIPTS), reste);
        }
    }
}

/// Exécute `travail` avec le profil rendu par `obtenir`. Droits changés avant de commencer : recommence
/// avec le nouveau profil. Pendant : le résultat est jeté (409).
pub fn avec_profil<T>(
    obtenir: impl Fn() -> Result<Arc<Profil>, Erreur>,
    travail: impl FnOnce(&Arc<Profil>) -> Result<T, Erreur>,
) -> Result<T, Erreur> {
    for _ in 0..3 {
        let p = obtenir()?;
        p.preparer();
        let Some(_garde) = p.entrer() else { continue };
        // Base commune : après une veille, elle est interrogée avant de répondre.
        p.services.surveillance.reveiller();
        let r = travail(&p);
        return p.valider(r)?;
    }
    Err(droits_changes())
}
