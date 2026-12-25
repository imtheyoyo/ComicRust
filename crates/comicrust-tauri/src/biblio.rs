//! Bibliothèque : ouverture (autonome ou liée à ComicRack, en lecture seule), liste filtrée /
//! triée / regroupée, détail d'un livre, dossiers surveillés, analyse (scan), couvertures.
//!
//! Aucune dépendance à Tauri : tout est testé ici (SQLite autonome, scan d'un dossier de CBZ).
//! Les commandes de `app.rs` ne font qu'appeler ces fonctions. Logique reprise de la version
//! egui (`library/mod.rs`, `library/scan.rs`, assistant `setup_window.rs`), dupliquée (voir le
//! plan : on ne touche pas à `crates/comicrust`).

use crate::commandes::occupation;
use crate::commune::CompteCommun;
use crate::connexion::{self, ChoixMysql, SourceBase, TypeStore};
use crate::couvertures;
use crate::couvertures_communes::CacheCommun;
use crate::reglages::{self, Mode, Reglages};
use crate::tri::{self, ClefTri, Regroupement};
use crate::urls::BaseUrlImages;
use comicrust_core::confinement::Perimetre;
use comicrust_core::db::{ComicDatabase, DbConfig};
use comicrust_core::library::LibraryBook;
use comicrust_core::scanner::{is_case_sensitive, path_key, Portee, ScanProgress, SCAN_THREADS};
use comicrust_core::store::copie::VerrouLong;
use comicrust_core::store::{new_book_id, Store, StoreConfig, SQLITE_FILE_NAME};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Fenêtre maximale d'un `lister_livres`.
pub const NOMBRE_MAX: usize = 5000;
/// Chargements au plus par `ouvrir` quand les fiches changent pendant le chargement.
const ESSAIS_CHARGEMENT: u32 = 3;
/// Période d'émission de `scan-progression`.
const PERIODE_PROGRESSION: Duration = Duration::from_millis(200);

// ───────────────────────────── Types de l'IPC ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EtatBiblio {
    pub mode: Mode,
    pub nb_livres: usize,
    pub premier_demarrage: bool,
    /// D'où viennent les livres : SQLite, MySQL (base de ComicRust ou de ComicRack) ou `ComicDb.xml`.
    pub source: SourceBase,
    /// Mode autonome SQLite dont la base (`data\comicrust.db`) n'existe pas (copie du dossier
    /// faite sans elle…) : chemin attendu. Avec `premier_demarrage` : le front propose l'assistant
    /// (« Créer une nouvelle base » ou choisir une autre bibliothèque) au lieu du seul message
    /// « base ComicRust introuvable » (tauri-v0.9.1). Rien n'est créé sans ce choix.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_absente: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChoixPremierDemarrage {
    pub mode: Mode,
    /// Mode ComicRack : `ComicRack.ini` (MySQL) ou `ComicDb.xml` ; absent = recherche automatique.
    pub chemin_ini: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SensTri {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Groupe {
    #[default]
    Aucun,
    Serie,
    Editeur,
    Scenariste,
    Annee,
    Arc,
    Genre,
    Format,
    /// État de lecture (Non lu / En cours / Lu).
    #[serde(rename = "etat")]
    Etat,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequeteLivres {
    pub recherche: Option<String>,
    pub tri: String,
    pub sens_tri: SensTri,
    pub groupe: Option<Groupe>,
    pub debut: usize,
    pub nombre: usize,
    /// Liste affichée (`docs/tauri/ipc-listes.md`) ; absente : toute la bibliothèque.
    #[serde(default)]
    pub liste: Option<String>,
    /// Pile ouverte (vue empilée par série) : seuls les livres de cette série sont listés. Titre tel
    /// que renvoyé par `lister_piles` (`(sans série)` pour les livres sans série).
    #[serde(default)]
    pub serie: Option<String>,
    /// Filtre rapide (puces du front) : `"non_lu"`, `"en_cours"`, `"lu"` ou `"manquant"`. Absent ou
    /// `null` : tous les livres. Autre valeur : erreur. Se combine (ET) avec `recherche`, `liste`
    /// et la pile ouverte, et s'applique à `lister_livres`, `lister_piles` et au total. Voir
    /// [`FiltreRapide`] pour la définition de chaque valeur.
    #[serde(default)]
    pub filtre: Option<String>,
}

/// Filtre rapide d'une requête de livres (champ `filtre` de [`RequeteLivres`]).
///
/// Les trois états de lecture sont disjoints et complets pour un livre qui a un fichier :
/// - `Lu` : livre lu (`has_been_read`, seuil de 95 % comme ComicRack) ;
/// - `EnCours` : progression > 0 (page courante ou dernière page lue) sans être lu ;
/// - `NonLu` : aucune progression et pas lu ;
/// - `Manquant` : fichier introuvable, d'après l'état « manquant » déjà en mémoire (même règle que
///   la liste « Livres manquants » : [`crate::manquants::est_manquant`]), sans accès au disque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FiltreRapide {
    NonLu,
    EnCours,
    Lu,
    Manquant,
}

impl FiltreRapide {
    /// Interprète la valeur de l'IPC ; `None` (ou texte vide) : pas de filtre.
    pub(crate) fn depuis_texte(t: Option<&str>) -> Result<Option<Self>, String> {
        match t.map(str::trim) {
            None | Some("") => Ok(None),
            Some("non_lu") => Ok(Some(Self::NonLu)),
            Some("en_cours") => Ok(Some(Self::EnCours)),
            Some("lu") => Ok(Some(Self::Lu)),
            Some("manquant") => Ok(Some(Self::Manquant)),
            Some(autre) => {
                Err(format!("filtre inconnu : « {autre} » (valeurs acceptées : non_lu, en_cours, lu, manquant)"))
            }
        }
    }

    /// Le livre est-il retenu par ce filtre ? Calcul en mémoire uniquement.
    pub(crate) fn retient(self, b: &LibraryBook) -> bool {
        let avance = b.last_page_read.unwrap_or(0) > 0 || b.current_page.unwrap_or(0) > 0;
        match self {
            Self::Lu => b.has_been_read(),
            Self::EnCours => avance && !b.has_been_read(),
            Self::NonLu => !avance && !b.has_been_read(),
            Self::Manquant => crate::manquants::est_manquant(b),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LivreResume {
    pub id: String,
    pub titre: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub serie: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub numero: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub editeur: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub annee: Option<i32>,
    /// Volume (colonne « N° » : `v2 #3` comme egui).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<i32>,
    /// Mois de parution (colonne « Parution » : `03/1991` comme egui).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mois: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenariste: Option<String>,
    /// Note de 0 à 5 (colonne « Note » : étoiles).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<f32>,
    /// Date d'ajout ISO telle que dans la fiche (colonne « Ajouté »).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ajoute: Option<String>,
    /// Chemin du fichier (colonne « Fichier »).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fichier: Option<String>,
    /// Avancement de lecture en % (colonne « Lu »), absent si 0 ou inconnu.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avancement: Option<u32>,
    pub pages: u32,
    pub lu: bool,
    pub url_couverture: String,
    /// Titre du groupe du livre pour le regroupement demandé (`(sans scénariste)`, `1991`, `Non lu`…) ;
    /// absent sans regroupement. Même titre que `groupes_vue` (clé de `deplacer_groupes_liste`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub groupe: Option<String>,
    /// Avec une liste : rang du livre dans la liste (1 = premier), colonne « # ».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rang: Option<usize>,
    /// Fichier introuvable (livres manquants) : badge sur la couverture, indicateur du tableau.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub manquant: bool,
    /// Base commune du serveur : aucune ligne de la table ne convertit son chemin (administrateur
    /// seulement ; `fichier` garde alors la forme de la base).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sans_correspondance: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageLivres {
    pub total: usize,
    pub livres: Vec<LivreResume>,
}

/// Une pile de la vue empilée par série (`lister_piles`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pile {
    /// Titre de la pile : série affichée (`ShadowSeries`), `(sans série)` si vide.
    pub serie: String,
    pub nb_livres: usize,
    /// Livres lus à 100 % (barre de lecture de la pile).
    pub nb_lus: usize,
    /// Identifiants des livres de la pile, dans l'ordre de la vue (glisser une pile vers une liste).
    pub ids: Vec<String>,
    /// Couverture du premier livre de la pile.
    pub url_couverture: String,
    /// Le premier livre (celui de la couverture) n'a pas de fichier (fiche ComicRack seule) : la
    /// couverture neutre dit « Fichier absent » (recette tauri-v1.0.8).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sans_fichier: bool,
    /// Titre du groupe de la pile (celui de son premier livre, comme `stacked_rows` d'egui) pour un
    /// regroupement autre que « aucun » et « série » (redondant avec les piles) : en-tête de groupe.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub groupe: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PagePiles {
    /// Nombre de livres de la vue (somme des piles).
    pub total_livres: usize,
    pub piles: Vec<Pile>,
}

/// Relecture en cours d'un livre déjà lu (voir [`LivreDetail::relecture`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Relecture {
    /// Page courante de la relecture, à partir de 1.
    pub page: u32,
    /// Nombre de pages du livre.
    pub total: u32,
    /// Avancement de la relecture, 1 à 99 (arrondi).
    pub pourcentage: u32,
}

/// Fiche complète d'un livre (champs absents = non renseignés).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LivreDetail {
    pub id: String,
    pub titre: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub serie: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub numero: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub annee: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mois: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jour: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub editeur: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collection: Option<String>,
    pub pages: u32,
    pub lu: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progression: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_courante: Option<u32>,
    /// Page la plus loin lue, à partir de 1 (affichage « page n / total »), d'après la source
    /// de `progression`. Absente : jamais ouvert.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_lue: Option<u32>,
    /// D'où vient `progression` : `"comicrack"` (fiche / base) ou `"comicrust"` (lecture faite dans
    /// ComicRust, `avancement.json`, quand elle est plus avancée). Absente : jamais ouvert.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_lecture: Option<String>,
    /// **Relecture en cours** d'un livre déjà lu (lecture ComicRust, `avancement.json`) : le
    /// livre reste `lu` (fiche non dégradée), le panneau affiche aussi la position de la
    /// relecture. Absente : pas de relecture en cours.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relecture: Option<Relecture>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenariste: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dessinateur: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encreur: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coloriste: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lettreur: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artiste_couverture: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub redacteur: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub traducteur: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub genre: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arc_narratif: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub personnages: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equipes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lieux: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub etiquettes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub critique: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub langue: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub classement_age: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub noir_et_blanc: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manga: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note_communaute: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub isbn: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub web: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub taille_fichier: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_ajout: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub derniere_lecture: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fichier: Option<String>,
    pub fichier_present: bool,
    pub manquant: bool,
    /// Voir [`LivreResume::sans_correspondance`].
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub sans_correspondance: bool,
    pub url_couverture: String,
}

/// Événements de l'analyse, transmis au front par `app.rs`.
#[derive(Debug, Clone, PartialEq)]
pub enum EvenementScan {
    Progression {
        fait: usize,
        total: usize,
    },
    Termine {
        ajoutes: usize,
        mis_a_jour: usize,
        manquants: usize,
    },
    Erreur {
        message: String,
    },
    /// Bilan détaillé de l'analyse, émis juste avant `Termine` (`scan-bilan`).
    Bilan(BilanScan),
}

/// Nombre maximal d'erreurs détaillées dans le bilan (le total exact reste donné).
pub const MAX_ERREURS_BILAN: usize = 500;

/// Un fichier ou dossier que l'analyse n'a pas pu lire.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct ErreurFichier {
    pub chemin: String,
    pub message: String,
}

/// Dossier sauté par une analyse que personne n'a demandée (serveur, `docs/docker/API.md`, 13.4).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DossierSaute {
    pub dossier: String,
    pub raison: String,
    pub livres: usize,
    pub message: String,
}

impl From<&comicrust_core::scanner::SkippedFolder> for DossierSaute {
    fn from(s: &comicrust_core::scanner::SkippedFolder) -> Self {
        use comicrust_core::scanner::SkipReason;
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

/// Bilan d'une analyse (fenêtre « Analyse des dossiers » de la version egui, `scan_window`).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BilanScan {
    /// Résumé d'une ligne (`ScanReport::summary`).
    pub resume: String,
    /// Nombre de dossiers analysés.
    pub dossiers: usize,
    /// Nombre de fichiers de BD trouvés.
    pub fichiers: usize,
    /// L'analyse a été arrêtée par l'utilisateur (le bilan est alors partiel).
    pub arretee: bool,
    /// Erreurs et avertissements (au plus [`MAX_ERREURS_BILAN`]).
    pub erreurs: Vec<ErreurFichier>,
    /// Nombre total d'erreurs (peut dépasser `erreurs.len()`).
    pub erreurs_total: usize,
    /// Serveur, analyse à l'ouverture de la page : dossiers sautés, à part des erreurs. Absent sinon.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dossiers_sautes: Vec<DossierSaute>,
    /// Texte prêt à copier (bouton « Copier le bilan »).
    pub texte: String,
}

impl BilanScan {
    /// Bilan d'un rapport du cœur.
    pub fn depuis_rapport(r: &comicrust_core::scanner::ScanReport, dossiers: usize) -> Self {
        let erreurs: Vec<ErreurFichier> = r
            .errors
            .iter()
            .take(MAX_ERREURS_BILAN)
            .map(|(p, m)| ErreurFichier { chemin: p.display().to_string(), message: m.clone() })
            .collect();
        let mut b = BilanScan {
            resume: r.summary(),
            dossiers,
            fichiers: r.files_seen,
            arretee: r.cancelled,
            erreurs,
            erreurs_total: r.errors.len(),
            dossiers_sautes: Vec::new(),
            texte: String::new(),
        };
        b.texte = b.texte_copiable(crate::hote::version());
        b
    }

    /// Bilan d'une analyse que personne n'a demandée : un dossier sauté par prudence n'est pas une erreur.
    fn prudent(mut r: comicrust_core::scanner::ScanReport, dossiers: usize) -> Self {
        r.errors.retain(|(p, _)| !r.skipped.iter().any(|s| s.folder == *p));
        let mut b = Self::depuis_rapport(&r, dossiers);
        b.dossiers_sautes = r.skipped.iter().take(MAX_ERREURS_BILAN).map(DossierSaute::from).collect();
        match r.skipped.len() {
            0 => {}
            1 => b.resume.push_str(" ; 1 dossier sauté, ses livres sont laissés tels quels"),
            n => b.resume.push_str(&format!(" ; {n} dossiers sautés, leurs livres sont laissés tels quels")),
        }
        b.texte = b.texte_copiable(crate::hote::version());
        b
    }

    /// Texte du bilan (format du bouton « Copier le bilan » de la version egui).
    pub fn texte_copiable(&self, version: &str) -> String {
        let nom = crate::hote::nom("ComicRust");
        let mut t = format!("{nom} v{version} — analyse des dossiers\n{}\n", self.resume);
        t.push_str(&format!("{} dossier(s) analysé(s).\n", self.dossiers));
        for d in &self.dossiers_sautes {
            t.push_str(&format!("- {} : {}\n", d.dossier, d.message));
        }
        for e in &self.erreurs {
            t.push_str(&format!("- {} : {}\n", e.chemin, e.message));
        }
        if self.erreurs_total > self.erreurs.len() {
            t.push_str(&format!(
                "… et {} autre(s) erreur(s) non détaillée(s).\n",
                self.erreurs_total - self.erreurs.len()
            ));
        }
        t
    }
}

impl EvenementScan {
    /// Nom de l'événement Tauri et sa charge JSON (camelCase), selon le contrat IPC.
    pub fn pour_le_front(&self) -> (&'static str, serde_json::Value) {
        use serde_json::json;
        match self {
            EvenementScan::Progression { fait, total } => ("scan-progression", json!({"fait": fait, "total": total})),
            EvenementScan::Termine { ajoutes, mis_a_jour, manquants } => {
                ("scan-termine", json!({"ajoutes": ajoutes, "misAJour": mis_a_jour, "manquants": manquants}))
            }
            EvenementScan::Erreur { message } => ("scan-erreur", json!({"message": message})),
            EvenementScan::Bilan(b) => ("scan-bilan", json!(b)),
        }
    }
}

// ───────────────────────────── État ─────────────────────────────

/// Clé du cache de vue : recherche normalisée, tri, sens, groupe, génération de la base, révision
/// des fiches (le contenu des listes intelligentes en dépend), liste affichée, version des listes
/// et filtre rapide.
type CleVue = (String, ClefTri, bool, Regroupement, u64, u64, Option<String>, u64, Option<FiltreRapide>);

/// Nombre de vues gardées en cache (liste, filtre, recherche, tri différents).
const VUES_EN_CACHE: usize = 4;

/// Vue calculée : livres affichés (indices dans la base) et rang de chaque livre dans la liste
/// affichée (`u32::MAX` : hors de la liste).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Vue {
    pub indices: Vec<usize>,
    pub rangs: Vec<u32>,
}

impl Vue {
    /// Rang d'un livre (indice dans la base) dans la liste affichée.
    pub fn rang(&self, i: usize) -> Option<usize> {
        self.rangs.get(i).copied().filter(|r| *r != u32::MAX).map(|r| r as usize)
    }
}

#[derive(Default)]
struct Interne {
    mode: Option<Mode>,
    base: Option<Arc<ComicDatabase>>,
    /// Livres de la base que le compte ne voit pas (identifiants en minuscules) ; `biblio_perimetre`.
    masques: std::collections::HashSet<String>,
    /// Mode autonome : la base SQLite.
    store: Option<StoreConfig>,
    /// Augmente à chaque remplacement de la base (invalide la vue).
    generation: u64,
    /// Augmente à chaque changement du contenu des fiches (base remplacée, fiches modifiées,
    /// lecture notée) : invalide le contenu calculé des listes intelligentes.
    contenu: u64,
    /// Cache des dernières vues calculées, la plus récente en tête (au plus [`VUES_EN_CACHE`]) :
    /// changer de liste ou de filtre puis revenir ne recalcule rien. Vidé à chaque modification.
    vue: Vec<(CleVue, Arc<Vue>)>,
    scan_en_cours: bool,
    /// Drapeau d'arrêt de l'analyse en cours (`None` : pas d'analyse) ; voir [`Biblio::arreter_scan`].
    annulation_scan: Option<Arc<AtomicBool>>,
    /// Une opération d'édition (fiches, fichiers, renommage) est en cours : l'analyse et le
    /// changement de bibliothèque attendent sa fin (sinon un fichier renommé pendant l'analyse
    /// serait ajouté comme un nouveau livre, et la bibliothèque rechargée écraserait les fiches
    /// reportées par l'édition).
    edition_en_cours: bool,
    /// Mode lié à ComicRack par MySQL : paramètres de connexion (en mémoire seulement, relus
    /// dans `ComicRack.ini` à chaque ouverture ; jamais écrits dans les réglages).
    comicrack: Option<DbConfig>,
    /// Livres ajoutés par la dernière analyse, pas encore lus par les automatismes `NewBooks`
    /// des scripts ([`Biblio::prendre_ajoutes`]).
    ajoutes: Vec<String>,
    /// Choix de bibliothèque (mode, chemins, connexions) avec lequel la base ouverte a été chargée :
    /// sert à reconnaître une ré-ouverture de la MÊME bibliothèque (rechargement de la page) pendant
    /// une opération, voir [`Biblio::ouvrir`]. `None` : base installée autrement.
    ouverte: Option<CleOuverture>,
}

/// Ce qui identifie la bibliothèque ouverte : le choix enregistré dans les réglages.
#[derive(Debug, Clone, PartialEq)]
struct CleOuverture {
    mode: Option<Mode>,
    chemin_ini: Option<PathBuf>,
    store_mysql: Option<DbConfig>,
    comicrack_mysql: Option<DbConfig>,
}

impl CleOuverture {
    fn de(r: &Reglages) -> Self {
        Self {
            mode: r.mode,
            chemin_ini: r.chemin_ini.clone(),
            store_mysql: r.store_mysql.clone(),
            comicrack_mysql: r.comicrack_mysql.clone(),
        }
    }
}

/// Livres manquants en cache : `(génération, révision des fiches)` et identifiants.
pub(crate) type ManquantsEnCache = Option<((u64, u64), Arc<Vec<String>>)>;
/// Crochet de test (voir `Biblio::crochet_chargement`).
#[cfg(test)]
pub(crate) type Crochet = Box<dyn FnMut() + Send>;

/// D'où vient la bibliothèque ouverte (pour l'édition : où écrire).
#[derive(Debug, Clone, PartialEq)]
pub enum SourceBiblio {
    /// Base de ComicRust.
    Autonome(StoreConfig),
    /// Base MySQL de ComicRack.
    ComicrackMysql(DbConfig),
    /// `ComicDb.xml` de ComicRack.
    ComicrackXml,
    Aucune,
}

/// Voir [`Biblio::avec_protection`].
pub type Protection = Arc<dyn Fn() -> Option<String> + Send + Sync>;

/// Bibliothèque ouverte, partageable entre les commandes et les fils (clonage bon marché).
#[derive(Clone)]
pub struct Biblio {
    data: PathBuf,
    /// Forme des adresses d'images (couvertures ; le lecteur reprend celle des pages).
    urls: BaseUrlImages,
    interne: Arc<Mutex<Interne>>,
    pool: Arc<couvertures::Pool>,
    /// Cache des couvertures partagé avec d'autres bibliothèques (serveur web) ; `None` : cache
    /// propre à `data\` (application).
    communes: Option<Arc<CacheCommun>>,
    /// Ce que le compte peut lire (serveur web) ; illimité dans l'application.
    perimetre: Perimetre,
    /// Base commune du serveur utilisée par ce compte (`biblio_commune`) ; `None` dans l'application.
    commune: Option<Arc<CompteCommun>>,
    /// Cache négatif : identifiants dont la couverture a échoué, avec l'heure de l'échec.
    negatif: Arc<Mutex<HashMap<String, Instant>>>,
    /// Révision de la couverture des livres modifiés (ajoutée à `urlCouverture` : la WebView
    /// garde une heure l'image d'une même URL).
    revisions: Arc<Mutex<HashMap<String, u32>>>,
    /// Listes ComicRack (`listes.rs`) : listes lues, contenu calculé, opération en cours.
    pub(crate) listes: Arc<Mutex<crate::listes::CacheListes>>,
    /// État de la connexion à la base et écritures à signaler à la surveillance.
    pub(crate) connexion: Arc<crate::surveillance::Connexion>,
    /// Livres manquants (liste virtuelle), pour `(génération, révision des fiches)`.
    pub(crate) manquants_en_cache: Arc<Mutex<ManquantsEnCache>>,
    /// Actions annulables (`historique.rs`), partagées avec l'état Tauri.
    pub(crate) historique: crate::historique::Historique,
    /// Lecteur branché pour l'annulation (avancement local, libération des fichiers) : voir
    /// [`Biblio::brancher_lecteur`]. Cycle voulu (le lecteur garde la bibliothèque) : les deux
    /// vivent autant que l'application.
    pub(crate) lecteur_annulation: Arc<Mutex<Option<crate::lecteur::Lecteur>>>,
    /// Serveur web : pourquoi les fichiers des livres ne doivent pas être modifiés.
    protection: Option<Protection>,
    /// Tests : appelé une fois par `ouvrir` entre le chargement et l'installation de la base
    /// (simule une écriture concurrente).
    #[cfg(test)]
    pub(crate) crochet_chargement: Arc<Mutex<Option<Crochet>>>,
}

/// Durée pendant laquelle un échec de couverture n'est pas retenté.
const DUREE_ECHEC: Duration = Duration::from_secs(180);
/// Au-delà, `fichierPresent` est donné faux (partage réseau qui ne répond plus).
const DELAI_FICHIER: Duration = Duration::from_secs(2);

/// Remet `scan_en_cours` à faux quand elle disparaît, quelle que soit la sortie (erreur,
/// panique du fil).
struct GardeScan(Arc<Mutex<Interne>>);

impl Drop for GardeScan {
    fn drop(&mut self) {
        let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        g.scan_en_cours = false;
        g.annulation_scan = None;
    }
}

/// Remet `edition_en_cours` à faux quand elle disparaît (voir [`Biblio::prendre_edition`]).
pub struct GardeEdition(Arc<Mutex<Interne>>);

impl Drop for GardeEdition {
    fn drop(&mut self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).edition_en_cours = false;
    }
}

impl Biblio {
    /// Bibliothèque non ouverte pour un dossier `data` (voir [`Biblio::ouvrir`]).
    pub fn nouvelle(data: PathBuf) -> Self {
        Self::avec_urls(data, BaseUrlImages::tauri_plateforme())
    }

    /// Comme [`Biblio::nouvelle`], avec la forme des adresses d'images choisie (serveur web).
    pub fn avec_urls(data: PathBuf, urls: BaseUrlImages) -> Self {
        Biblio {
            data,
            urls,
            interne: Arc::default(),
            pool: Arc::new(couvertures::Pool::nouveau(couvertures::FILS)),
            communes: None,
            perimetre: Perimetre::illimite(),
            commune: None,
            negatif: Arc::default(),
            revisions: Arc::default(),
            listes: Arc::default(),
            connexion: Arc::default(),
            manquants_en_cache: Arc::default(),
            historique: Default::default(),
            lecteur_annulation: Arc::default(),
            protection: None,
            #[cfg(test)]
            crochet_chargement: Arc::default(),
        }
    }

    /// Range les couvertures dans un cache partagé au lieu de `data\couvertures`.
    pub fn avec_couvertures_communes(self, cache: Option<Arc<CacheCommun>>) -> Self {
        Biblio { communes: cache, ..self }
    }

    /// Serveur web : `motif` dit pourquoi les fichiers des livres ne se modifient pas (`None` : ils se modifient).
    pub fn avec_protection(self, motif: Option<Protection>) -> Self {
        Biblio { protection: motif, ..self }
    }

    pub(crate) fn motif_fichiers_proteges(&self) -> Option<String> {
        self.protection.as_ref().and_then(|p| p())
    }

    /// Forme des adresses d'images de ce service.
    pub fn urls(&self) -> &BaseUrlImages {
        &self.urls
    }

    /// Dossier `data\` portable.
    pub fn data(&self) -> &Path {
        &self.data
    }

    fn verrou(&self) -> MutexGuard<'_, Interne> {
        self.interne.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Fils de travail des couvertures (le protocole `cr-couv` y met ses tâches).
    pub fn pool(&self) -> &couvertures::Pool {
        &self.pool
    }

    /// Dossier du cache des couvertures : `data\couvertures`, ou celui du cache partagé.
    pub fn dossier_couvertures(&self) -> PathBuf {
        match &self.communes {
            Some(c) => c.dossier().to_path_buf(),
            None => couvertures::dossier(&self.data),
        }
    }

    // ───────────── Ouverture ─────────────

    /// Ouvre la bibliothèque choisie au premier démarrage ; sans choix, renvoie l'état
    /// « premier démarrage » sans rien ouvrir. Rappelable pour recharger (« ⟳ Relire ») : refusé
    /// pendant une analyse ou une opération d'édition, comme un changement de bibliothèque.
    pub fn ouvrir(&self) -> Result<EtatBiblio, String> {
        self.refuser_pendant_analyse()?;
        if let Some(c) = &self.commune {
            return self.ouvrir_commune(c, true);
        }
        // Anciens réglages avec un mot de passe MySQL en clair : rechiffrés tout de suite.
        if let Err(e) = reglages::rechiffrer_mots_de_passe(&self.data) {
            eprintln!("mots de passe des réglages non rechiffrés : {e}");
        }
        let r = reglages::lire(&self.data)?;
        let Some(mode) = r.mode else {
            return Ok(EtatBiblio {
                mode: Mode::Autonome,
                nb_livres: 0,
                premier_demarrage: true,
                source: SourceBase::Sqlite,
                base_absente: None,
            });
        };
        if let Some(chemin) = base_autonome_absente(&self.data, &r) {
            // Pas de base vide créée ici : l'assistant le proposera, sur choix explicite.
            return Ok(EtatBiblio {
                mode: Mode::Autonome,
                nb_livres: 0,
                premier_demarrage: true,
                source: SourceBase::Sqlite,
                base_absente: Some(chemin.display().to_string()),
            });
        }
        // Le chargement (MySQL : plusieurs secondes) se fait sans verrou : une écriture faite
        // entre-temps (lecture notée à la fermeture du lecteur, édition) serait écrasée par la base
        // lue avant elle. Si les fiches ont changé pendant le chargement, on recharge (au plus
        // `ESSAIS_CHARGEMENT` fois, puis la dernière base lue est installée).
        let mut essai = 1;
        let (nb, source) = loop {
            let avant = self.etat_contenu();
            let (base, store, cr) = charger(&self.data, &r)?;
            #[cfg(test)]
            if let Some(mut f) = self.crochet_chargement.lock().unwrap_or_else(|e| e.into_inner()).take() {
                f();
            }
            if self.perimetre.est_revoque() {
                return Err("droits du compte modifiés pendant le chargement".into());
            }
            let base = self.restreindre(base);
            let (nb, source) = (base.base.len(), source_de(&store, &cr));
            let force = essai >= ESSAIS_CHARGEMENT;
            if self.installer_si(mode, base, store, cr, (!force).then_some(avant)) {
                self.verrou().ouverte = Some(CleOuverture::de(&r));
                break (nb, source);
            }
            essai += 1;
        };
        self.surveiller_partages();
        Ok(EtatBiblio { mode, nb_livres: nb, premier_demarrage: false, source, base_absente: None })
    }

    /// Ouverture au (re)démarrage de la page (commande `ouvrir_bibliotheque`). Pendant une analyse ou
    /// une opération d'édition (écriture en arrière-plan…), changer de bibliothèque est refusé ;
    /// mais redemander la bibliothèque DÉJÀ ouverte (mêmes réglages : mode, chemin, connexions ; ce
    /// que fait le front au rechargement F5) réussit sans rien recharger ni interrompre, pour que la
    /// page retrouve l'opération en cours (`etat_operation`) au lieu d'un écran d'erreur. Hors
    /// opération, c'est exactement [`Biblio::ouvrir`].
    pub fn reprendre(&self) -> Result<EtatBiblio, String> {
        if let Some(c) = &self.commune {
            return self.reprendre_commune(c);
        }
        let occupe = {
            let g = self.verrou();
            g.scan_en_cours || g.edition_en_cours
        };
        if occupe {
            if let Some(etat) = self.deja_ouverte()? {
                return Ok(etat);
            }
        }
        self.ouvrir()
    }

    /// État de la bibliothèque ouverte si les réglages enregistrés désignent exactement celle-ci
    /// (rien n'est rechargé ni réécrit) ; `None` : autre bibliothèque ou aucune d'ouverte.
    fn deja_ouverte(&self) -> Result<Option<EtatBiblio>, String> {
        let r = reglages::lire(&self.data)?;
        let g = self.verrou();
        let (Some(mode), Some(base), Some(cle)) = (g.mode, g.base.as_ref(), g.ouverte.as_ref()) else {
            return Ok(None);
        };
        if *cle != CleOuverture::de(&r) || r.mode != Some(mode) {
            return Ok(None);
        }
        Ok(Some(EtatBiblio {
            mode,
            nb_livres: base.len(),
            premier_demarrage: false,
            source: source_de(&g.store, &g.comicrack),
            base_absente: None,
        }))
    }

    /// `(génération, révision des fiches)` de la bibliothèque ouverte (`(0, 0)` : aucune).
    fn etat_contenu(&self) -> (u64, u64) {
        let g = self.verrou();
        (g.generation, g.contenu)
    }

    /// Installe la base chargée, seulement si la bibliothèque n'a pas changé depuis `attendu`
    /// (`None` : sans condition). Renvoie faux si elle a changé (rien n'est installé).
    fn installer_si(
        &self,
        mode: Mode,
        base: BaseVisible,
        store: Option<StoreConfig>,
        cr: Option<DbConfig>,
        attendu: Option<(u64, u64)>,
    ) -> bool {
        {
            let mut g = self.verrou();
            if attendu.is_some_and(|a| a != (g.generation, g.contenu)) {
                return false;
            }
            g.mode = Some(mode);
            poser(&mut g, base);
            g.store = store;
            g.comicrack = cr;
            g.ouverte = None;
            g.generation += 1;
            g.contenu += 1;
            g.vue.clear();
        }
        self.negatif.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.synchroniser_historique();
        self.reprendre_deplacements();
        true
    }

    /// Enregistre le choix du premier démarrage et ouvre la bibliothèque. Rien n'est écrit dans
    /// ComicRack (lecture seule) ni copié depuis lui.
    pub fn configurer(&self, choix: &ChoixPremierDemarrage) -> Result<EtatBiblio, String> {
        self.refuser_pendant_analyse()?;
        let r = match choix.mode {
            Mode::Autonome => Reglages { mode: Some(Mode::Autonome), ..Default::default() },
            Mode::Comicrack => {
                let saisi = choix.chemin_ini.as_deref().map(nettoyer_chemin).filter(|s| !s.is_empty());
                let chemin = match saisi {
                    Some(c) => PathBuf::from(c),
                    None => chercher_ini().ok_or(
                        "ComicRack.ini introuvable aux emplacements habituels : indique son chemin \
                         (à côté de ComicRack.exe) ou celui de ComicDb.xml",
                    )?,
                };
                if !chemin.is_file() {
                    return Err(format!("fichier introuvable : {}", chemin.display()));
                }
                Reglages { mode: Some(Mode::Comicrack), chemin_ini: Some(chemin), ..Default::default() }
            }
        };
        self.appliquer_choix(r)
    }

    /// Premier démarrage avec MySQL : base de ComicRust en MySQL (mode autonome) ou base MySQL de
    /// ComicRack saisie à la main (mode lié, sans `ComicRack.ini`). Le mot de passe saisi est
    /// enregistré chiffré ; un choix qui échoue (serveur injoignable…) n'est pas enregistré.
    pub fn configurer_mysql(&self, choix: &ChoixMysql) -> Result<EtatBiblio, String> {
        self.refuser_pendant_analyse()?;
        let actuels = reglages::lire(&self.data)?;
        let r = match choix.mode {
            Mode::Autonome => match choix.store.unwrap_or(TypeStore::Sqlite) {
                TypeStore::Sqlite => Reglages { mode: Some(Mode::Autonome), ..Default::default() },
                TypeStore::Mysql => {
                    let p = choix.mysql.as_ref().ok_or("paramètres MySQL manquants")?;
                    let cfg = p.resoudre(actuels.store_mysql.as_ref())?;
                    Reglages { mode: Some(Mode::Autonome), store_mysql: Some(cfg), ..Default::default() }
                }
            },
            Mode::Comicrack => {
                let p = choix.mysql.as_ref().ok_or("paramètres MySQL manquants")?;
                let cfg = p.resoudre(actuels.comicrack_mysql.as_ref())?;
                Reglages { mode: Some(Mode::Comicrack), comicrack_mysql: Some(cfg), ..Default::default() }
            }
        };
        self.appliquer_choix(r)
    }

    /// Ouvre la bibliothèque décrite par `r` puis, seulement si elle s'ouvre, enregistre le choix
    /// (mode, chemin, connexions MySQL) en gardant les préférences d'affichage.
    fn appliquer_choix(&self, r: Reglages) -> Result<EtatBiblio, String> {
        let mode = r.mode.ok_or("aucun mode choisi")?;
        let r_cle = r.clone();
        if mode == Mode::Autonome {
            // Crée la base (schéma) : seul endroit où un fichier absent est créé.
            let cfg = config_autonome(&self.data, &r);
            Store::open(&cfg).map_err(|e| erreur_store(&cfg, e.to_string()))?;
        }
        // Charge d'abord : un choix qui échoue (MySQL injoignable…) n'est pas enregistré.
        let (base, store, cr) = charger(&self.data, &r)?;
        if mode == Mode::Comicrack && base.is_empty() {
            return Err("cette bibliothèque ComicRack ne contient aucun livre \
                        (ComicRack utilise sans doute une base MySQL : indique son ComicRack.ini \
                        ou les paramètres de sa base)"
                .into());
        }
        // Seul le choix de bibliothèque change : les préférences d'affichage sont conservées.
        reglages::modifier(&self.data, |actuels| {
            // Changer de base ComicRack ne reporte jamais « Lecture et écriture » : le
            // consentement donné pour une base ne vaut pas pour une autre.
            if actuels.mode != r.mode
                || actuels.chemin_ini != r.chemin_ini
                || actuels.comicrack_mysql != r.comicrack_mysql
            {
                actuels.edition.ecriture_comicrack = None;
            }
            actuels.mode = r.mode;
            actuels.chemin_ini = r.chemin_ini.clone();
            actuels.store_mysql = r.store_mysql.clone();
            actuels.comicrack_mysql = r.comicrack_mysql.clone();
        })?;
        let source = source_de(&store, &cr);
        self.installer(mode, base, store);
        let nb = self.base()?.len();
        {
            let mut g = self.verrou();
            g.comicrack = cr;
            g.ouverte = Some(CleOuverture::de(&r_cle));
        }
        self.surveiller_partages();
        Ok(EtatBiblio { mode, nb_livres: nb, premier_demarrage: false, source, base_absente: None })
    }

    fn refuser_pendant_analyse(&self) -> Result<(), String> {
        let g = self.verrou();
        if g.scan_en_cours {
            return Err(occupation::ANALYSE_AVANT_CHANGEMENT.into());
        }
        if g.edition_en_cours {
            return Err(occupation::EDITION_AVANT_CHANGEMENT.into());
        }
        Ok(())
    }

    pub(crate) fn installer(&self, mode: Mode, base: ComicDatabase, store: Option<StoreConfig>) {
        let base = self.restreindre(base);
        let mut g = self.verrou();
        g.mode = Some(mode);
        poser(&mut g, base);
        g.store = store;
        g.comicrack = None;
        g.ouverte = None;
        g.generation += 1;
        g.contenu += 1;
        g.vue.clear();
        drop(g);
        self.negatif.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.synchroniser_historique();
    }

    /// Base ouverte et état de son contenu (génération, révision des fiches), pour le cache du
    /// contenu des listes.
    pub(crate) fn base_et_contenu(&self) -> Option<(Arc<ComicDatabase>, (u64, u64))> {
        let g = self.verrou();
        Some((g.base.clone()?, (g.generation, g.contenu)))
    }

    pub(crate) fn base(&self) -> Result<Arc<ComicDatabase>, String> {
        self.verrou().base.clone().ok_or_else(|| "aucune bibliothèque ouverte".to_string())
    }

    // ───────────── Livres ─────────────

    /// Une fenêtre de la liste filtrée, triée et regroupée.
    pub fn lister(&self, req: &RequeteLivres) -> Result<PageLivres, String> {
        let (base, vue) = self.vue(req)?;
        let total = vue.indices.len();
        let debut = req.debut.min(total);
        let fin = debut.saturating_add(req.nombre.min(NOMBRE_MAX)).min(total);
        let revs = self.revisions.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let avec_rang = req.liste.is_some();
        let groupe = regroupement(req.groupe);
        let livres = vue.indices[debut..fin]
            .iter()
            .map(|&i| {
                let mut r = resume(&base.books[i], &self.urls);
                if groupe != Regroupement::Aucun {
                    r.groupe = Some(groupe.titre(&base.books[i]));
                }
                r.url_couverture = avec_revision(r.url_couverture, revs.get(&r.id.to_ascii_lowercase()));
                r.sans_correspondance = sans_correspondance(&base, &r.id);
                if avec_rang {
                    r.rang = vue.rang(i).map(|n| n + 1);
                }
                r
            })
            .collect();
        Ok(PageLivres { total, livres })
    }

    /// Piles de la vue décrite par la requête (recherche, filtre, liste, tri, groupe ; `debut`, `nombre` et
    /// `serie` sont ignorés) : une pile par série, dans l'ordre d'apparition de la série dans la vue,
    /// comme `stacks()` de la version egui.
    pub fn lister_piles(&self, req: &RequeteLivres) -> Result<PagePiles, String> {
        let (base, vue) = self.vue_complete(req)?;
        let groupe = regroupement(req.groupe);
        // Verrou des révisions gardé pendant la boucle (pas de copie de toute la table) : aucun appel
        // à d'autres verrous dans la boucle.
        let revs = self.revisions.lock().unwrap_or_else(|e| e.into_inner());
        let mut position: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        let mut piles: Vec<Pile> = Vec::new();
        for &i in &vue.indices {
            let b = &base.books[i];
            let titre = titre_pile(b);
            let k = *position.entry(titre.clone()).or_insert_with(|| {
                let url = avec_revision(url_couverture(&self.urls, &b.id), revs.get(&b.id.to_ascii_lowercase()));
                let g = (groupe != Regroupement::Aucun && groupe != Regroupement::Serie).then(|| groupe.titre(b));
                piles.push(Pile {
                    serie: titre,
                    nb_livres: 0,
                    nb_lus: 0,
                    ids: Vec::new(),
                    url_couverture: url,
                    sans_fichier: non_vide(&b.file).is_none(),
                    groupe: g,
                });
                piles.len() - 1
            });
            let p = &mut piles[k];
            p.nb_livres += 1;
            p.nb_lus += usize::from(b.has_been_read());
            p.ids.push(b.id.clone());
        }
        Ok(PagePiles { total_livres: vue.indices.len(), piles })
    }

    /// Vue décrite par la requête, restreinte à la pile ouverte (`serie`) s'il y en a une.
    pub(crate) fn vue(&self, req: &RequeteLivres) -> Result<(Arc<ComicDatabase>, Arc<Vue>), String> {
        let (base, vue) = self.vue_complete(req)?;
        let Some(serie) = req.serie.as_deref() else { return Ok((base, vue)) };
        let indices = vue.indices.iter().copied().filter(|&i| titre_pile(&base.books[i]) == serie).collect();
        Ok((base, Arc::new(Vue { indices, rangs: vue.rangs.clone() })))
    }

    /// Vue complète décrite par la requête (liste, recherche, filtre rapide, tri, groupe), en cache.
    pub(crate) fn vue_complete(&self, req: &RequeteLivres) -> Result<(Arc<ComicDatabase>, Arc<Vue>), String> {
        let clef = ClefTri::depuis_texte(&req.tri)?;
        let filtre = FiltreRapide::depuis_texte(req.filtre.as_deref())?;
        let desc = req.sens_tri == SensTri::Desc;
        let groupe = regroupement(req.groupe);
        let recherche = req.recherche.as_deref().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
        let recherche = recherche.to_lowercase();
        let liste = req.liste.as_deref().map(str::trim).filter(|l| !l.is_empty()).map(str::to_ascii_lowercase);
        let virtuelle = liste.as_deref().is_some_and(|l| l.eq_ignore_ascii_case(crate::manquants::ID_LISTE_MANQUANTS));
        // Cache consulté d'abord, avec la version des listes déjà lues : une fenêtre de plus (défilement)
        // ne relit ni les réglages ni `ComicDb.xml`. Les listes sont relues au premier calcul, et par
        // `etat_listes` / `arbre_listes` (appelés régulièrement par le front).
        let version_connue = if liste.is_some() && !virtuelle { self.listes_lues().1 } else { 0 };
        let contenu_avant = {
            let mut g = self.verrou();
            let base = g.base.clone().ok_or("aucune bibliothèque ouverte")?;
            let cle: CleVue =
                (recherche.clone(), clef, desc, groupe, g.generation, g.contenu, liste.clone(), version_connue, filtre);
            if let Some(pos) = g.vue.iter().position(|(c, _)| *c == cle) {
                // Remontée en tête (la plus récemment utilisée).
                let entree = g.vue.remove(pos);
                let v = entree.1.clone();
                g.vue.insert(0, entree);
                return Ok((base, v));
            }
            g.contenu
        };
        // Livres de la liste (dans l'ordre de la liste) et version des listes, avant le verrou de
        // la bibliothèque (le calcul des listes intelligentes le prend lui-même).
        let (membres, version) = match &liste {
            Some(id) => {
                let (m, v) = self.membres_liste(id)?;
                (Some(m), v)
            }
            None => (None, 0),
        };
        let (base, generation) = {
            let g = self.verrou();
            (g.base.clone().ok_or("aucune bibliothèque ouverte")?, g.generation)
        };
        // Calcul hors du verrou : un tri de 5 000 livres ne bloque pas les couvertures.
        let n = base.books.len();
        let ordre: Vec<usize> = match &membres {
            None | Some(comicrust_core::comic_lists::Members::All) => (0..n).collect(),
            Some(comicrust_core::comic_lists::Members::Ids(ids)) => {
                ids.iter().filter_map(|id| base.index_of(id)).collect()
            }
            Some(comicrust_core::comic_lists::Members::Unknown(_)) => Vec::new(),
        };
        let mut rangs = vec![u32::MAX; n];
        for (r, &i) in ordre.iter().enumerate() {
            if rangs[i] == u32::MAX {
                rangs[i] = r as u32;
            }
        }
        let mut dans = vec![false; n];
        for &i in &ordre {
            dans[i] = true;
        }
        let mut indices: Vec<usize> = tri::filtrer(&base.books, &recherche)
            .into_iter()
            .filter(|&i| dans[i] && filtre.is_none_or(|f| f.retient(&base.books[i])))
            .collect();
        let rang = |i: usize| rangs.get(i).copied().filter(|r| *r != u32::MAX).map(|r| r as usize);
        tri::trier(&mut indices, &base.books, clef, desc, groupe, &rang);
        let vue = Arc::new(Vue { indices, rangs });
        let mut g = self.verrou();
        // Enregistrée seulement si ni la base ni ses fiches n'ont changé entre-temps (membres d'une
        // liste intelligente calculés sur l'ancien contenu : jamais gardés).
        if g.generation == generation
            && g.contenu == contenu_avant
            && Arc::ptr_eq(g.base.as_ref().unwrap_or(&base), &base)
        {
            let cle: CleVue = (recherche, clef, desc, groupe, generation, contenu_avant, liste, version, filtre);
            g.vue.retain(|(c, _)| *c != cle);
            g.vue.insert(0, (cle, vue.clone()));
            g.vue.truncate(VUES_EN_CACHE);
        }
        Ok((base, vue))
    }

    /// Tests : nombre de détenteurs de la base affichée.
    #[cfg(test)]
    pub(crate) fn detenteurs_base_pour_test(&self) -> usize {
        self.verrou().base.as_ref().map_or(0, Arc::strong_count)
    }

    /// Tests : vide le cache de vue.
    #[cfg(test)]
    pub(crate) fn verrou_vider_vue_pour_test(&self) {
        self.verrou().vue.clear();
    }

    /// Tests : change la révision des fiches **sans** vider le cache de vue (course simulée entre
    /// le calcul des membres d'une liste et une écriture).
    #[cfg(test)]
    pub(crate) fn changer_contenu_sans_vider_la_vue(&self) {
        self.verrou().contenu += 1;
    }

    /// Fiche complète d'un livre.
    pub fn detail(&self, id: &str) -> Result<LivreDetail, String> {
        let base = self.base()?;
        let b = base.get(id).ok_or_else(|| format!("livre introuvable : {id}"))?;
        let mut d = detail(b, &self.urls);
        d.url_couverture = self.url_couverture(&d.id);
        d.sans_correspondance = sans_correspondance(&base, &d.id);
        if self.commune.as_ref().is_some_and(|c| !c.suit_comicrack()) {
            // Rien ne vient de ComicRack pour ce compte.
            d.source_lecture = d.source_lecture.map(|_| "comicrust".to_string());
        }
        // Le disque (souvent un partage réseau) peut ne plus répondre : délai maximal.
        if let Some(f) = d.fichier.clone() {
            let f = PathBuf::from(f);
            d.fichier_present = self.perimetre.permis(&f) && fichier_existe(f, DELAI_FICHIER);
        }
        Ok(d)
    }

    /// Ce qu'il faut pour produire la couverture : (id, fichier, image).
    fn plan_couverture(&self, id: &str) -> Result<(String, Option<PathBuf>, usize), String> {
        let base = self.base()?;
        let b = base.get(id).ok_or_else(|| format!("livre introuvable : {id}"))?;
        Ok((b.id.clone(), non_vide(&b.file).map(PathBuf::from), b.front_cover_image()))
    }

    /// Couverture d'un livre (JPEG), avec délai maximal ; bloquant.
    pub fn couverture(&self, id: &str) -> Result<Vec<u8>, String> {
        let (id, fichier, image) = self.plan_couverture(id)?;
        self.produire_couverture(id, fichier, image)
    }

    /// Couverture déjà en cache (lecture rapide).
    fn couverture_en_cache(&self, id: &str, fichier: Option<&Path>, image: usize) -> Option<Vec<u8>> {
        let fichier = self.fichier_lisible(fichier.map(Path::to_path_buf)).ok()?;
        match &self.communes {
            Some(c) => c.depuis_le_cache(&fichier?, image),
            None => couvertures::depuis_le_cache(&self.dossier_couvertures(), id, image),
        }
    }

    /// Couverture du cache, sinon lue dans le livre, avec délai maximal ; bloquant.
    fn produire_couverture(&self, id: String, fichier: Option<PathBuf>, image: usize) -> Result<Vec<u8>, String> {
        let fichier = self.fichier_lisible(fichier)?;
        let delai = couvertures::DELAI_PRODUCTION;
        match &self.communes {
            Some(c) => c.obtenir(&fichier.ok_or("livre sans fichier")?, image, delai),
            None => couvertures::couverture_avec_delai(self.dossier_couvertures(), id, fichier, image, delai),
        }
    }

    /// Sert une couverture au protocole `cr-couv`. Appelé par le fil de la WebView : il ne fait
    /// **rien** d'autre que mettre une tâche en file. La tâche rapide (fil réservé du pool :
    /// recherche du livre, cache négatif, lecture du JPEG dans `data\couvertures`) répond tout de
    /// suite ; seuls les échecs de cache passent à la production (tâches récentes d'abord,
    /// périmées rejetées). `repondre` reçoit les octets JPEG, ou `None` (404), exactement une
    /// fois, même si une tâche panique ([`couvertures::ReponseUnique`]).
    pub fn servir(&self, id: &str, repondre: impl FnOnce(Option<Vec<u8>>) + Send + 'static) {
        let repondre = couvertures::ReponseUnique::nouvelle(repondre);
        let (bib, id) = (self.clone(), id.to_string());
        self.pool.executer_rapide(move |perime| {
            if perime {
                return repondre.donner(None);
            }
            let Ok((id, fichier, image)) = bib.plan_couverture(&id) else {
                return repondre.donner(None);
            };
            if bib.echec_recent(&id) {
                return repondre.donner(None);
            }
            if let Some(octets) = bib.couverture_en_cache(&id, fichier.as_deref(), image) {
                return repondre.donner(Some(octets));
            }
            // Livre sans fichier (fiche ComicRack seule) : 404 tout de suite, sans passer par la
            // production ni le cache des échecs ; le front affiche une couverture neutre
            // (`frontend/src/lib/couverture.ts`).
            if fichier.is_none() {
                return repondre.donner(None);
            }
            let travail = bib.clone();
            bib.pool.executer(move |perime| {
                if perime {
                    return repondre.donner(None); // abandonnée depuis longtemps ; pas d'échec mémorisé
                }
                match travail.produire_couverture(id.clone(), fichier, image) {
                    Ok(octets) => repondre.donner(Some(octets)),
                    Err(_) => {
                        travail.negatif.lock().unwrap_or_else(|e| e.into_inner()).insert(id, Instant::now());
                        repondre.donner(None)
                    }
                }
            });
        });
    }

    pub(crate) fn echec_recent(&self, id: &str) -> bool {
        let mut n = self.negatif.lock().unwrap_or_else(|e| e.into_inner());
        match n.get(id) {
            Some(t) if t.elapsed() < DUREE_ECHEC => true,
            Some(_) => {
                n.remove(id);
                false
            }
            None => false,
        }
    }

    // ───────────── Dossiers surveillés ─────────────

    fn config_store(&self) -> Result<StoreConfig, String> {
        let g = self.verrou();
        match (g.mode, &g.store) {
            (Some(Mode::Autonome), Some(c)) => Ok(c.clone()),
            (Some(Mode::Comicrack), _) => {
                Err("les dossiers sont gérés par ComicRack (mode lié, lecture seule)".to_string())
            }
            _ => Err("aucune bibliothèque autonome ouverte".to_string()),
        }
    }

    /// Dossiers surveillés (vide en mode ComicRack).
    pub fn dossiers(&self) -> Result<Vec<String>, String> {
        let cfg = match self.config_store() {
            Ok(c) => c,
            Err(_) if self.verrou().mode == Some(Mode::Comicrack) => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        self.lire_dossiers(&cfg)
    }

    /// Ajoute un dossier surveillé (doublon ignoré) ; renvoie la liste à jour.
    pub fn ajouter_dossier(&self, chemin: &str) -> Result<Vec<String>, String> {
        let cfg = self.config_store()?;
        let chemin = nettoyer_chemin(chemin);
        if chemin.is_empty() {
            return Err("chemin de dossier vide".into());
        }
        if !Path::new(&chemin).is_dir() {
            return Err(format!("dossier introuvable : {chemin}"));
        }
        if !self.perimetre.est_partage(Path::new(&chemin)) {
            return Err("dossier non partagé avec ce compte".into());
        }
        let mut store = Store::open_existing(&cfg).map_err(|e| e.to_string())?;
        let mut liste = store.folders().map_err(|e| e.to_string())?;
        let cle = path_key(&chemin);
        if !liste.iter().any(|d| path_key(&d.to_string_lossy()) == cle) {
            liste.push(PathBuf::from(&chemin));
            store.set_folders(&liste).map_err(|e| e.to_string())?;
        }
        self.lire_dossiers(&cfg)
    }

    /// Retire un dossier surveillé ; renvoie la liste à jour.
    pub fn retirer_dossier(&self, chemin: &str) -> Result<Vec<String>, String> {
        let cfg = self.config_store()?;
        let cle = path_key(&nettoyer_chemin(chemin));
        let mut store = Store::open_existing(&cfg).map_err(|e| e.to_string())?;
        let liste: Vec<PathBuf> = store
            .folders()
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter(|d| path_key(&d.to_string_lossy()) != cle || !self.perimetre.est_partage(d))
            .collect();
        store.set_folders(&liste).map_err(|e| e.to_string())?;
        self.lire_dossiers(&cfg)
    }

    fn lire_dossiers(&self, cfg: &StoreConfig) -> Result<Vec<String>, String> {
        let mut store = Store::open_existing(cfg).map_err(|e| e.to_string())?;
        let dossiers = self.dossiers_visibles(store.folders().map_err(|e| e.to_string())?);
        Ok(dossiers.iter().map(|d| d.to_string_lossy().into_owned()).collect())
    }

    // ───────────── Analyse ─────────────

    /// Lance l'analyse des dossiers dans un fil et rend la main. `sortie` reçoit la progression
    /// (environ 5 fois par seconde) puis `Termine` ou `Erreur`. La bibliothèque affichée est
    /// rechargée avant `Termine`.
    pub fn lancer_scan(&self, sortie: Arc<dyn Fn(EvenementScan) + Send + Sync>) -> Result<(), String> {
        self.lancer_scan_avec(sortie, Arc::new(AtomicBool::new(false)))
    }

    /// Serveur : un livre retiré de la bibliothèque dont le fichier reste ne revient que par une analyse demandée
    /// (`comicrust_core::store::Retrait`). L'application, elle, ne tient pas cette liste.
    pub(crate) fn suit_les_retraits(&self) -> bool {
        self.communes.is_some()
    }

    /// Comme [`Biblio::lancer_scan`], avec le drapeau d'arrêt donné (les tests le lèvent d'avance).
    pub(crate) fn lancer_scan_avec(
        &self,
        sortie: Arc<dyn Fn(EvenementScan) + Send + Sync>,
        annule: Arc<AtomicBool>,
    ) -> Result<(), String> {
        self.lancer(sortie, annule, false)
    }

    /// `d_office` : analyse que personne n'a demandée (ouverture de la page).
    fn lancer(
        &self,
        sortie: Arc<dyn Fn(EvenementScan) + Send + Sync>,
        annule: Arc<AtomicBool>,
        d_office: bool,
    ) -> Result<(), String> {
        let (cfg, base, generation) = {
            let mut g = self.verrou();
            let cfg = match (g.mode, &g.store) {
                (Some(Mode::Autonome), Some(c)) => c.clone(),
                (Some(Mode::Comicrack), _) => {
                    return Err("l'analyse des dossiers n'existe qu'en mode autonome \
                                (en mode lié, ComicRack gère sa bibliothèque)"
                        .into())
                }
                _ => return Err("aucune bibliothèque autonome ouverte".into()),
            };
            if g.scan_en_cours {
                return Err("une analyse est déjà en cours".into());
            }
            if g.edition_en_cours {
                return Err(occupation::EDITION_AVANT_ANALYSE.into());
            }
            let base = g.base.clone().ok_or("aucune bibliothèque ouverte")?;
            g.scan_en_cours = true;
            g.annulation_scan = Some(annule.clone());
            (cfg, base, g.generation)
        };
        // À partir d'ici, toute sortie (erreur, panique du fil) remet l'indicateur à faux.
        let garde = GardeScan(self.interne.clone());
        let verrou_long = match (&self.commune, &cfg) {
            (Some(_), StoreConfig::MySql(c)) => match VerrouLong::prendre(c).map_err(|e| e.to_string())? {
                Some(v) => Some(v),
                None => return Err(occupation::BASE_COMMUNE_OCCUPEE.into()),
            },
            _ => None,
        };
        // Dossiers lus avant de rendre la main : « aucun dossier » est une erreur de la commande.
        let dossiers = match Store::open_existing(&cfg).and_then(|mut s| s.folders()).map(|d| self.dossiers_visibles(d))
        {
            Ok(d) if !d.is_empty() => d,
            Ok(_) => {
                return Err("aucun dossier à analyser : ajoute d'abord un dossier de BD".into());
            }
            Err(e) => return Err(e.to_string()),
        };
        let me = self.clone();
        let lancement = std::thread::Builder::new().name("comicrust-analyse".into()).spawn(move || {
            let resultat = me.analyser(&cfg, &dossiers, &base, generation, d_office, &annule, &*sortie);
            // Libérés avant l'événement final : le front peut relancer aussitôt.
            drop(verrou_long);
            if let Some(c) = &me.commune {
                c.source().noter_ecriture();
            }
            drop(garde);
            sortie(match resultat {
                Ok(e) => e,
                Err(message) => EvenementScan::Erreur { message },
            });
        });
        if let Err(e) = lancement {
            return Err(format!("fil d'analyse impossible : {e}"));
        }
        Ok(())
    }

    /// Demande l'arrêt de l'analyse en cours (« Arrêter l'analyse »). L'analyse s'arrête au plus
    /// tôt, enregistre ce qu'elle a déjà lu, recharge la bibliothèque puis émet `scan-bilan`
    /// (`arretee` vrai) et `scan-termine`. Renvoie faux s'il n'y a pas d'analyse en cours.
    pub fn arreter_scan(&self) -> bool {
        match &self.verrou().annulation_scan {
            Some(a) => {
                a.store(true, Ordering::Relaxed);
                true
            }
            None => false,
        }
    }

    /// Pourquoi l'analyse automatique du démarrage n'a pas lieu (`None` : elle peut avoir lieu).
    /// Jamais en mode lié à ComicRack (lecture seule : pas d'analyse), jamais hors ligne, ni sans
    /// dossier surveillé, ni si l'utilisateur l'a désactivée (réglage `analyse.auDemarrage`, activé
    /// par défaut comme `scan_after_load` de la version egui).
    pub fn motif_pas_d_analyse_auto(&self) -> Option<&'static str> {
        if self.verrou().mode != Some(Mode::Autonome) || self.commune.as_ref().is_some_and(|c| !c.modifiable()) {
            return Some("bibliothèque non autonome (lecture seule)");
        }
        if !reglages::lire_reglages_analyse(&self.data).map(|r| r.au_demarrage).unwrap_or(true) {
            return Some("désactivée dans les réglages");
        }
        if self.connexion.message_hors_ligne().is_some() {
            return Some("base hors ligne");
        }
        if self.dossiers().map(|d| d.is_empty()).unwrap_or(true) {
            return Some("aucun dossier à analyser");
        }
        None
    }

    /// Analyse du démarrage : lance l'analyse si [`Biblio::motif_pas_d_analyse_auto`] n'y
    /// s'oppose pas. Renvoie vrai si elle a été lancée.
    pub fn lancer_scan_auto(&self, sortie: Arc<dyn Fn(EvenementScan) + Send + Sync>) -> Result<bool, String> {
        if self.motif_pas_d_analyse_auto().is_some() {
            return Ok(false);
        }
        match self.lancer(sortie, Arc::new(AtomicBool::new(false)), true) {
            // Un autre administrateur analyse déjà la base commune.
            Err(m) if m == occupation::BASE_COMMUNE_OCCUPEE => Ok(false),
            r => r.map(|()| true),
        }
    }

    /// Corps de l'analyse (dans son fil) : parcours + enregistrement, puis rechargement.
    #[allow(clippy::too_many_arguments)]
    fn analyser(
        &self,
        cfg: &StoreConfig,
        dossiers: &[PathBuf],
        base: &Arc<ComicDatabase>,
        generation: u64,
        d_office: bool,
        annule: &AtomicBool,
        sortie: &(dyn Fn(EvenementScan) + Send + Sync),
    ) -> Result<EvenementScan, String> {
        // Serveur : personne ne surveille cette analyse, elle a les garde-fous de l'analyse périodique.
        let prudente = d_office && self.suit_les_retraits();
        let progression = ScanProgress::default();
        let rapport = std::thread::scope(|s| {
            let travail = s.spawn(|| -> Result<_, String> {
                let mut store = Store::open_existing(cfg).map_err(|e| e.to_string())?;
                // Enregistré au fil de l'eau (lots de 200) ; seules les colonnes venant des
                // fichiers sont écrites (voir `Store::scan_into`).
                let enregistres = self.livres_enregistres(&mut store)?;
                let connus = enregistres.as_deref().unwrap_or(&base.books);
                let masques = self.fiches_masquees(&mut store)?;
                let retires = if prudente {
                    store.retraits_valables(connus.iter().chain(&masques)).map_err(|e| e.to_string())?
                } else {
                    Vec::new()
                };
                let portee = Portee {
                    perimetre: &self.perimetre,
                    masques: &masques,
                    retires: &retires,
                    automatique: prudente,
                    fils: SCAN_THREADS,
                };
                let (mut rapport, ecritures) = store
                    .scan_into_dans(portee, dossiers, connus, &progression, annule, new_book_id)
                    .map_err(|e| e.to_string())?;
                if self.suit_les_retraits() {
                    // Sinon, la prochaine analyse automatique s'en charge.
                    let revenus = rapport.added.iter().filter_map(|b| b.file.as_deref());
                    if let Err(e) = store.oublier_retraits(revenus) {
                        eprintln!("fichiers retirés de la bibliothèque : liste non mise à jour : {e}");
                    }
                }
                // Fichiers déjà dans la base sous une autre fiche : ignorés, donc pas « ajoutés ».
                if !cfg!(windows) {
                    let ignores: std::collections::HashSet<String> =
                        ecritures.into_iter().flat_map(|e| e.skipped).collect();
                    rapport.added.retain(|b| !ignores.contains(&b.id));
                }
                Ok(rapport)
            });
            while !travail.is_finished() {
                let (fait, total) = progression.get();
                sortie(EvenementScan::Progression { fait, total });
                std::thread::sleep(PERIODE_PROGRESSION);
            }
            travail.join().unwrap_or_else(|_| Err("l'analyse a planté".to_string()))
        })?;
        let (fait, total) = progression.get();
        sortie(EvenementScan::Progression { fait, total });
        // Rechargement complet : plus sûr que d'appliquer les changements un par un.
        let neuve = Store::open_existing(cfg).and_then(|mut s| s.load(None)).map_err(|e| e.to_string())?;
        let neuve = self.restreindre(neuve);
        // Fichiers modifiés (même chemin, autre contenu) : leurs couvertures sont à refaire (le
        // cache disque ne connaît que l'identifiant ; la révision change aussi l'URL).
        for b in &rapport.updated {
            self.oublier_couverture(&b.id, b.front_cover_image());
        }
        {
            let mut g = self.verrou();
            // Remplacée seulement si la bibliothèque affichée est toujours celle qui a été
            // analysée (jamais d'écrasement après un changement de mode).
            if g.generation == generation && g.base.as_ref().is_some_and(|b| Arc::ptr_eq(b, base)) {
                poser(&mut g, neuve);
                g.generation += 1;
                g.contenu += 1;
                g.vue.clear();
            }
            g.ajoutes = rapport.added.iter().map(|b| b.id.clone()).collect();
        }
        self.negatif.lock().unwrap_or_else(|e| e.into_inner()).clear();
        let fin = EvenementScan::Termine {
            ajoutes: rapport.added.len(),
            mis_a_jour: rapport.updated.len(),
            manquants: rapport.missing.len(),
        };
        sortie(EvenementScan::Bilan(if prudente {
            BilanScan::prudent(rapport, dossiers.len())
        } else {
            BilanScan::depuis_rapport(&rapport, dossiers.len())
        }));
        Ok(fin)
    }
}

// ───────────────────────────── Pour le lecteur et l'édition ─────────────────────────────

impl Biblio {
    /// URL de la couverture d'un livre, révision comprise.
    pub fn url_couverture(&self, id: &str) -> String {
        let rev = self.revisions.lock().unwrap_or_else(|e| e.into_inner()).get(&id.to_ascii_lowercase()).copied();
        avec_revision(url_couverture(&self.urls, id), rev.as_ref())
    }

    /// Source de la bibliothèque ouverte.
    pub fn source(&self) -> SourceBiblio {
        let g = self.verrou();
        match (g.mode, &g.store, &g.comicrack) {
            (Some(Mode::Autonome), Some(c), _) => SourceBiblio::Autonome(c.clone()),
            (Some(Mode::Comicrack), _, Some(c)) => SourceBiblio::ComicrackMysql(c.clone()),
            (Some(Mode::Comicrack), _, None) if g.base.is_some() => SourceBiblio::ComicrackXml,
            _ => SourceBiblio::Aucune,
        }
    }

    /// Mode lié MySQL : paramètres de connexion (tests).
    #[cfg(test)]
    pub(crate) fn installer_comicrack_mysql(&self, cfg: DbConfig) {
        self.verrou().comicrack = Some(cfg);
    }

    /// Base MySQL de ComicRack où écrire, si l'option « Lecture et écriture » est choisie
    /// (`comicrack_write_config` de la version egui).
    pub fn config_comicrack_ecriture(&self) -> Option<DbConfig> {
        let SourceBiblio::ComicrackMysql(cfg) = self.source() else { return None };
        if let Some(c) = &self.commune {
            // Base commune : choix de l'administrateur pour le serveur, quels que soient les réglages du compte.
            let vue = self.interne.clone();
            let version = move |id: &str| version_affichee(&vue, id);
            return c.source().config_fiches(c.est_admin(), version);
        }
        let ecriture = reglages::lire(&self.data).ok()?.edition.ecriture_comicrack.unwrap_or(false);
        ecriture.then_some(cfg)
    }

    /// Livres ajoutés par la dernière analyse (vidé à la lecture) : automatismes `NewBooks`.
    pub fn prendre_ajoutes(&self) -> Vec<String> {
        std::mem::take(&mut self.verrou().ajoutes)
    }

    /// Une analyse est-elle en cours ?
    pub fn analyse_en_cours(&self) -> bool {
        self.verrou().scan_en_cours
    }

    /// Réserve la bibliothèque pour une opération d'édition : refusé pendant une analyse ou une
    /// autre opération ; l'analyse est refusée tant que la garde existe. Contrôle et réservation
    /// sous le même verrou (pas de course avec `lancer_scan`).
    pub fn prendre_edition(&self) -> Result<GardeEdition, String> {
        let mut g = self.verrou();
        if g.scan_en_cours {
            return Err(occupation::ANALYSE_EN_COURS.into());
        }
        if g.edition_en_cours {
            return Err("une opération est déjà en cours".into());
        }
        g.edition_en_cours = true;
        Ok(GardeEdition(self.interne.clone()))
    }

    /// Prépare une écriture en mémoire sur la bibliothèque : si des lecteurs en cours partagent
    /// encore la base (`Arc`), la copie profonde est faite ICI, hors du verrou, puis installée si
    /// la base n'a pas changé entre-temps. L'écriture qui suit (`Arc::make_mut` sous verrou) ne
    /// clone alors plus rien, sauf nouvelle course (toujours correct, juste plus lent).
    /// Pendant une analyse, la base reste partagée exprès (`Arc::ptr_eq` à la fin) : rien n'est fait.
    pub(crate) fn degager_base(&self) {
        for _ in 0..3 {
            let partagee = {
                let g = self.verrou();
                if g.scan_en_cours {
                    return;
                }
                match g.base.as_ref() {
                    Some(b) if Arc::strong_count(b) > 1 => b.clone(),
                    _ => return,
                }
            };
            // Copie profonde hors du verrou : les lecteurs (couvertures, listes) ne sont pas bloqués.
            let copie = Arc::new((*partagee).clone());
            let mut g = self.verrou();
            if g.scan_en_cours {
                return;
            }
            // Un écrivain concurrent aurait cloné (la base était partagée) : pointeur changé.
            if g.base.as_ref().is_some_and(|b| Arc::ptr_eq(b, &partagee)) {
                g.base = Some(copie);
                return;
            }
        }
    }

    /// Reporte dans la bibliothèque affichée des fiches relues après écriture (la plus récente
    /// l'emporte) ; avec `couvertures`, leurs couvertures sont oubliées (cache disque, cache
    /// négatif, révision de l'URL). Renvoie les identifiants mis à jour.
    pub fn remplacer_fiches(&self, fiches: &[LibraryBook], couvertures: bool) -> Vec<String> {
        let mut faits = Vec::new();
        let (fiches, hors) = self.trier_fiches(fiches.to_vec());
        self.degager_base();
        {
            let mut g = self.verrou();
            let sortis = Self::noter_masques(&mut g, &fiches, hors);
            if let Some(base) = g.base.as_mut() {
                let base = Arc::make_mut(base);
                for f in &fiches {
                    if let Some(b) = base.get_mut(&f.id) {
                        *b = f.clone();
                        faits.push(f.id.clone());
                    }
                }
            }
            if !faits.is_empty() || sortis > 0 {
                g.contenu += 1;
                g.vue.clear();
            }
        }
        for f in fiches.iter().filter(|f| couvertures && faits.contains(&f.id)) {
            self.oublier_couverture(&f.id, f.front_cover_image());
        }
        faits
    }

    /// Couverture d'un livre à refaire (fichier réécrit, converti, déplacé).
    pub fn oublier_couverture(&self, id: &str, image: usize) {
        // Cache partagé : l'entrée d'un fichier modifié n'est plus demandée, et l'ancienne n'est pas à
        // cette bibliothèque.
        if self.communes.is_none() {
            let cache = self.dossier_couvertures();
            for i in [0, image] {
                let _ = std::fs::remove_file(cache.join(couvertures::nom_cache(id, i)));
            }
        }
        self.negatif.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
        *self.revisions.lock().unwrap_or_else(|e| e.into_inner()).entry(id.to_ascii_lowercase()).or_insert(0) += 1;
    }
    /// Fiche d'un livre (copie), si une bibliothèque est ouverte.
    pub fn livre(&self, id: &str) -> Option<LibraryBook> {
        self.verrou().base.as_ref()?.get(id).cloned()
    }

    /// Fiche du livre dont le fichier est `chemin` (casse indifférente, comme la version egui, sauf pour un
    /// chemin Unix).
    pub fn livre_par_chemin(&self, chemin: &Path) -> Option<LibraryBook> {
        let base = self.verrou().base.clone()?;
        let p = chemin.to_string_lossy();
        let exact = is_case_sensitive(&p);
        base.books
            .iter()
            .find(|b| {
                b.file.as_deref().is_some_and(|f| (!exact && f.eq_ignore_ascii_case(&p)) || Path::new(f) == chemin)
            })
            .cloned()
    }

    /// Mode de la bibliothèque ouverte.
    pub fn mode(&self) -> Option<Mode> {
        self.verrou().mode
    }

    /// Base SQLite de ComicRust, en mode autonome seulement.
    pub fn store_autonome(&self) -> Option<StoreConfig> {
        let g = self.verrou();
        match (g.mode, &g.store) {
            (Some(Mode::Autonome), Some(c)) => Some(c.clone()),
            _ => None,
        }
    }

    /// Reporte dans la bibliothèque affichée une lecture écrite dans la base (page courante,
    /// dernière page lue, date d'ouverture), sans la recharger. Pendant une analyse, rien n'est
    /// changé : la base rechargée à la fin de l'analyse contient déjà la lecture.
    pub fn noter_lecture(&self, id: &str, courante: u32, derniere: u32, ouvert: &str) {
        self.degager_base();
        let mut g = self.verrou();
        if g.scan_en_cours {
            return;
        }
        let Some(base) = g.base.as_mut() else { return };
        if let Some(b) = Arc::make_mut(base).get_mut(id) {
            b.current_page = Some(courante);
            b.last_page_read = Some(derniere);
            b.opened = Some(ouvert.to_string());
            // Les tris « lecture » / « avancement » changent : vue recalculée.
            g.contenu += 1;
            g.vue.clear();
        }
    }
}

#[path = "biblio_commune.rs"]
mod commune_biblio;
pub use commune_biblio::copier_avancement;
use commune_biblio::sans_correspondance;
#[path = "biblio_manquants.rs"]
mod manquants_biblio;
#[path = "biblio_perimetre.rs"]
mod perimetre_biblio;
pub use perimetre_biblio::surveiller_partages;
use perimetre_biblio::{poser, BaseVisible};
#[path = "biblio_surveillance.rs"]
mod surveillance_biblio;
pub(crate) use surveillance_biblio::Ecartees;

// ───────────────────────────── Fonctions utilitaires ─────────────────────────────

/// Compteur de la fiche telle que la bibliothèque affichée la connaît (`None` : pas affichée).
fn version_affichee(interne: &Mutex<Interne>, id: &str) -> Option<i64> {
    let g = interne.lock().unwrap_or_else(|e| e.into_inner());
    let base = g.base.as_ref()?;
    base.get(id)?;
    base.rows.get(&id.trim().to_ascii_lowercase()).copied()
}

/// Groupe de l'IPC → regroupement du tri.
pub(crate) fn regroupement(g: Option<Groupe>) -> Regroupement {
    match g.unwrap_or_default() {
        Groupe::Aucun => Regroupement::Aucun,
        Groupe::Serie => Regroupement::Serie,
        Groupe::Editeur => Regroupement::Editeur,
        Groupe::Scenariste => Regroupement::Scenariste,
        Groupe::Annee => Regroupement::Annee,
        Groupe::Arc => Regroupement::Arc,
        Groupe::Genre => Regroupement::Genre,
        Groupe::Format => Regroupement::Format,
        Groupe::Etat => Regroupement::EtatLecture,
    }
}

/// Base de ComicRust choisie : MySQL si une connexion est enregistrée (`storeMysql`), sinon SQLite.
/// Mode autonome **SQLite** dont le fichier `data\comicrust.db` est absent (rien du tout à cet
/// emplacement) : chemin attendu. `None` dans tous les autres cas, où l'ouverture normale signale
/// l'erreur sans rien proposer de créer : autre mode, base MySQL (même si sa connexion enregistrée
/// est illisible ou incomplète : clé `storeMysql` présente dans les réglages), fichier présent,
/// dossier ou autre chose à cet emplacement.
pub(crate) fn base_autonome_absente(data: &Path, r: &Reglages) -> Option<PathBuf> {
    if r.mode != Some(Mode::Autonome) || r.store_mysql.is_some() || reglages::mysql_mentionne(data) {
        return None;
    }
    let StoreConfig::Sqlite(p) = config_autonome(data, r) else { return None };
    // `symlink_metadata` : un lien cassé compte comme « quelque chose » (jamais remplacé).
    p.symlink_metadata().is_err().then_some(p)
}

fn config_autonome(data: &Path, r: &Reglages) -> StoreConfig {
    if let Some(c) = &r.store_mysql {
        return StoreConfig::MySql(c.clone());
    }
    // Chemin explicite (et non `PortableSqlite`, calculé d'après l'exécutable) : même fichier
    // en production (`data\comicrust.db`), mais testable dans un dossier temporaire.
    StoreConfig::Sqlite(data.join(SQLITE_FILE_NAME))
}

/// Message d'échec d'ouverture de la base de ComicRust : sans mot de passe, avec un indice s'il
/// manque.
fn erreur_store(cfg: &StoreConfig, message: String) -> String {
    match cfg {
        StoreConfig::MySql(c) => connexion::avec_indice_mot_de_passe(message, c),
        _ => message,
    }
}

/// D'où viennent les livres, d'après ce que `charger` a ouvert.
fn source_de(store: &Option<StoreConfig>, cr: &Option<DbConfig>) -> SourceBase {
    match (store, cr) {
        (Some(StoreConfig::MySql(_)), _) | (_, Some(_)) => SourceBase::Mysql,
        (Some(_), None) => SourceBase::Sqlite,
        (None, None) => SourceBase::Xml,
    }
}

/// `is_file` avec délai maximal (thread détaché si le disque ne répond pas).
pub(crate) fn fichier_existe(chemin: PathBuf, delai: Duration) -> bool {
    crate::fichier::fichier_existe(chemin, delai)
}

/// Chemin tapé ou collé : espaces et guillemets autour retirés.
fn nettoyer_chemin(s: &str) -> String {
    s.trim().trim_matches('"').trim().to_string()
}

/// URL avec la révision de la couverture (`?v=n`), si elle a changé.
fn avec_revision(url: String, rev: Option<&u32>) -> String {
    match rev {
        Some(n) if *n > 0 => format!("{url}?v={n}"),
        _ => url,
    }
}

/// Bibliothèque chargée : livres, base ComicRust (autonome), connexion MySQL (ComicRack).
type Chargee = (ComicDatabase, Option<StoreConfig>, Option<DbConfig>);

/// Charge la bibliothèque décrite par les réglages (dans le fil de l'appelant).
fn charger(data: &Path, r: &Reglages) -> Result<Chargee, String> {
    match r.mode {
        None => Err("aucun mode choisi".into()),
        Some(Mode::Autonome) => {
            let cfg = config_autonome(data, r);
            let base = Store::open_existing(&cfg)
                .and_then(|mut s| s.load(None))
                .map_err(|e| erreur_store(&cfg, e.to_string()))?;
            Ok((base, Some(cfg), None))
        }
        Some(Mode::Comicrack) => {
            let Some(chemin) = r.chemin_ini.as_deref() else {
                // Saisie à la main (sans ComicRack.ini) : connexion enregistrée dans les réglages.
                let cfg = r.comicrack_mysql.clone().ok_or("ComicRack.ini non indiqué")?;
                let base = ComicDatabase::load(&cfg, None)
                    .map_err(|e| connexion::avec_indice_mot_de_passe(e.to_string(), &cfg))?;
                return Ok((base, None, Some(cfg)));
            };
            let xml = chemin.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("xml"));
            if xml {
                return Ok((charger_comicdb_xml(chemin)?, None, None));
            }
            let cfg = DbConfig::from_comicrack_ini(chemin).map_err(|e| e.to_string())?;
            let base = ComicDatabase::load(&cfg, None).map_err(|e| {
                if cfg.password.is_empty() {
                    format!("{e}\n\nAucun mot de passe dans ce ComicRack.ini : la base ne peut pas être ouverte.")
                } else {
                    e.to_string()
                }
            })?;
            Ok((base, None, Some(cfg)))
        }
    }
}

/// Livres d'un `ComicDb.xml` de ComicRack (bibliothèque sans MySQL).
fn charger_comicdb_xml(chemin: &Path) -> Result<ComicDatabase, String> {
    let texte = std::fs::read_to_string(chemin).map_err(|e| format!("{} : {e}", chemin.display()))?;
    let lib = comicrust_core::Library::from_xml(texte.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("{} illisible : {e}", chemin.display()))?;
    Ok(ComicDatabase::from_books(lib.books.book))
}

/// Emplacements habituels de `ComicRack.ini` (à côté de `ComicRack.exe`).
pub(crate) fn chercher_ini() -> Option<PathBuf> {
    let mut dossiers: Vec<PathBuf> = Vec::new();
    for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
        if let Some(d) = std::env::var_os(var) {
            dossiers.push(PathBuf::from(&d).join("ComicRack Community Edition"));
            dossiers.push(PathBuf::from(&d).join("ComicRack"));
        }
    }
    dossiers.into_iter().map(|d| d.join("ComicRack.ini")).find(|p| p.is_file())
}

fn non_vide(v: &Option<String>) -> Option<String> {
    v.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

fn url_couverture(urls: &BaseUrlImages, id: &str) -> String {
    let mut enc = String::with_capacity(id.len());
    for o in id.bytes() {
        if o.is_ascii_alphanumeric() || matches!(o, b'-' | b'_' | b'.' | b'~') {
            enc.push(o as char);
        } else {
            enc.push_str(&format!("%{o:02X}"));
        }
    }
    urls.couverture(&enc)
}

/// Nom du protocole de ressources des couvertures.
pub use crate::urls::PROTOCOLE_COUVERTURES;

/// Identifiant d'un livre d'après l'URI d'une requête `cr-couv` : le chemin (`/<id>`), à défaut
/// l'hôte (`cr-couv://<id>`), décodé (`%XX`).
pub fn id_depuis_uri(chemin: &str, hote: Option<&str>) -> String {
    let brut = chemin.trim_matches('/');
    let brut = if brut.is_empty() { hote.unwrap_or("") } else { brut };
    let octets = brut.as_bytes();
    let mut sortie = Vec::with_capacity(octets.len());
    let mut i = 0;
    while i < octets.len() {
        if octets[i] == b'%' && i + 2 < octets.len() {
            let hex = std::str::from_utf8(&octets[i + 1..i + 3]).ok();
            if let Some(h) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                sortie.push(h);
                i += 3;
                continue;
            }
        }
        sortie.push(octets[i]);
        i += 1;
    }
    String::from_utf8_lossy(&sortie).into_owned()
}

/// Titre de la pile d'un livre : sa série affichée, `(sans série)` si elle est vide.
pub(crate) fn titre_pile(b: &LibraryBook) -> String {
    crate::tri::Regroupement::Serie.titre(b)
}

fn non_vide_txt(s: &str) -> Option<String> {
    Some(s.trim().to_string()).filter(|s| !s.is_empty())
}

fn resume(b: &LibraryBook, urls: &BaseUrlImages) -> LivreResume {
    LivreResume {
        id: b.id.clone(),
        titre: non_vide(&b.title).unwrap_or_else(|| b.caption()),
        // Valeurs affichées : fiche, sinon déduites du nom de fichier (ShadowSeries / ShadowNumber).
        serie: non_vide_txt(&b.shadow_series()),
        numero: non_vide_txt(&b.shadow_number()).filter(|n| n != "-"),
        editeur: non_vide(&b.publisher),
        annee: b.year.filter(|y| *y > 0),
        volume: b.volume.filter(|v| *v >= 0),
        mois: b.month.filter(|m| *m > 0),
        scenariste: non_vide(&b.writer),
        note: b.rating.filter(|r| *r > 0.0),
        ajoute: non_vide(&b.added).filter(|d| !d.starts_with("0001-01-01")),
        fichier: non_vide(&b.file),
        avancement: b.read_percent().filter(|p| *p > 0),
        pages: b.page_count.unwrap_or(0),
        lu: b.has_been_read(),
        url_couverture: url_couverture(urls, &b.id),
        groupe: None,
        rang: None,
        manquant: crate::manquants::est_manquant(b),
        sans_correspondance: false, // posé par `Biblio::lister`
    }
}

/// Fait primer la lecture faite dans ComicRust (`avancement.json`) quand elle est plus avancée que
/// celle de la fiche, comme la version egui (`read_percent` : le plus avancé des deux). `lu` suit.
///
/// Relecture (C-06, tauri-v0.7.3) : si le livre est lu (fiche ou ComicRust) et que ComicRust a noté
/// une position avant la dernière page **pendant une séance ouverte sur le livre déjà lu**
/// ([`Avancement::relecture`](crate::avancement::Avancement::relecture)), le livre reste lu et
/// `relecture` donne cette position. Rien n'est écrit (ni fiche ComicRack, ni base).
pub fn fusionner_lecture(d: &mut LivreDetail, local: Option<crate::avancement::Avancement>) {
    let Some(a) = local else { return };
    if let Some(pct) = a.pourcentage() {
        if pct > d.progression.unwrap_or(0) {
            d.progression = Some(pct);
            d.lu = pct >= comicrust_core::library::READ_THRESHOLD;
            d.page_lue = Some(((a.page_max + 1) as u32).min(d.pages.max(a.pages as u32).max(1)));
            d.source_lecture = Some("comicrust".to_string());
        }
    }
    d.relecture = None;
    if d.lu && a.relecture {
        let total = d.pages.max(a.pages as u32);
        let page = a.page as u32 + 1;
        if page < total {
            let pourcentage = ((page * 100 + total / 2) / total).clamp(1, 99);
            d.relecture = Some(Relecture { page, total, pourcentage });
        }
    }
}

/// Fiche détaillée d'un livre, sans accès disque (tests).
#[cfg(test)]
pub fn detail_pour_test(b: &LibraryBook) -> LivreDetail {
    detail(b, &BaseUrlImages::default())
}

fn detail(b: &LibraryBook, urls: &BaseUrlImages) -> LivreDetail {
    let fichier = non_vide(&b.file);
    LivreDetail {
        id: b.id.clone(),
        titre: non_vide(&b.title).unwrap_or_else(|| b.caption()),
        serie: non_vide(&b.series),
        numero: non_vide(&b.number),
        volume: b.volume.filter(|v| *v >= 0),
        annee: b.year.filter(|y| *y > 0),
        mois: b.month.filter(|m| *m > 0),
        jour: b.day.filter(|j| *j > 0),
        editeur: non_vide(&b.publisher),
        collection: non_vide(&b.imprint),
        pages: b.page_count.unwrap_or(0),
        lu: b.has_been_read(),
        progression: b.read_percent(),
        page_courante: b.last_page_read,
        page_lue: b.last_page_read.filter(|p| *p > 0).map(|p| p + 1),
        source_lecture: b.read_percent().filter(|p| *p > 0).map(|_| "comicrack".to_string()),
        relecture: None,
        scenariste: non_vide(&b.writer),
        dessinateur: non_vide(&b.penciller),
        encreur: non_vide(&b.inker),
        coloriste: non_vide(&b.colorist),
        lettreur: non_vide(&b.letterer),
        artiste_couverture: non_vide(&b.cover_artist),
        redacteur: non_vide(&b.editor),
        traducteur: non_vide(&b.translator),
        genre: non_vide(&b.genre),
        arc_narratif: non_vide(&b.story_arc),
        personnages: non_vide(&b.characters),
        equipes: non_vide(&b.teams),
        lieux: non_vide(&b.locations),
        etiquettes: non_vide(&b.tags),
        resume: non_vide(&b.summary),
        notes: non_vide(&b.notes),
        critique: non_vide(&b.review),
        format: non_vide(&b.format),
        langue: non_vide(&b.language_iso),
        classement_age: non_vide(&b.age_rating),
        noir_et_blanc: non_vide(&b.black_and_white),
        manga: non_vide(&b.manga),
        note: b.rating.filter(|r| *r > 0.0),
        note_communaute: b.community_rating.filter(|r| *r > 0.0),
        isbn: non_vide(&b.isbn),
        web: non_vide(&b.web),
        taille_fichier: b.file_size,
        date_ajout: non_vide(&b.added).filter(|d| !d.starts_with("0001-01-01")),
        derniere_lecture: non_vide(&b.opened).filter(|d| !d.starts_with("0001-01-01")),
        fichier_present: false, // calculé par `Biblio::detail` (avec délai)
        fichier,
        // Même règle que le badge de la liste (`LivreResume::manquant`) : le livre a un fichier.
        manquant: crate::manquants::est_manquant(b),
        sans_correspondance: false, // posé par `Biblio::detail`
        url_couverture: url_couverture(urls, &b.id),
    }
}
