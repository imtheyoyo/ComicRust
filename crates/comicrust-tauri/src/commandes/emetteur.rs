//! Émetteur d'événements neutre : remplace `tauri::AppHandle` dans les commandes qui émettent
//! (`scan-progression`, `edition-terminee`, `transfert-progression`…).
//!
//! Application Tauri : le rappel appelle `AppHandle::emit` (voir `pont_tauri`, fonction `app`).
//! Serveur web (version Docker) : le rappel alimente le flux SSE. Tests : il range les événements
//! dans un `Vec`. Les services (`Scripts`, `Manquants`, `Surveillance`…) gardent leur propre type
//! d'événement ; [`Emetteur::sortie`] les branche sur le `pour_le_front()` existant de chacun.

use serde_json::Value;
use std::sync::Arc;

/// Rappel d'émission : nom de l'événement (`"scan-termine"`), charge JSON (camelCase).
type Rappel = dyn Fn(&str, Value) + Send + Sync;

/// Émetteur d'événements vers le front (clonable, partagé).
#[derive(Clone)]
pub struct Emetteur(Arc<Rappel>);

impl Emetteur {
    /// Crée un émetteur à partir d'un rappel.
    pub fn nouveau(rappel: impl Fn(&str, Value) + Send + Sync + 'static) -> Self {
        Self(Arc::new(rappel))
    }

    /// Émetteur qui jette tout (tests, usages sans front).
    pub fn muet() -> Self {
        Self::nouveau(|_, _| {})
    }

    /// Émet l'événement `nom` avec sa charge.
    pub fn emettre(&self, nom: &str, charge: Value) {
        (self.0)(nom, charge);
    }

    /// Sortie d'un service : convertit son événement (`pour_le_front()`) puis l'émet. C'est le
    /// seul endroit qui branche les événements des services sur le front.
    pub fn sortie<E: PourLeFront + 'static>(&self) -> Arc<dyn Fn(E) + Send + Sync> {
        let emetteur = self.clone();
        Arc::new(move |evenement: E| {
            let (nom, charge) = evenement.pour_le_front();
            emetteur.emettre(nom, charge);
        })
    }
}

/// Événement d'un service, convertible en (nom, charge) pour le front : implémenté pour chaque
/// type d'événement qui a déjà une méthode `pour_le_front()`.
pub trait PourLeFront: Send + Sync {
    /// Nom de l'événement et sa charge JSON.
    fn pour_le_front(&self) -> (&'static str, Value);
}

/// Implémente [`PourLeFront`] en déléguant à la méthode du même nom du type.
macro_rules! pour_le_front {
    ($($type:ty),* $(,)?) => {$(
        impl PourLeFront for $type {
            fn pour_le_front(&self) -> (&'static str, Value) {
                <$type>::pour_le_front(self)
            }
        }
    )*};
}

pour_le_front!(
    crate::biblio::EvenementScan,
    crate::edition::EvenementEdition,
    crate::manquants::EvenementManquants,
    crate::scripts::EvenementScript,
    crate::surveillance::EvenementBase,
    crate::maj::EvenementMaj,
    crate::transfert::EvenementTransfert,
);

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn la_sortie_d_un_service_passe_par_pour_le_front() {
        let recus: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
        let r = recus.clone();
        let emetteur = Emetteur::nouveau(move |nom, charge| r.lock().unwrap().push((nom.to_string(), charge)));
        let sortie = emetteur.sortie::<crate::biblio::EvenementScan>();
        sortie(crate::biblio::EvenementScan::Progression { fait: 3, total: 10 });
        let attendu = crate::biblio::EvenementScan::Progression { fait: 3, total: 10 }.pour_le_front();
        let recus = recus.lock().unwrap();
        assert_eq!(recus.len(), 1);
        assert_eq!((recus[0].0.as_str(), recus[0].1.clone()), (attendu.0, attendu.1));
        // L'émetteur muet ne plante pas.
        Emetteur::muet().emettre("x", Value::Null);
    }
}
