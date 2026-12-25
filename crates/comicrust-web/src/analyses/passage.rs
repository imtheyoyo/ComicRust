//! Une analyse automatique : ouvre la base, analyse, enregistre, referme. Rien n'est gardé en mémoire ensuite, et aucun
//! profil n'est ouvert : une page ouverte voit les changements par la surveillance de sa base, comme ceux d'un autre poste.

use super::exclusions::{Cle, Travail};
use crate::comptes::Droits;
use crate::http::Serveur;
use comicrust_core::confinement::Perimetre;
use comicrust_core::library::LibraryBook;
use comicrust_core::scanner::{Portee, ScanProgress, ScanReport, SkipReason, SkippedFolder};
use comicrust_core::store::copie::VerrouLong;
use comicrust_core::store::{new_book_id, Store, StoreConfig, SQLITE_FILE_NAME};
use comicrust_tauri::{biblio, commune, connexion};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::time::Duration;

/// Attente d'une réponse de MySQL pendant l'analyse.
const DELAI_MYSQL: Duration = Duration::from_secs(30);
/// Dossiers sautés détaillés dans l'état.
const SAUTES_MAX: usize = 50;

/// Pourquoi il n'y a pas de rapport.
pub enum Echec {
    /// Bibliothèque employée par une autre opération : plus tard.
    Occupee(String),
    /// Rien à faire avant le passage suivant.
    SansObjet(String),
    /// Nouvel essai plus tard. `detail` : pour un administrateur et le journal.
    Panne { detail: String },
}

fn panne(e: impl ToString) -> Echec {
    Echec::Panne { detail: e.to_string() }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Resultat {
    Terminee,
    Partielle,
    Interrompue,
    Echec,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DossierSaute {
    pub dossier: String,
    pub raison: String,
    pub livres: usize,
    pub message: String,
}

impl From<&SkippedFolder> for DossierSaute {
    fn from(s: &SkippedFolder) -> Self {
        let n = s.books;
        let suite = match n {
            0 => "sauté".to_string(),
            1 => "1 livre laissé tel quel".to_string(),
            n => format!("{n} livres laissés tels quels"),
        };
        let (raison, message) = match s.reason {
            SkipReason::Absent => ("absent", format!("Dossier absent : {suite}.")),
            SkipReason::Unreadable => ("illisible", format!("Dossier illisible : {suite}.")),
            SkipReason::Empty => ("vide", format!("Dossier vide, disque peut-être non monté : {suite}.")),
            SkipReason::Mass => (
                "disparition",
                format!("Trop de livres introuvables d'un coup : {suite}. S'ils ont été supprimés, lancer l'analyse à la main."),
            ),
        };
        DossierSaute { dossier: s.folder.display().to_string(), raison: raison.into(), livres: n, message }
    }
}

/// Dernière tentative d'une bibliothèque.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Passage {
    pub debut: String,
    pub fin: String,
    pub duree_secondes: u64,
    pub resultat: Resultat,
    pub message: Option<String>,
    pub fichiers: usize,
    pub ajoutes: usize,
    pub mis_a_jour: usize,
    pub deplaces: usize,
    pub retrouves: usize,
    pub manquants: usize,
    pub erreurs: usize,
    pub dossiers_sautes: Vec<DossierSaute>,
    pub autres_sautes: usize,
}

impl Passage {
    pub fn echec(message: Option<String>) -> Self {
        Passage {
            debut: String::new(),
            fin: String::new(),
            duree_secondes: 0,
            resultat: Resultat::Echec,
            message,
            fichiers: 0,
            ajoutes: 0,
            mis_a_jour: 0,
            deplaces: 0,
            retrouves: 0,
            manquants: 0,
            erreurs: 0,
            dossiers_sautes: Vec::new(),
            autres_sautes: 0,
        }
    }

    pub fn du_rapport(r: &ScanReport) -> Self {
        let (resultat, message) = match (r.cancelled, r.skipped.is_empty()) {
            (true, _) => {
                (Resultat::Interrompue, Some("Analyse interrompue pour laisser la place : elle reprendra.".into()))
            }
            (_, false) => (Resultat::Partielle, None),
            _ => (Resultat::Terminee, None),
        };
        Passage {
            resultat,
            fichiers: r.files_seen,
            ajoutes: r.added.len(),
            mis_a_jour: r.updated.len() - r.moved.len(),
            deplaces: r.moved.len(),
            retrouves: r.back.len(),
            manquants: r.missing.len(),
            erreurs: r.errors.len(),
            dossiers_sautes: r.skipped.iter().take(SAUTES_MAX).map(DossierSaute::from).collect(),
            autres_sautes: r.skipped.len().saturating_sub(SAUTES_MAX),
            ..Passage::echec(message)
        }
    }

    pub fn a_change(&self) -> bool {
        self.ajoutes + self.mis_a_jour + self.deplaces + self.retrouves + self.manquants > 0
    }
}

/// Analyse la bibliothèque `cle` dans le fil appelant.
pub fn analyser(s: &Serveur, cle: &Cle, travail: &Travail) -> Result<ScanReport, Echec> {
    match cle {
        Cle::Compte(profil) => personnelle(s, profil, travail),
        Cle::Commune => comicrust_core::db::avec_delai(DELAI_MYSQL, || commune(s, travail)),
    }
}

fn personnelle(s: &Serveur, profil: &str, travail: &Travail) -> Result<ScanReport, Echec> {
    let bac = match s.magasin.droits(profil) {
        None => return Err(Echec::SansObjet("Compte supprimé.".into())),
        Some(Droits::Tout) => s.bac.administrateur(),
        Some(Droits::Dossiers(d)) => s.bac.pour_compte(&d, None),
    };
    let perimetre = bac.perimetre();
    travail.lire_avec(perimetre);
    let dossier = s.profils.dossier(profil);
    let cfg = StoreConfig::Sqlite(dossier.join(SQLITE_FILE_NAME));
    // Partage changé depuis la dernière visite du compte.
    biblio::surveiller_partages(&dossier, perimetre, &cfg).map_err(panne)?;
    let mut store = Store::open_existing(&cfg).map_err(panne)?;
    let livres = store.load(None).map_err(panne)?.books;
    let mut filtre = perimetre.filtre();
    let (visibles, masques) = livres.into_iter().partition(|b: &LibraryBook| filtre.retient(b.file.as_deref()));
    drop(filtre);
    parcourir(&mut store, perimetre, visibles, masques, travail).map_err(|e| match e {
        Panne::Vide => sans_dossier(),
        Panne::Base(m) => panne(m),
    })
}

fn commune(s: &Serveur, travail: &Travail) -> Result<ScanReport, Echec> {
    let Some(c) = s.base.pour_analyse().and_then(|c| c.modifiable()) else {
        return Err(Echec::SansObjet("Aucune bibliothèque commune de ComicRust.".into()));
    };
    let source = &c.source;
    // Serveur arrêté ou muet : reconnu en quelques secondes.
    source.compter().map_err(panne)?;
    let (cfg, base) = c.ouvrir().map_err(panne)?;
    let masquer = |m: String| connexion::masquer(&m, &cfg);
    let occupee = || Echec::Occupee("Une autre opération utilise la bibliothèque commune.".into());
    let _verrou = VerrouLong::prendre(&cfg).map_err(|e| panne(masquer(e.to_string())))?.ok_or_else(occupee)?;
    // Comme pour un administrateur : chaque fichier ouvert passe par la table de correspondance.
    let table = source.table().clone();
    let perimetre = Perimetre::illimite().avec_garde(move |f| table.chemin_sur(f));
    travail.lire_avec(&perimetre);
    let erreur = |e: comicrust_core::Error| panne(masquer(e.to_string()));
    let mut store = Store::open_existing(&base).map_err(erreur)?;
    let livres = {
        let _tour = source.tour(commune::DELAI_COURT).ok_or_else(occupee)?;
        store.load(None).map_err(erreur)?.books
    };
    let r = parcourir(&mut store, &perimetre, livres, Vec::new(), travail);
    // Même après un échec, des lots ont pu être enregistrés.
    source.noter_ecriture();
    r.map_err(|e| match e {
        Panne::Vide => sans_dossier(),
        Panne::Base(m) => panne(masquer(m)),
    })
}

fn sans_dossier() -> Echec {
    Echec::SansObjet("Aucun dossier surveillé à analyser.".into())
}

enum Panne {
    Vide,
    Base(String),
}

fn parcourir(
    store: &mut Store,
    perimetre: &Perimetre,
    livres: Vec<LibraryBook>,
    masques: Vec<LibraryBook>,
    travail: &Travail,
) -> Result<ScanReport, Panne> {
    let base = |e: comicrust_core::Error| Panne::Base(e.to_string());
    let mut dossiers = store.folders().map_err(base)?;
    dossiers.retain(|d| perimetre.est_partage(d));
    if dossiers.is_empty() {
        return Err(Panne::Vide);
    }
    let portee = Portee { perimetre, masques: &masques, automatique: true };
    let progression = ScanProgress::default();
    let (mut rapport, ecritures) =
        store.scan_into_dans(portee, &dossiers, &livres, &progression, &travail.annule, new_book_id).map_err(base)?;
    // Fichiers déjà dans la base sous une autre fiche : pas « ajoutés ».
    let ignores: HashSet<String> = ecritures.into_iter().flat_map(|e| e.skipped).collect();
    rapport.added.retain(|b| !ignores.contains(&b.id));
    Ok(rapport)
}
