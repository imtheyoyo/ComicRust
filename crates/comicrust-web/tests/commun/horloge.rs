//! Horloge réglable de l'analyse automatique, et raccourcis de ses commandes.
#![allow(dead_code)]

use super::commun::Banc;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// 5 janvier 2027, midi en temps universel.
pub const MIDI: i64 = 1_799_150_400;
pub const HEURE: i64 = 3600;

/// (secondes depuis 1970, secondes depuis le démarrage)
#[derive(Clone)]
pub struct Horloge(Arc<Mutex<(i64, i64)>>);

impl Horloge {
    /// Remplace l'horloge du serveur, qui « vient de démarrer » à `maintenant`.
    pub fn poser(b: &Banc, maintenant: i64) -> Horloge {
        let h = Horloge(Arc::new(Mutex::new((maintenant, 0))));
        let lue = h.clone();
        b.serveur.analyses.regler_horloge(Box::new(move || {
            let (t, e) = *lue.0.lock().unwrap();
            (t, Duration::from_secs(e as u64))
        }));
        h
    }

    /// Du temps passe.
    pub fn avancer(&self, secondes: i64) {
        let mut g = self.0.lock().unwrap();
        *g = (g.0 + secondes, g.1 + secondes);
    }

    /// Quelqu'un change l'heure du système.
    pub fn regler(&self, secondes: i64) {
        self.0.lock().unwrap().0 = secondes;
    }

    pub fn maintenant(&self) -> i64 {
        self.0.lock().unwrap().0
    }
}

pub fn tour(b: &Banc) -> usize {
    b.serveur.analyses.tour(&b.serveur)
}

pub fn definir(b: &Banc, c: &str, quoi: &str, frequence: &str) -> Value {
    let args = json!({ "bibliotheque": quoi, "planification": { "frequence": frequence } });
    b.ok(c, "analyse_auto_definir", args)[quoi].clone()
}

pub fn etat(b: &Banc, c: &str, quoi: &str) -> Value {
    b.ok(c, "analyse_auto_lire", json!({}))[quoi].clone()
}

/// Date ISO rendue par le serveur, en secondes.
pub fn date(v: &Value) -> i64 {
    let t = v.as_str().unwrap_or_else(|| panic!("date attendue : {v}"));
    lire_iso(t)
}

fn lire_iso(t: &str) -> i64 {
    // `AAAA-MM-JJTHH:MM:SS±HH:MM`
    let n = |d: usize, l: usize| t[d..d + l].parse::<i64>().unwrap();
    let (a, m, j) = (n(0, 4), n(5, 2), n(8, 2));
    let (a2, m2) = if m > 2 { (a, m - 3) } else { (a - 1, m + 9) };
    let jours = 365 * a2 + a2 / 4 - a2 / 100 + a2 / 400 + (m2 * 306 + 5) / 10 + j - 1 - 719_468;
    let decalage = (n(20, 2) * 60 + n(23, 2)) * 60 * if &t[19..20] == "-" { -1 } else { 1 };
    jours * 86_400 + n(11, 2) * 3600 + n(14, 2) * 60 + n(17, 2) - decalage
}
