//! Qui travaille sur une bibliothèque : une analyse automatique à la fois sur le serveur, jamais avec une opération
//! demandée par un compte sur la même bibliothèque.
//!
//! La demande d'un compte passe toujours devant : elle **réserve** la bibliothèque, ce qui arrête l'analyse automatique
//! en cours et en interdit une nouvelle tant que la réservation dure. Un travail qui continue après la réservation (analyse
//! manuelle, script, migration) est ensuite reconnu à l'état de ses services.

use crate::Erreur;
use comicrust_core::confinement::Perimetre;
use comicrust_tauri::commandes::occupation::DEJA_EN_COURS;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// Attente de la fin d'une analyse automatique qui cède la place.
pub const DELAI_CEDER: Duration = Duration::from_secs(15);

/// Bibliothèque : celle d'un compte (nom de son profil), ou la commune.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Cle {
    Compte(String),
    Commune,
}

struct EnCours {
    cle: Cle,
    annule: Arc<AtomicBool>,
    perimetre: Option<Perimetre>,
    /// Les droits du compte changent : plus rien ne doit être lu avec les anciens.
    revoque: bool,
}

#[derive(Default)]
struct Etat {
    en_cours: Option<EnCours>,
    reservees: HashMap<Cle, usize>,
    toutes: usize,
    ferme: bool,
}

#[derive(Default)]
pub struct Exclusions {
    etat: Mutex<Etat>,
    fini: Condvar,
}

/// Analyse automatique en cours ; finie quand elle est libérée.
pub struct Travail<'a> {
    exclusions: &'a Exclusions,
    pub annule: Arc<AtomicBool>,
}

impl Travail<'_> {
    /// Droits avec lesquels l'analyse lit les fichiers.
    pub fn lire_avec(&self, p: &Perimetre) {
        let mut g = self.exclusions.verrou();
        if let Some(t) = g.en_cours.as_mut() {
            if t.revoque {
                p.revoquer();
            }
            t.perimetre = Some(p.clone());
        }
    }
}

impl Drop for Travail<'_> {
    fn drop(&mut self) {
        self.exclusions.verrou().en_cours = None;
        self.exclusions.fini.notify_all();
    }
}

/// Bibliothèque réservée (`None` : toutes), jusqu'à la libération.
#[must_use = "la réservation prend fin dès qu'elle est abandonnée"]
pub struct Reservation<'a> {
    exclusions: &'a Exclusions,
    cle: Option<Cle>,
}

impl Reservation<'_> {
    fn vise(&self, cle: &Cle) -> bool {
        self.cle.as_ref().is_none_or(|c| c == cle)
    }

    /// Attend la fin de l'analyse automatique. Faux : elle ne s'est pas arrêtée à temps.
    pub fn attendre(&self, delai: Duration) -> bool {
        let g = self.exclusions.verrou();
        let vise = |e: &mut Etat| e.en_cours.as_ref().is_some_and(|t| self.vise(&t.cle));
        let (mut g, _) =
            self.exclusions.fini.wait_timeout_while(g, delai, vise).unwrap_or_else(PoisonError::into_inner);
        !vise(&mut g)
    }

    /// Comme [`Reservation::attendre`], `409` si elle ne s'arrête pas.
    pub fn exiger(self) -> Result<Self, Erreur> {
        if self.attendre(DELAI_CEDER) {
            return Ok(self);
        }
        Err(Erreur::nouvelle(
            409,
            format!("Une analyse automatique de cette bibliothèque est {DEJA_EN_COURS} : réessayer dans un instant."),
        ))
    }
}

impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        let mut g = self.exclusions.verrou();
        match &self.cle {
            None => g.toutes -= 1,
            Some(c) => {
                if let Some(n) = g.reservees.get_mut(c) {
                    *n -= 1;
                    if *n == 0 {
                        g.reservees.remove(c);
                    }
                }
            }
        }
    }
}

impl Exclusions {
    fn verrou(&self) -> MutexGuard<'_, Etat> {
        self.etat.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Début d'une analyse automatique. `None` : une autre est en cours, la bibliothèque est réservée ou le serveur s'arrête.
    pub fn commencer(&self, cle: &Cle) -> Option<Travail<'_>> {
        let mut g = self.verrou();
        if g.ferme || g.en_cours.is_some() || g.toutes > 0 || g.reservees.contains_key(cle) {
            return None;
        }
        let annule = Arc::new(AtomicBool::new(false));
        let t = EnCours { cle: cle.clone(), annule: annule.clone(), perimetre: None, revoque: false };
        g.en_cours = Some(t);
        Some(Travail { exclusions: self, annule })
    }

    /// Bibliothèque analysée en ce moment.
    pub fn en_cours(&self) -> Option<Cle> {
        self.verrou().en_cours.as_ref().map(|t| t.cle.clone())
    }

    /// Arrête l'analyse automatique de cette bibliothèque (`None` : toutes) et en interdit une autre. N'attend pas.
    pub fn reserver(&self, cle: Option<Cle>) -> Reservation<'_> {
        self.prendre(cle, false)
    }

    /// Comme [`Exclusions::reserver`], quand les droits du compte changent.
    pub fn revoquer(&self, cle: Cle) -> Reservation<'_> {
        self.prendre(Some(cle), true)
    }

    fn prendre(&self, cle: Option<Cle>, revoquer: bool) -> Reservation<'_> {
        let mut g = self.verrou();
        match &cle {
            None => g.toutes += 1,
            Some(c) => *g.reservees.entry(c.clone()).or_default() += 1,
        }
        if let Some(t) = g.en_cours.as_mut().filter(|t| cle.as_ref().is_none_or(|c| *c == t.cle)) {
            t.annule.store(true, Ordering::Relaxed);
            if revoquer {
                t.revoque = true;
                if let Some(p) = &t.perimetre {
                    p.revoquer();
                }
            }
        }
        Reservation { exclusions: self, cle }
    }

    /// Arrêt du serveur : plus aucune analyse ; celle qui est en cours garde ce qu'elle a lu. N'attend pas.
    pub fn fermer(&self) -> Reservation<'_> {
        self.verrou().ferme = true;
        self.reserver(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_demande_passe_devant() {
        let e = Exclusions::default();
        let (lea, bob) = (Cle::Compte("lea".into()), Cle::Compte("bob".into()));
        let t = e.commencer(&lea).unwrap();
        assert!(e.commencer(&bob).is_none(), "une seule à la fois sur le serveur");
        let autre = e.reserver(Some(bob.clone()));
        assert!(!t.annule.load(Ordering::Relaxed), "autre bibliothèque : l'analyse continue");
        assert!(autre.attendre(Duration::ZERO));
        drop(autre);

        let r = e.revoquer(lea.clone());
        assert!(t.annule.load(Ordering::Relaxed) && !r.attendre(Duration::ZERO));
        // Droits lus juste après le changement : jamais employés.
        let p = Perimetre::illimite();
        t.lire_avec(&p);
        assert!(p.est_revoque());
        drop(t);
        assert!(r.attendre(Duration::ZERO));
        assert!(e.commencer(&lea).is_none(), "réservée");
        assert!(e.commencer(&bob).is_some());
        drop(r);
        assert!(e.commencer(&lea).is_some());
        let tout = e.reserver(None);
        assert!(e.commencer(&Cle::Commune).is_none());
        drop(tout);
        drop(e.fermer());
        assert!(e.commencer(&lea).is_none());
    }
}
