//! Mémoire des exécutions récentes d'un compte, pour qu'une page rechargée ou reconnectée retrouve son script
//! (`script_etat`), et filtre des événements trop nombreux ou trop gros.

use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

const EXECUTIONS: usize = 4;
const LIGNES: usize = 500;
/// Progressions transmises : 10 par seconde au plus.
const PERIODE: Duration = Duration::from_millis(100);
/// Images de progression : deux par seconde au plus. Un navigateur lent en garde beaucoup en attente.
const PERIODE_IMAGES: Duration = Duration::from_millis(500);
const IMAGE_MAX: usize = 512 * 1024;
/// Adresses à ouvrir et textes à copier, par exécution.
const DEMANDES: usize = 20;

#[derive(Default)]
struct Execution {
    id: String,
    journal: VecDeque<Value>,
    progression: Option<Value>,
    derniere: Option<Instant>,
    derniere_image: Option<Instant>,
    /// Une progression, ou son image, n'a pas encore été transmise.
    retenue: bool,
    image_retenue: bool,
    /// Un rappel la transmettra ([`Suivi::a_rappeler`]).
    rappel: bool,
    /// Question, formulaire ou liste sans réponse, suivi de ses vignettes.
    question: Vec<(String, Value)>,
    /// Toutes, dans l'ordre : un autre appareil doit les retrouver.
    demandes: Vec<(String, Value)>,
    fin: Vec<(String, Value)>,
}

#[derive(Default)]
pub struct Suivi(Mutex<VecDeque<Execution>>);

impl Execution {
    /// État complet de la progression, s'il est temps de le transmettre : ce qui a été retenu juste avant n'est pas perdu.
    fn transmettre(&mut self) -> Option<Value> {
        if self.derniere.is_some_and(|t| t.elapsed() < PERIODE) {
            return None;
        }
        self.derniere = Some(Instant::now());
        self.retenue = false;
        let mut etat = self.progression.clone();
        if self.derniere_image.is_some_and(|t| t.elapsed() < PERIODE_IMAGES) {
            etat.as_mut().and_then(Value::as_object_mut)?.remove("image");
        } else {
            self.image_retenue = false;
            if etat.as_ref().is_some_and(|e| e.get("image").is_some()) {
                self.derniere_image = Some(Instant::now());
            }
        }
        etat
    }

    /// Dans combien de temps transmettre ce qui est retenu (`None` : rien ne l'est, ou le script est fini).
    fn echeance(&self) -> Option<Duration> {
        let reste = |t: Option<Instant>, p: Duration| t.map_or(Duration::ZERO, |t| p.saturating_sub(t.elapsed()));
        let progression = reste(self.derniere, PERIODE);
        let image = reste(self.derniere_image, PERIODE_IMAGES).max(progression);
        let quand = if self.retenue { Some(progression) } else { self.image_retenue.then_some(image) };
        quand.filter(|_| self.fin.is_empty())
    }
}

impl Suivi {
    /// À appeler après chaque événement : délai avant [`Suivi::rappeler`], si une progression de `run` est retenue et que
    /// personne ne s'en charge déjà.
    pub fn a_rappeler(&self, run: &str) -> Option<Duration> {
        let mut g = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let x = g.iter_mut().find(|x| x.id == run).filter(|x| !x.rappel)?;
        let delai = x.echeance()?;
        x.rappel = true;
        Some(delai)
    }

    /// Transmet la progression retenue de `run`. Rend le délai du rappel suivant, s'il en faut un. `transmettre` est appelé
    /// sous le verrou : une progression plus récente ne peut pas passer devant.
    pub fn rappeler(&self, run: &str, transmettre: impl FnOnce(Value)) -> Option<Duration> {
        let mut g = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let x = g.iter_mut().find(|x| x.id == run)?;
        if x.echeance().is_some_and(|d| d.is_zero()) {
            if let Some(v) = x.transmettre() {
                transmettre(v);
            }
        }
        let suite = x.echeance();
        x.rappel = suite.is_some();
        suite
    }

    /// Note un événement ; rend ce qu'il faut transmettre au navigateur (`None` : rien).
    pub fn noter(&self, nom: &str, mut charge: Value) -> Option<Value> {
        let Some(genre) = nom.strip_prefix("script:") else { return Some(charge) };
        let id = charge.get("runId").and_then(Value::as_str).unwrap_or_default().to_string();
        let mut g = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if !g.iter().any(|x| x.id == id) {
            if g.len() == EXECUTIONS {
                g.pop_front();
            }
            g.push_back(Execution { id: id.clone(), ..Default::default() });
        }
        let x = g.iter_mut().find(|x| x.id == id)?;
        match genre {
            "journal" => {
                if x.journal.len() == LIGNES {
                    x.journal.pop_front();
                }
                x.journal.push_back(charge.clone());
            }
            "progression" => {
                if charge.get("image").and_then(Value::as_str).is_some_and(|i| i.len() > IMAGE_MAX) {
                    charge["image"] = json!("");
                }
                // Champs absents : inchangés.
                match (&mut x.progression, &charge) {
                    (Some(Value::Object(ancienne)), Value::Object(nouvelle)) => {
                        ancienne.extend(nouvelle.iter().map(|(k, v)| (k.clone(), v.clone())));
                    }
                    (p, _) => *p = Some(charge.clone()),
                }
                x.retenue = true;
                x.image_retenue |= charge.get("image").is_some();
                return x.transmettre();
            }
            "question" | "formulaire" | "choix" => x.question = vec![(nom.to_string(), charge.clone())],
            "vignette" => {
                if x.question.first().is_some_and(|(_, q)| q["reqId"] == charge["reqId"]) {
                    x.question.push((nom.to_string(), charge.clone()));
                }
            }
            "ouvrir-url" | "copier-texte" if x.demandes.len() >= DEMANDES => return None,
            "ouvrir-url" | "copier-texte" => {
                x.demandes.push((nom.to_string(), charge.clone()));
            }
            "fin" => {
                x.question.clear();
                x.fin = vec![(nom.to_string(), charge.clone())];
            }
            _ => x.fin.push((nom.to_string(), charge.clone())),
        }
        Some(charge)
    }

    /// La question `req` de `run` a reçu sa réponse.
    pub fn repondue(&self, run: &str, req: u64) {
        let mut g = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(x) = g.iter_mut().find(|x| x.id == run) {
            if x.question.first().is_some_and(|(_, q)| q["reqId"] == json!(req)) {
                x.question.clear();
            }
        }
    }

    /// Événements à rejouer pour retrouver l'état de `run`.
    pub fn etat(&self, run: &str) -> Value {
        let g = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(x) = g.iter().find(|x| x.id == run) else { return Value::Null };
        let journal = x.journal.iter().map(|c| ("script:journal".to_string(), c.clone()));
        let progression = x.progression.iter().map(|c| ("script:progression".to_string(), c.clone()));
        let suite = x.demandes.iter().chain(&x.question).chain(&x.fin).cloned();
        let evenements: Vec<Value> = journal
            .chain(progression)
            .chain(suite)
            .map(|(nom, charge)| json!({ "nom": nom, "charge": charge }))
            .collect();
        json!({ "runId": run, "evenements": evenements })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noms(v: &Value) -> Vec<&str> {
        v["evenements"].as_array().unwrap().iter().map(|e| e["nom"].as_str().unwrap()).collect()
    }

    #[test]
    fn etat_rejouable() {
        let s = Suivi::default();
        assert_eq!(s.etat("s1"), Value::Null);
        for i in 0..600 {
            s.noter("script:journal", json!({"runId": "s1", "texte": format!("{i}")}));
        }
        s.noter("script:progression", json!({"runId": "s1", "fraction": 0.5, "texte": "a"}));
        assert_eq!(s.noter("script:progression", json!({"runId": "s1", "detail": "b"})), None, "trop rapproché");
        s.noter("script:choix", json!({"runId": "s1", "reqId": 3}));
        s.noter("script:vignette", json!({"runId": "s1", "reqId": 3, "rang": 0}));
        s.noter("script:vignette", json!({"runId": "s1", "reqId": 2, "rang": 0}));
        let e = s.etat("s1");
        assert_eq!(noms(&e)[499..], ["script:journal", "script:progression", "script:choix", "script:vignette"]);
        assert_eq!(e["evenements"][0]["charge"]["texte"], "100");
        assert_eq!(
            e["evenements"][500]["charge"],
            json!({"runId": "s1", "fraction": 0.5, "texte": "a", "detail": "b"})
        );
        s.repondue("s1", 2);
        assert_eq!(noms(&s.etat("s1")).len(), 503);
        s.repondue("s1", 3);
        assert_eq!(noms(&s.etat("s1")).len(), 501);
        s.noter("script:fin", json!({"runId": "s1", "etat": "termine"}));
        s.noter("script:applique", json!({"runId": "s1"}));
        assert_eq!(noms(&s.etat("s1"))[501..], ["script:fin", "script:applique"]);
        for i in 2..=5 {
            s.noter("script:journal", json!({"runId": format!("s{i}"), "texte": ""}));
        }
        assert_eq!(s.etat("s1"), Value::Null, "les plus anciennes sont oubliées");
        assert!(s.noter("scan-termine", json!({})).is_some());
    }

    /// `progress(fraction, detail=…, image=…)` fait deux événements de suite : le second arrive aussi, sans autre appel.
    #[test]
    fn derniere_progression_transmise_apres_le_delai() {
        let s = Suivi::default();
        s.noter("script:progression", json!({"runId": "s1", "image": "data:0"}));
        std::thread::sleep(PERIODE);
        assert!(s.noter("script:progression", json!({"runId": "s1", "fraction": 1.0})).is_some());
        assert_eq!(s.noter("script:progression", json!({"runId": "s1", "detail": "d", "image": "data:1"})), None);
        let mut delai = s.a_rappeler("s1");
        assert_eq!(s.a_rappeler("s1"), None, "un seul rappel à la fois");
        let mut recus = Vec::new();
        while let Some(d) = delai {
            std::thread::sleep(d);
            delai = s.rappeler("s1", |v| recus.push(v));
            assert!(recus.len() < 5);
        }
        assert_eq!(recus[0], json!({"runId": "s1", "fraction": 1.0, "detail": "d"}));
        assert_eq!(recus.last().unwrap()["image"], "data:1");
        assert_eq!((recus.len(), s.a_rappeler("s1")), (2, None), "rien d'autre à transmettre");
        s.noter("script:progression", json!({"runId": "s1", "texte": "x"}));
        s.noter("script:progression", json!({"runId": "s1", "texte": "y"}));
        s.noter("script:fin", json!({"runId": "s1", "etat": "termine"}));
        assert_eq!(s.a_rappeler("s1"), None, "script fini");
    }

    #[test]
    fn image_de_progression_trop_grosse_retiree() {
        let s = Suivi::default();
        let c = json!({"runId": "s1", "image": "x".repeat(IMAGE_MAX + 1)});
        assert_eq!(s.noter("script:progression", c).unwrap()["image"], "");
        std::thread::sleep(PERIODE);
        let c = s.noter("script:progression", json!({"runId": "s1", "image": "data:x", "texte": "b"})).unwrap();
        assert_eq!(c, json!({"runId": "s1", "texte": "b"}), "image trop rapprochée");
        std::thread::sleep(PERIODE_IMAGES);
        let c = s.noter("script:progression", json!({"runId": "s1", "texte": "c"})).unwrap();
        assert_eq!(c["image"], "data:x", "envoyée avec la suivante");
        let n = (0..100).filter(|_| s.noter("script:copier-texte", json!({"runId": "s1", "texte": "t"})).is_some());
        assert_eq!(n.count(), DEMANDES);
        let gardees = noms(&s.etat("s1")).iter().filter(|n| **n == "script:copier-texte").count();
        assert_eq!(gardees, DEMANDES, "toutes retrouvées après un rechargement");
    }
}
