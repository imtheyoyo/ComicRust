//! Historique des actions annulables (« Annuler la dernière action », version 1.0.27).
//!
//! Une pile **en mémoire seulement** (perdue à la fermeture), plafonnée à [`TAILLE_MAX`] actions.
//! Chaque [`Action`] garde un libellé lisible (« Renommer la liste »…), la clé de la bibliothèque
//! où elle a été faite et un [`Inverse`] : de quoi défaire l'action.
//!
//! # Principe de l'annulation
//!
//! L'inverse est un **delta d'état** (avant / après), pas une commande rejouée. Pour les listes,
//! [`DeltaListes`] retient, pour chaque liste dont la ligne a changé, la ligne d'avant et celle
//! d'après. À l'annulation, on relit les lignes courantes : si chacune est toujours égale à
//! l'« après », on remet l'« avant » ; sinon la liste a été modifiée depuis et l'annulation est
//! **refusée** (jamais de demi-annulation ni d'écrasement d'un travail plus récent).
//!
//! # Conflit, échec et plafond
//!
//! - **Conflit** (état courant différent de l'« après », ou écriture refusée parce que les listes
//!   ont été modifiées ailleurs) : `ok = false` avec un message en français, et l'entrée est
//!   **retirée** de la pile : elle ne pourra plus jamais s'appliquer, la garder bloquerait le bouton
//!   sur une action impossible.
//! - **Refus passager** (lecture seule, ComicRack lancé, enregistrement déjà en cours, base
//!   injoignable) : `ok = false` avec la raison, l'entrée **reste** (réessayer plus tard).
//! - **Annulation partielle** (fiches de la base de ComicRack, écrites une par une) : `ok = false`, le message nomme
//!   les livres non annulés, et l'entrée ne garde que ceux qui peuvent encore l'être.
//! - Une opération qui ne change rien, ou dont l'écriture échoue, n'empile rien.
//! - Au-delà de [`LIGNES_MAX`] lignes modifiées, rien n'est empilé **et la pile est vidée** : une
//!   action plus récente non annulable rendrait trompeuse l'annulation de celles d'avant.
//! - La pile est vidée dès que la bibliothèque ou la source des listes change (clé différente).
//!
//! # Ajouter un type d'action
//!
//! 1. Ajouter une variante à [`Inverse`] portant les données d'annulation (ex. `Fiches(DeltaFiches)`).
//! 2. Compléter les `match` de [`Inverse::annuler`] (appelle la méthode `annuler` du type de la
//!    variante, qui rend [`ErreurAnnulation::Conflit`] ou [`ErreurAnnulation::Impossible`]) et de
//!    [`Inverse::raison_refus`] (raison pour laquelle l'annulation est indisponible maintenant).
//! 3. Au point de l'action : `biblio.historique().empiler("Libellé", biblio.cle_historique(), inverse)`
//!    une fois l'action réussie (jamais avant).
//!
//! Aucune dépendance à Tauri : l'événement `historique-change` est émis par la fonction branchée
//! avec [`Historique::definir_notification`] (voir `app.rs`).

use crate::biblio::Biblio;
pub use crate::historique_fiches::{DeltaFiches, DeltaLecture, DeltaLectureCommune, DeltaRetrait, NOTE_COMICINFO};
use crate::reglages::VueListe;
use comicrust_core::lists_edit::ListRow;
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::SystemTime;

/// Nombre maximal d'actions gardées (la plus ancienne est oubliée au-delà).
pub const TAILLE_MAX: usize = 20;
/// Au-delà de ce nombre de lignes de listes modifiées par une action, elle n'est pas empilée.
pub const LIGNES_MAX: usize = 5000;

// ───────────────────────────── Types de l'IPC ─────────────────────────────

/// Réponse de `etat_historique`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EtatHistorique {
    /// Une annulation est possible maintenant (pile non vide et aucune raison de refus).
    pub peut_annuler: bool,
    /// Nom lisible de la dernière action (même quand l'annulation est momentanément refusée).
    pub libelle: Option<String>,
    /// Nombre d'actions annulables.
    pub taille: usize,
    /// Pourquoi l'annulation est indisponible (lecture seule…), `None` si elle est possible.
    pub raison_refus: Option<String>,
}

/// Réponse de `annuler_derniere_action`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultatAnnulation {
    /// Libellé de l'action visée (vide s'il n'y avait rien à annuler).
    pub libelle: String,
    /// L'action a été annulée.
    pub ok: bool,
    /// Raison en français quand `ok` est faux ; après une annulation réussie, mise en garde
    /// éventuelle (« le fichier ComicInfo.xml n'est pas restauré »).
    pub message: Option<String>,
    /// Livres dont la fiche a changé (identifiants) : le front rafraîchit ses vues.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub livres: Vec<String>,
}

// ───────────────────────────── Erreurs ─────────────────────────────

/// Pourquoi une annulation n'a pas eu lieu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErreurAnnulation {
    /// L'état a changé depuis l'action : elle ne pourra plus être annulée (entrée retirée).
    Conflit(String),
    /// Refus passager (lecture seule, opération en cours, erreur d'écriture…) : l'entrée reste.
    Impossible(String),
    /// Une partie seulement est annulée. L'entrée ne garde que ce qui peut encore l'être
    /// ([`Historique::garder_reste`]) ; sans reste, elle est retirée.
    Partielle(String),
}

// ───────────────────────────── Delta des listes ─────────────────────────────

/// Une ligne de liste qui a changé : `avant` absent = créée, `apres` absent = supprimée.
#[derive(Debug, Clone, PartialEq)]
pub struct LigneDelta {
    pub id: String,
    pub avant: Option<ListRow>,
    pub apres: Option<ListRow>,
}

/// Différence entre deux états des listes (seules les lignes différentes sont gardées), et les
/// vues mémorisées effacées avec les listes supprimées (réinjectées à l'annulation).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeltaListes {
    pub lignes: Vec<LigneDelta>,
    /// Entrées de `vue.listes` (comicrust-tauri.json) retirées par la suppression : (clé, vue).
    pub vues: Vec<(String, Option<VueListe>)>,
}

impl DeltaListes {
    /// Lignes qui diffèrent entre `avant` et `apres` (comparées par identifiant, sans tenir compte
    /// de la casse ni de l'ordre des lignes).
    pub fn calculer(avant: &[ListRow], apres: &[ListRow]) -> Self {
        let par_id = |l: &[ListRow]| -> HashMap<String, usize> {
            l.iter().enumerate().map(|(i, r)| (r.id.to_ascii_lowercase(), i)).collect()
        };
        let (ia, ib) = (par_id(avant), par_id(apres));
        let mut lignes = Vec::new();
        for r in avant {
            let apres_r = ib.get(&r.id.to_ascii_lowercase()).map(|&i| &apres[i]);
            if apres_r != Some(r) {
                lignes.push(LigneDelta { id: r.id.clone(), avant: Some(r.clone()), apres: apres_r.cloned() });
            }
        }
        for r in apres {
            if !ia.contains_key(&r.id.to_ascii_lowercase()) {
                lignes.push(LigneDelta { id: r.id.clone(), avant: None, apres: Some(r.clone()) });
            }
        }
        DeltaListes { lignes, vues: Vec::new() }
    }

    pub fn est_vide(&self) -> bool {
        self.lignes.is_empty()
    }

    /// Lignes obtenues en remettant l'« avant » dans `courantes`, ou le conflit si une ligne
    /// concernée n'est plus égale à l'« après ». L'ordre des lignes non touchées est conservé.
    pub fn restaurer(&self, courantes: &[ListRow]) -> Result<Vec<ListRow>, ErreurAnnulation> {
        let conflit = || {
            ErreurAnnulation::Conflit(
                "La liste a été modifiée depuis : annulation impossible (l'action est retirée de l'historique).".into(),
            )
        };
        let index: HashMap<String, usize> =
            courantes.iter().enumerate().map(|(i, r)| (r.id.to_ascii_lowercase(), i)).collect();
        // Contrôle complet d'abord : rien n'est touché si une seule ligne diffère.
        for l in &self.lignes {
            let actuelle = index.get(&l.id.to_ascii_lowercase()).map(|&i| &courantes[i]);
            if actuelle != l.apres.as_ref() {
                return Err(conflit());
            }
        }
        let mut sortie: Vec<Option<ListRow>> = courantes.iter().cloned().map(Some).collect();
        let mut a_ajouter = Vec::new();
        for l in &self.lignes {
            let place = index.get(&l.id.to_ascii_lowercase()).copied();
            match (place, &l.avant) {
                (Some(i), Some(avant)) => sortie[i] = Some(avant.clone()),
                (Some(i), None) => sortie[i] = None,
                (None, Some(avant)) => a_ajouter.push(avant.clone()),
                (None, None) => {}
            }
        }
        let mut v: Vec<ListRow> = sortie.into_iter().flatten().collect();
        v.extend(a_ajouter);
        Ok(v)
    }

    /// Annule : remet les lignes d'avant dans les listes de `biblio`, puis les vues mémorisées.
    pub fn annuler(&self, biblio: &Biblio) -> Result<(), ErreurAnnulation> {
        biblio.annuler_delta_listes(self)
    }
}

// ───────────────────────────── Inverse, action, pile ─────────────────────────────

/// De quoi défaire une action. Une variante par famille d'actions annulables.
#[derive(Debug, Clone)]
pub enum Inverse {
    /// Opération sur les listes (création, renommage, suppression, déplacement, livres…).
    Listes(DeltaListes),
    /// Fiches de livres modifiées (« Modifier N livres », script, renommage / déplacement de
    /// fichiers) : fiches d'avant et fichiers à remettre (`historique_fiches.rs`).
    Fiches(DeltaFiches),
    /// « Marquer comme lu / non lu » : lecture d'avant et avancement local.
    Lecture(DeltaLecture),
    /// La même action sur la base commune du serveur : avancement du compte seulement.
    LectureCommune(DeltaLectureCommune),
    /// « Retirer de la bibliothèque » (mode ComicRust) : fiches à réinsérer.
    Retrait(DeltaRetrait),
}

impl Inverse {
    /// Défait l'action (une méthode `annuler` par variante).
    pub fn annuler(&self, biblio: &Biblio) -> Result<(), ErreurAnnulation> {
        match self {
            Inverse::Listes(d) => d.annuler(biblio),
            Inverse::Fiches(d) => d.annuler(biblio),
            Inverse::Lecture(d) => d.annuler(biblio),
            Inverse::LectureCommune(d) => d.annuler(biblio),
            Inverse::Retrait(d) => d.annuler(biblio),
        }
    }

    /// Pourquoi l'annulation est indisponible maintenant (`None` : possible).
    pub fn raison_refus(&self, biblio: &Biblio) -> Option<String> {
        match self {
            Inverse::Listes(_) => biblio.raison_listes_non_modifiables(),
            Inverse::Fiches(d) => d.raison_refus(biblio),
            Inverse::Lecture(d) => d.fiches.raison_refus(biblio),
            Inverse::LectureCommune(_) => None,
            Inverse::Retrait(d) => d.raison_refus(biblio),
        }
    }

    /// Mise en garde à montrer après une annulation réussie (ce qui n'a pas été remis en état).
    pub fn note_succes(&self) -> Option<String> {
        match self {
            Inverse::Fiches(d) if d.entrees.iter().any(|e| e.info_ecrit) => Some(NOTE_COMICINFO.into()),
            _ => None,
        }
    }
}

/// Une action annulable.
#[derive(Debug, Clone)]
pub struct Action {
    /// Numéro unique (pour retirer exactement cette entrée).
    pub numero: u64,
    /// Nom lisible (« Renommer la liste »).
    pub libelle: String,
    pub horodatage: SystemTime,
    /// Bibliothèque / source où l'action a été faite (voir [`Biblio::cle_historique`]).
    pub cle_biblio: String,
    pub inverse: Inverse,
}

#[derive(Default)]
struct Interne {
    pile: VecDeque<Action>,
    suivant: u64,
    /// Plafond de lignes par action (tests : abaissé pour ne pas créer 5000 listes).
    lignes_max: Option<usize>,
    /// Livres touchés par l'annulation en cours (voir [`Historique::noter_livres`]).
    livres_touches: Vec<String>,
    /// Ce qu'une annulation partielle laisse à annuler (voir [`Historique::garder_reste`]).
    reste: Option<Inverse>,
    notification: Option<Arc<dyn Fn(usize) + Send + Sync>>,
}

/// Historique des actions annulables. Se clone (partage la même pile) : une copie est dans
/// [`Biblio`], une autre est l'état Tauri.
#[derive(Clone, Default)]
pub struct Historique {
    interne: Arc<Mutex<Interne>>,
}

impl std::fmt::Debug for Historique {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Historique").field("taille", &self.taille()).finish()
    }
}

impl Historique {
    pub fn nouveau() -> Self {
        Self::default()
    }

    fn verrou(&self) -> MutexGuard<'_, Interne> {
        self.interne.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Nombre de lignes de listes modifiées au-delà duquel une action n'est pas empilée.
    pub fn lignes_max(&self) -> usize {
        self.verrou().lignes_max.unwrap_or(LIGNES_MAX)
    }

    #[cfg(test)]
    pub(crate) fn definir_lignes_max(&self, n: usize) {
        self.verrou().lignes_max = Some(n);
    }

    /// Note des livres dont la fiche vient d'être changée par une annulation (rendus dans
    /// [`ResultatAnnulation::livres`]).
    pub fn noter_livres(&self, ids: impl IntoIterator<Item = String>) {
        self.verrou().livres_touches.extend(ids);
    }

    /// Livres notés depuis le dernier appel, sans doublon.
    fn prendre_livres(&self) -> Vec<String> {
        let mut v = std::mem::take(&mut self.verrou().livres_touches);
        let mut vus = std::collections::HashSet::new();
        v.retain(|i| vus.insert(i.to_ascii_lowercase()));
        v
    }

    /// Annulation partielle en cours : ce qui remplacera l'action dans la pile.
    pub(crate) fn garder_reste(&self, reste: Option<Inverse>) {
        self.verrou().reste = reste;
    }

    pub(crate) fn prendre_reste(&self) -> Option<Inverse> {
        self.verrou().reste.take()
    }

    fn remplacer(&self, numero: u64, inverse: Inverse) {
        if let Some(a) = self.verrou().pile.iter_mut().find(|a| a.numero == numero) {
            a.inverse = inverse;
        }
        self.notifier();
    }

    /// Branche la fonction appelée (avec la taille de la pile) après chaque empilement,
    /// annulation ou vidage : elle émet l'événement `historique-change`.
    pub fn definir_notification(&self, f: impl Fn(usize) + Send + Sync + 'static) {
        self.verrou().notification = Some(Arc::new(f));
    }

    /// Appelle la notification hors verrou.
    fn notifier(&self) {
        let (f, n) = {
            let g = self.verrou();
            (g.notification.clone(), g.pile.len())
        };
        if let Some(f) = f {
            f(n);
        }
    }

    /// Empile une action réussie. Une pile faite dans une autre bibliothèque est vidée d'abord ;
    /// au-delà de [`TAILLE_MAX`], la plus ancienne est oubliée. Renvoie le numéro de l'action.
    pub fn empiler(&self, libelle: impl Into<String>, cle_biblio: impl Into<String>, inverse: Inverse) -> u64 {
        let cle_biblio = cle_biblio.into();
        let numero = {
            let mut g = self.verrou();
            if g.pile.back().is_some_and(|a| a.cle_biblio != cle_biblio) {
                g.pile.clear();
            }
            g.suivant += 1;
            let numero = g.suivant;
            g.pile.push_back(Action {
                numero,
                libelle: libelle.into(),
                horodatage: SystemTime::now(),
                cle_biblio,
                inverse,
            });
            while g.pile.len() > TAILLE_MAX {
                g.pile.pop_front();
            }
            numero
        };
        self.notifier();
        numero
    }

    /// Vide la pile.
    pub fn vider(&self) {
        let etait_vide = {
            let mut g = self.verrou();
            let v = g.pile.is_empty();
            g.pile.clear();
            v
        };
        if !etait_vide {
            self.notifier();
        }
    }

    /// Vide la pile si ses actions viennent d'une autre bibliothèque que `cle`.
    pub fn vider_si_autre(&self, cle: &str) {
        let autre = self.verrou().pile.back().is_some_and(|a| a.cle_biblio != cle);
        if autre {
            self.vider();
        }
    }

    pub fn taille(&self) -> usize {
        self.verrou().pile.len()
    }

    /// Dernière action (copie).
    pub fn sommet(&self) -> Option<Action> {
        self.verrou().pile.back().cloned()
    }

    /// Retire l'action `numero` (faite ou devenue inapplicable). Faux si elle n'y est plus.
    pub fn retirer(&self, numero: u64) -> bool {
        let retiree = {
            let mut g = self.verrou();
            match g.pile.iter().position(|a| a.numero == numero) {
                Some(i) => g.pile.remove(i).is_some(),
                None => false,
            }
        };
        if retiree {
            self.notifier();
        }
        retiree
    }

    /// Après l'annulation d'une action sur des fiches : les lignes des livres ont un nouveau compteur.
    /// Pour chaque `(identifiant en minuscules, ancien compteur, nouveau compteur)`, les entrées des
    /// autres actions sur fiches dont le compteur « après » était l'ancien prennent le nouveau (voir
    /// [`crate::historique_fiches::EntreeFiche::compteur_avant`]) ; les autres gardent leur valeur et
    /// resteront en conflit.
    pub fn rechainer(&self, changements: &[(String, i64, i64)]) {
        let mut g = self.verrou();
        for a in g.pile.iter_mut() {
            let entrees = match &mut a.inverse {
                Inverse::Fiches(d) => &mut d.entrees,
                Inverse::Lecture(d) => &mut d.fiches.entrees,
                _ => continue,
            };
            for e in entrees {
                let id = e.avant.id.to_ascii_lowercase();
                for (cid, ancien, nouveau) in changements {
                    if *cid == id && e.compteur == *ancien {
                        e.compteur = *nouveau;
                    }
                }
            }
        }
    }

    /// Complète l'inverse `Listes` de l'action `numero` avec les vues mémorisées effacées.
    pub fn joindre_vues(&self, numero: u64, vues: Vec<(String, Option<VueListe>)>) {
        let mut g = self.verrou();
        if let Some(Action { inverse: Inverse::Listes(d), .. }) = g.pile.iter_mut().find(|a| a.numero == numero) {
            d.vues = vues;
        }
    }

    /// État à montrer au front ; `raison_refus` : indisponibilité calculée par l'appelant.
    pub fn etat(&self, raison_refus: Option<String>) -> EtatHistorique {
        let g = self.verrou();
        let libelle = g.pile.back().map(|a| a.libelle.clone());
        let taille = g.pile.len();
        EtatHistorique { peut_annuler: taille > 0 && raison_refus.is_none(), libelle, taille, raison_refus }
    }
}

impl Biblio {
    /// L'historique (partagé : copie de l'état Tauri).
    pub fn historique(&self) -> Historique {
        self.historique.clone()
    }

    /// Clé de la bibliothèque et de la source des listes (empreinte : ne contient aucun mot de
    /// passe). Les actions d'une autre clé ne s'annulent pas.
    pub fn cle_historique(&self) -> String {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        format!("{:?}", self.source()).hash(&mut h);
        format!("{:?}", self.source_listes().ok()).hash(&mut h);
        format!("{:016x}", h.finish())
    }

    /// Vide la pile si la bibliothèque ou la source a changé depuis les dernières actions.
    pub fn synchroniser_historique(&self) {
        self.historique.vider_si_autre(&self.cle_historique());
    }

    /// État de l'historique, avec la raison pour laquelle l'annulation est indisponible.
    pub fn etat_historique(&self) -> EtatHistorique {
        self.synchroniser_historique();
        let raison = self.historique.sommet().and_then(|a| a.inverse.raison_refus(self));
        self.historique.etat(raison)
    }

    /// Annule la dernière action. Une impossibilité (conflit, lecture seule…) n'est pas une
    /// erreur : `ok = false` et `message` (voir le module pour le sort de l'entrée).
    pub fn annuler_derniere_action(&self) -> Result<ResultatAnnulation, String> {
        self.synchroniser_historique();
        let Some(action) = self.historique.sommet() else {
            return Ok(ResultatAnnulation {
                libelle: String::new(),
                ok: false,
                message: Some("Rien à annuler.".into()),
                livres: Vec::new(),
            });
        };
        let refus = |message: String, livres: Vec<String>| ResultatAnnulation {
            libelle: action.libelle.clone(),
            ok: false,
            message: Some(message),
            livres,
        };
        if let Some(raison) = action.inverse.raison_refus(self) {
            return Ok(refus(raison, Vec::new()));
        }
        self.historique.prendre_livres();
        let res = action.inverse.annuler(self);
        let livres = self.historique.prendre_livres();
        match res {
            Ok(()) => {
                self.historique.retirer(action.numero);
                Ok(ResultatAnnulation {
                    libelle: action.libelle.clone(),
                    ok: true,
                    message: action.inverse.note_succes(),
                    livres,
                })
            }
            Err(ErreurAnnulation::Conflit(m)) => {
                self.historique.retirer(action.numero);
                Ok(refus(m, livres))
            }
            Err(ErreurAnnulation::Impossible(m)) => Ok(refus(m, livres)),
            Err(ErreurAnnulation::Partielle(m)) => {
                match self.historique.prendre_reste() {
                    Some(reste) => self.historique.remplacer(action.numero, reste),
                    None => drop(self.historique.retirer(action.numero)),
                }
                Ok(refus(m, livres))
            }
        }
    }
}
