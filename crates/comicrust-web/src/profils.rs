//! Un profil par compte : dossier de données propre, jeu de services et canal d'événements.

use crate::Erreur;
use comicrust_tauri::commandes::emetteur::Emetteur;
use comicrust_tauri::commandes::services::Services;
use comicrust_tauri::couvertures_communes::{CacheCommun, Limites};
use comicrust_tauri::scripts::ConfigScripts;
use comicrust_tauri::urls::BaseUrlImages;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::broadcast;

/// Événements gardés pour un abonné lent avant d'en perdre.
const FILE_EVENEMENTS: usize = 1024;

/// Événement prêt à envoyer : nom et charge JSON en texte.
pub type Evenement = (String, String);

/// Services et événements d'un compte.
pub struct Profil {
    pub services: Services,
    pub emetteur: Emetteur,
    pub evenements: broadcast::Sender<Evenement>,
}

impl Profil {
    fn creer(data: PathBuf, couvertures: Arc<CacheCommun>) -> Result<Profil, Erreur> {
        std::fs::create_dir_all(&data).map_err(|e| Erreur::interne(format!("profil inutilisable : {e}")))?;
        let (evenements, _) = broadcast::channel::<Evenement>(FILE_EVENEMENTS);
        let tx = evenements.clone();
        let emetteur = Emetteur::nouveau(move |nom, charge| {
            // Personne à l'écoute : sans importance.
            let _ = tx.send((nom.to_string(), charge.to_string()));
        });
        let scripts = ConfigScripts::desactives(data.clone());
        let services = Services::assembler_avec(
            data,
            PathBuf::new(),
            &emetteur,
            BaseUrlImages::http("/api/couverture/", "/api/page/"),
            scripts,
            Some(couvertures),
        );
        // Bibliothèque déjà configurée : ouverte tout de suite (les appels MCP n'ont pas d'étape
        // d'ouverture). Une erreur sera redonnée par `ouvrir_bibliotheque`.
        let _ = services.biblio.reprendre();
        Ok(Profil { services, emetteur, evenements })
    }

    /// Arrête les travaux et enregistre la lecture en cours.
    pub fn fermer(&self) {
        self.services.biblio.arreter_scan();
        self.services.manquants.arreter();
        self.services.edition.annuler();
        self.services.lecteur.fermer_tout();
    }
}

/// Profils ouverts.
pub struct Profils {
    data: PathBuf,
    /// Une seule image par fichier, pour tous les comptes. Le droit de voir un livre se vérifie avant.
    couvertures: Arc<CacheCommun>,
    ouverts: Mutex<HashMap<String, Arc<Profil>>>,
}

impl Profils {
    pub fn nouveaux(data: PathBuf) -> Profils {
        let couvertures = CacheCommun::nouveau(data.join("commun").join("couvertures"), Limites::default());
        couvertures.lancer_menage();
        Profils { data, couvertures, ouverts: Mutex::default() }
    }

    /// Cache de couvertures commun aux comptes.
    pub fn couvertures(&self) -> &CacheCommun {
        &self.couvertures
    }

    fn verrou(&self) -> MutexGuard<'_, HashMap<String, Arc<Profil>>> {
        self.ouverts.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Profil du compte, créé au premier besoin (bloquant). `cle` : nom du dossier, aléatoire et
    /// jamais réutilisé (`Utilisateur::profil`). `existe` est vérifié sous le verrou : un compte
    /// supprimé entre-temps ne rouvre pas son profil. Une requête encore en cours pendant la
    /// suppression peut au pire recréer un dossier orphelin, que personne ne reprendra.
    pub fn obtenir(&self, cle: &str, existe: impl FnOnce() -> bool) -> Result<Arc<Profil>, Erreur> {
        let mut g = self.verrou();
        if !existe() {
            return Err(Erreur::nouvelle(401, "Session expirée."));
        }
        if let Some(p) = g.get(cle) {
            return Ok(p.clone());
        }
        let p = Arc::new(Profil::creer(self.data.join("profils").join(cle), self.couvertures.clone())?);
        g.insert(cle.to_string(), p.clone());
        Ok(p)
    }

    /// Compte supprimé : ferme ses services et met son dossier de côté, sans l'effacer.
    pub fn retirer(&self, identifiant: &str, cle: &str) -> Result<(), Erreur> {
        let mut g = self.verrou();
        if let Some(p) = g.remove(cle) {
            p.fermer();
        }
        let dossier = self.data.join("profils").join(cle);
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
        for p in self.verrou().values() {
            p.fermer();
        }
    }
}
