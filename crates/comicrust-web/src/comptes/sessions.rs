//! Sessions en mémoire (un redémarrage du serveur déconnecte tout le monde). Seule l'empreinte du
//! jeton de cookie est gardée.

use super::{aleatoire_hexa, empreinte_jeton, Utilisateur};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Durée d'une session sans activité.
pub const DUREE: Duration = Duration::from_secs(30 * 24 * 3600);
const PAR_COMPTE_MAX: usize = 50;

/// Ce que la session sait du compte au moment de la connexion ; à comparer au compte actuel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Titulaire {
    pub identifiant: String,
    pub profil: String,
    pub generation: u64,
}

impl From<&Utilisateur> for Titulaire {
    fn from(u: &Utilisateur) -> Self {
        Titulaire { identifiant: u.identifiant.clone(), profil: u.profil.clone(), generation: u.generation }
    }
}

struct Session {
    titulaire: Titulaire,
    expire: Instant,
}

#[derive(Default)]
pub struct Sessions(Mutex<HashMap<String, Session>>);

impl Sessions {
    fn verrou(&self) -> MutexGuard<'_, HashMap<String, Session>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Ouvre une session ; rend la valeur du cookie.
    pub fn creer(&self, u: &Utilisateur) -> String {
        let jeton = aleatoire_hexa(32);
        let mut g = self.verrou();
        let maintenant = Instant::now();
        g.retain(|_, s| s.expire > maintenant);
        let du_compte = |s: &Session| s.titulaire.identifiant == u.identifiant;
        while g.values().filter(|s| du_compte(s)).count() >= PAR_COMPTE_MAX {
            let Some(k) = g.iter().filter(|(_, s)| du_compte(s)).min_by_key(|(_, s)| s.expire).map(|(k, _)| k.clone())
            else {
                break;
            };
            g.remove(&k);
        }
        g.insert(empreinte_jeton(&jeton), Session { titulaire: u.into(), expire: maintenant + DUREE });
        jeton
    }

    /// Titulaire d'un cookie connu ; `prolonger` : repousse l'échéance.
    pub fn titulaire(&self, jeton: &str, prolonger: bool) -> Option<Titulaire> {
        let cle = empreinte_jeton(jeton);
        let mut g = self.verrou();
        let s = g.get_mut(&cle)?;
        let maintenant = Instant::now();
        if s.expire <= maintenant {
            g.remove(&cle);
            return None;
        }
        if prolonger {
            s.expire = maintenant + DUREE;
        }
        Some(s.titulaire.clone())
    }

    pub fn fermer(&self, jeton: &str) {
        self.verrou().remove(&empreinte_jeton(jeton));
    }

    /// Garde la session du cookie après un changement de mot de passe fait par elle.
    pub fn renouveler(&self, jeton: &str, u: &Utilisateur) {
        if let Some(s) = self.verrou().get_mut(&empreinte_jeton(jeton)) {
            if s.titulaire.identifiant == u.identifiant && s.titulaire.profil == u.profil {
                s.titulaire = u.into();
            }
        }
    }

    /// Ferme toutes les sessions du compte.
    pub fn fermer_compte(&self, identifiant: &str) {
        self.verrou().retain(|_, s| s.titulaire.identifiant != identifiant);
    }
}
