//! Annulation des actions sur les **fiches de livres** (« Annuler la dernière action »), branchée
//! sur `historique.rs` : modifier des fiches, appliquer un script, marquer lu / non lu, renommer ou
//! déplacer des fichiers, retirer de la bibliothèque (mode ComicRust).
//!
//! # Principe
//!
//! Même règle que pour les listes : l'inverse est un **état d'avant**, jamais une commande rejouée,
//! et il n'est appliqué que si rien n'a bougé depuis.
//!
//! - Chaque fiche gardée ([`EntreeFiche`]) porte le **compteur de sa ligne après l'action**
//!   (`update_counter` : base de ComicRust, ou ligne `comics` de ComicRack). À l'annulation, un
//!   compteur différent signifie que quelqu'un d'autre a modifié le livre (autre poste, ComicRack,
//!   lecture dans ComicRust) : **conflit**, l'action est retirée de l'historique et rien n'est écrit.
//! - Les fichiers déplacés ([`Deplacement`]) sont remis par `files::remettre_fichier` **en ordre inverse**,
//!   après contrôle que chaque fichier est toujours à sa nouvelle place et que l'ancienne est libre
//!   (`undo_move_blocker`). L'annulation ne remplace jamais un fichier et ne supprime que ce que
//!   l'action a créé : la copie faite pour un déplacement entre volumes (une fois l'original
//!   recopié et vérifié) et les dossiers créés, **s'ils sont vides**.
//! - Les fiches sont écrites **après** les fichiers (`comicrust_core::edit::restore_books`).
//!   - Base de ComicRust : une seule transaction pour toutes. Si elle est refusée (conflit de dernière minute, base
//!     injoignable), tous les fichiers sont remis où l'action les avait mis.
//!   - Base de ComicRack : une transaction par fiche, donc aussi **un livre à la fois**, fichier et fiche ensemble. Un
//!     refus ne touche que ce livre, dont le fichier est remis ; les autres sont annulés et le message le nomme.
//! - Chaque déplacement est noté le temps de l'opération ([`crate::deplacements`]) : une coupure se répare à l'ouverture
//!   suivante.
//!
//! # Verrous et affichage
//!
//! Comme les commandes d'origine : [`Biblio::prendre_edition`] (aucune analyse ni opération en
//! cours : une opération en arrière-plan tient cette garde, `Edition::occuper` serait donc
//! redondant), refus en lecture seule, fichiers libérés dans le lecteur le temps du déplacement,
//! puis `remplacer_fiches` et signalement à la surveillance (`signaler_ecriture_autonome` /
//! `signaler_rapport_comicrack`) pour que l'annulation ne revienne pas comme modification extérieure.
//!
//! # Ce qui n'est pas annulable
//!
//! - **ComicInfo.xml écrit dans le fichier** (option « écrire dans le fichier » de la fenêtre Infos) :
//!   le fichier n'est pas restauré. L'action reste annulable côté fiche ; la fiche restaurée est
//!   marquée « ComicInfo.xml à écrire » (le fichier ne la reflète plus) et le message de succès le dit
//!   ([`NOTE_COMICINFO`]).
//! - Retrait de la bibliothèque en mode ComicRack (MySQL) ou `ComicDb.xml` : rien n'est empilé.

use crate::avancement::Avancement;
use crate::biblio::Biblio;
use crate::deplacements::Lot;
use crate::edition::{cible_de, compteur_deplacement, refus_ecriture_base, Cible};
use crate::historique::{ErreurAnnulation, Inverse};
use crate::lecteur::Lecteur;
use comicrust_core::db::{DbConfig, WriteReport, ECRITURE_INTERROMPUE};
use comicrust_core::edit::files::{move_file, remettre_fichier, retirer_dossiers, undo_move_blocker, MovedFile};
use comicrust_core::edit::{restore_books, EditTarget, RestoreItem, RestoreReport, RestoreScope};
use comicrust_core::library::LibraryBook;
use comicrust_core::store::Store;
use std::collections::HashMap;
use std::path::PathBuf;

/// Mise en garde donnée après l'annulation d'une action qui a écrit des ComicInfo.xml.
pub const NOTE_COMICINFO: &str =
    "Fiches restaurées ; le fichier ComicInfo.xml écrit dans les fichiers n'est pas restauré (fiches marquées « à écrire »).";

// ───────────────────────────── Types ─────────────────────────────

/// Une fiche à remettre.
#[derive(Debug, Clone)]
pub struct EntreeFiche {
    /// Fiche d'avant (portée [`RestoreScope::Full`]), ou seulement son identifiant et son fichier
    /// d'avant (`Location`), ou sa lecture d'avant (`Reading`).
    pub avant: LibraryBook,
    /// Compteur de la ligne **après** l'action : l'annulation exige de le retrouver.
    pub compteur: i64,
    /// Compteur de la ligne **avant** l'action (relu juste avant, `None` si illisible). Sert à
    /// enchaîner les annulations : une fois cette action annulée, la ligne a un nouveau compteur, et
    /// l'action précédente sur le même livre (dont le compteur « après » était celui-ci) doit
    /// garder la main ; si un autre changement s'est glissé entre les deux, les compteurs diffèrent
    /// et l'annulation de l'action précédente reste un conflit.
    pub compteur_avant: Option<i64>,
    pub portee: RestoreScope,
    /// Le ComicInfo.xml de cette fiche a été écrit dans son fichier par l'action.
    pub info_ecrit: bool,
}

/// Un fichier déplacé par l'action, et le livre concerné.
#[derive(Debug, Clone)]
pub struct Deplacement {
    pub livre: String,
    pub fichier: MovedFile,
}

impl Deplacement {
    fn concerne(&self, e: &EntreeFiche) -> bool {
        self.livre.eq_ignore_ascii_case(&e.avant.id)
    }
}

/// Fiches et fichiers à remettre (« Modifier N livres », script, renommage / déplacement).
#[derive(Debug, Clone, Default)]
pub struct DeltaFiches {
    pub entrees: Vec<EntreeFiche>,
    /// Déplacements faits, dans l'ordre où ils ont eu lieu (défaits en ordre inverse).
    pub deplacements: Vec<Deplacement>,
}

/// Avancement local (`avancement.json`) d'un fichier, avant et après « Marquer comme lu / non lu ».
#[derive(Debug, Clone, PartialEq)]
pub struct AvancementLocal {
    pub fichier: PathBuf,
    pub avant: Option<Avancement>,
    pub apres: Option<Avancement>,
}

/// « Marquer comme lu / non lu » : lecture d'avant des fiches, et avancement local.
#[derive(Debug, Clone, Default)]
pub struct DeltaLecture {
    pub fiches: DeltaFiches,
    pub avancements: Vec<AvancementLocal>,
}

/// « Retirer de la bibliothèque » (base de ComicRust) : fiches supprimées, à réinsérer à
/// l'identique (mêmes identifiants : les listes de lecture retrouvent leurs livres d'elles-mêmes).
#[derive(Debug, Clone, Default)]
pub struct DeltaRetrait {
    pub fiches: Vec<LibraryBook>,
    /// Compteur de la ligne de chaque fiche juste avant le retrait (identifiant en minuscules).
    pub compteurs_avant: HashMap<String, i64>,
}

// ───────────────────────────── Biblio : lecteur, compteurs, empilement ─────────────────────────────

impl Biblio {
    /// Branche le lecteur (avancement local, libération des fichiers) pour les annulations.
    /// Sans lui, l'avancement local n'est pas remis et les fichiers ne sont pas libérés.
    pub fn brancher_lecteur(&self, lecteur: Lecteur) {
        *self.lecteur_annulation.lock().unwrap_or_else(|e| e.into_inner()) = Some(lecteur);
    }

    /// Défait [`Biblio::brancher_lecteur`] (services remplacés).
    pub fn debrancher_lecteur(&self) {
        *self.lecteur_annulation.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    fn lecteur_branche(&self) -> Option<Lecteur> {
        self.lecteur_annulation.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Compteur actuel de la ligne de chaque livre `ids` (clé : identifiant en minuscules ; un
    /// livre absent de la base n'a pas d'entrée).
    pub(crate) fn compteurs_fiches(&self, cible: &Cible, ids: &[String]) -> Result<HashMap<String, i64>, String> {
        match cible {
            Cible::Store(cfg) => Store::open_existing(cfg)
                .and_then(|mut st| st.row_counters(ids))
                .map_err(|e| format!("base ComicRust inaccessible : {e}")),
            Cible::Comicrack(cfg) => {
                let wanted: Vec<String> = ids.iter().map(|i| i.to_ascii_lowercase()).collect();
                comicrust_core::db::fetch_records(cfg, &wanted)
                    .map(|m| m.into_iter().map(|(id, r)| (id.to_ascii_lowercase(), r.counter)).collect())
                    .map_err(|e| format!("base ComicRack inaccessible : {e}"))
            }
            Cible::LectureSeule(m) => Err(m.clone()),
        }
    }

    /// Empile `inverse` après une action réussie. `lignes` : nombre de fiches touchées ; au-delà du
    /// plafond de l'historique rien n'est empilé **et la pile est vidée** (une annulation des actions
    /// précédentes serait trompeuse). Renvoie le numéro de l'action si elle est empilée.
    pub(crate) fn empiler_inverse(&self, libelle: String, lignes: usize, inverse: Inverse) -> Option<u64> {
        if lignes == 0 {
            return None;
        }
        if lignes > self.historique.lignes_max() {
            self.historique.vider();
            return None;
        }
        Some(self.historique.empiler(libelle, self.cle_historique(), inverse))
    }

    /// Empile l'annulation d'une action sur des fiches (rien si `delta` est vide). Les compteurs
    /// des entrées sont ceux d'**après** l'action. Libellé : « Modifier 3 livres »…
    pub(crate) fn empiler_fiches(&self, libelle: String, delta: DeltaFiches) -> Option<u64> {
        if delta.entrees.is_empty() && delta.deplacements.is_empty() {
            return None;
        }
        let n = delta.entrees.len().max(delta.deplacements.len());
        self.empiler_inverse(libelle, n, Inverse::Fiches(delta))
    }

    /// Remplace, dans `delta`, les compteurs des entrées par les compteurs **actuels** (action qui a
    /// encore écrit les fiches après coup : ComicInfo.xml, renommages). `false` : base illisible ou
    /// livre disparu, l'action ne doit pas être empilée.
    pub(crate) fn actualiser_compteurs(&self, delta: &mut DeltaFiches) -> bool {
        let cible = cible_de(self);
        let ids: Vec<String> = delta.entrees.iter().map(|e| e.avant.id.clone()).collect();
        let Ok(actuels) = self.compteurs_fiches(&cible, &ids) else { return false };
        for e in &mut delta.entrees {
            match actuels.get(&e.avant.id.to_ascii_lowercase()) {
                Some(c) => e.compteur = *c,
                None => return false,
            }
        }
        true
    }
}

impl Biblio {
    /// Historique d'un script appliqué (`script_appliquer`) : fiches d'avant des livres modifiés
    /// (`EditReport::before`) et fichiers renommés (`Resultat::moves`). Rien n'est empilé si rien
    /// n'a changé, ni si l'application a échoué (`fatal`). Les ComicInfo.xml écrits ne sont pas
    /// restaurés ([`NOTE_COMICINFO`]). Les compteurs sont ceux que l'application a elle-même écrits : une fiche que
    /// ComicRack change aussitôt après n'est plus annulable. Relus seulement si des ComicInfo.xml ont été écrits.
    pub(crate) fn empiler_script(&self, nom: &str, r: &crate::scripts::apercu::Resultat, pre: &HashMap<String, i64>) {
        if r.fatal.is_some() {
            return;
        }
        let mut delta = DeltaFiches::default();
        let ecrit = |id: &str| r.comicinfo_ids.iter().any(|i| i.eq_ignore_ascii_case(id));
        if let Some(e) = &r.edit {
            for (b, c) in &e.before {
                delta.entrees.push(EntreeFiche::nouvelle(b.clone(), *c, RestoreScope::Full, ecrit(&b.id), pre));
            }
        }
        for m in &r.moves {
            let compteur = compteur_deplacement(m);
            delta.deplacements.push(Deplacement { livre: m.book.id.clone(), fichier: m.moved.clone() });
            if let Some(e) = delta.entrees.iter_mut().find(|e| e.avant.id.eq_ignore_ascii_case(&m.book.id)) {
                e.compteur = compteur.unwrap_or(e.compteur);
            } else {
                // Livre seulement renommé : on ne remet que l'emplacement du fichier.
                let mut avant = m.book.clone();
                avant.file =
                    Some(m.fichier_base.clone().unwrap_or_else(|| m.moved.from.to_string_lossy().into_owned()));
                delta.entrees.push(EntreeFiche::nouvelle(
                    avant,
                    // Fiche inchangée (casse seule) : elle a toujours le compteur d'avant.
                    compteur.or_else(|| pre.get(&m.book.id.to_ascii_lowercase()).copied()).unwrap_or(0),
                    RestoreScope::Location,
                    false,
                    pre,
                ));
            }
        }
        if delta.entrees.is_empty() {
            return;
        }
        if r.infos_demandees && !self.actualiser_compteurs(&mut delta) {
            return;
        }
        self.empiler_fiches(format!("{LIBELLE_SCRIPT}{nom}"), delta);
    }
}

impl EntreeFiche {
    /// Entrée dont le compteur « après » est encore à renseigner (`compteur_avant` : compteurs relus
    /// avant l'action, par identifiant en minuscules).
    pub fn nouvelle(
        avant: LibraryBook,
        compteur: i64,
        portee: RestoreScope,
        info_ecrit: bool,
        compteurs_avant: &HashMap<String, i64>,
    ) -> Self {
        let compteur_avant = compteurs_avant.get(&avant.id.to_ascii_lowercase()).copied();
        EntreeFiche { avant, compteur, compteur_avant, portee, info_ecrit }
    }

    fn a_remettre(&self, book: LibraryBook) -> RestoreItem {
        RestoreItem {
            book,
            counter: self.compteur,
            scope: self.portee,
            mark_info_dirty: self.info_ecrit && self.portee == RestoreScope::Full,
        }
    }
}

/// Début du libellé d'une application de script dans l'historique.
pub const LIBELLE_SCRIPT: &str = "Appliquer le script ";

/// « Modifier 1 livre » / « Modifier 3 livres ».
pub fn libelle_livres(verbe: &str, n: usize) -> String {
    format!("{verbe} {n} livre{}", if n > 1 { "s" } else { "" })
}

// ───────────────────────────── Annulation des fiches ─────────────────────────────

fn conflit_livre(livres: &[&LibraryBook]) -> ErreurAnnulation {
    let nom = livres.first().map(|b| b.caption()).unwrap_or_default();
    let reste = livres.len().saturating_sub(1);
    let qui = if reste == 0 { format!("« {nom} »") } else { format!("« {nom} » et {reste} autre(s) livre(s)") };
    ErreurAnnulation::Conflit(format!(
        "{qui} a été modifié depuis : annulation impossible (l'action est retirée de l'historique)."
    ))
}

impl DeltaFiches {
    /// Note le retour de tous les fichiers, avant d'en toucher un.
    fn noter(&self, biblio: &Biblio) -> Lot {
        let retours = self.deplacements.iter();
        Lot::noter(biblio, retours.map(|d| (d.livre.as_str(), d.fichier.to.clone(), d.fichier.from.clone())))
    }

    fn avec_fichiers(&self) -> bool {
        !self.deplacements.is_empty()
    }

    /// Pourquoi l'annulation est indisponible maintenant (`None` : possible).
    pub fn raison_refus(&self, biblio: &Biblio) -> Option<String> {
        let cible = cible_de(biblio);
        if self.avec_fichiers() {
            if let Err(m) = cible.fichiers_modifiables() {
                return Some(m);
            }
        } else if let Some(m) = cible.lecture_seule() {
            return Some(m.to_string());
        }
        refus_ecriture_base(biblio, &cible).err()
    }

    /// Annule : contrôles, fichiers remis, puis fiches (voir le module).
    pub fn annuler(&self, biblio: &Biblio) -> Result<(), ErreurAnnulation> {
        let _garde = biblio.prendre_edition().map_err(ErreurAnnulation::Impossible)?;
        self.annuler_tenu(biblio)
    }

    /// [`DeltaFiches::annuler`] quand l'appelant tient déjà la garde d'édition.
    fn annuler_tenu(&self, biblio: &Biblio) -> Result<(), ErreurAnnulation> {
        let cible = cible_de(biblio);
        if let Some(m) = self.raison_refus(biblio) {
            return Err(ErreurAnnulation::Impossible(m));
        }
        // 1. Aucune fiche ne doit avoir changé depuis l'action.
        let ids: Vec<String> = self.entrees.iter().map(|e| e.avant.id.clone()).collect();
        let actuels = biblio.compteurs_fiches(&cible, &ids).map_err(ErreurAnnulation::Impossible)?;
        let changes: Vec<&LibraryBook> = self
            .entrees
            .iter()
            .filter(|e| actuels.get(&e.avant.id.to_ascii_lowercase()) != Some(&e.compteur))
            .map(|e| &e.avant)
            .collect();
        if !changes.is_empty() {
            return Err(conflit_livre(&changes));
        }
        // 2. Chaque fichier est toujours à sa nouvelle place, l'ancienne est libre.
        if let Some(m) = self.deplacements.iter().find_map(|d| undo_move_blocker(&d.fichier)) {
            return Err(ErreurAnnulation::Conflit(format!(
                "{m} : annulation impossible (l'action est retirée de l'historique)."
            )));
        }
        let lecteur = biblio.lecteur_branche();
        if let Cible::Comicrack(cfg) = &cible {
            return self.annuler_par_livre(biblio, cfg, lecteur.as_ref());
        }
        // 3. Fichiers remis, en ordre inverse.
        let mut lot = self.noter(biblio);
        let mut defaits: Vec<&Deplacement> = Vec::new();
        let mut echecs: Vec<(&Deplacement, String)> = Vec::new();
        for d in self.deplacements.iter().rev() {
            let _libere = lecteur.as_ref().map(|l| l.liberer(std::slice::from_ref(&d.fichier.to)));
            match remettre_fichier(&d.fichier) {
                Ok(()) => defaits.push(d),
                Err(e) => {
                    lot.echec(&d.livre, &d.fichier.to, &e.to_string());
                    echecs.push((d, e.to_string()));
                }
            }
        }
        // 4. Fiches : celles dont le fichier n'a pas pu être remis gardent leur emplacement actuel.
        let en_echec = |id: &str| echecs.iter().any(|(d, _)| d.livre.eq_ignore_ascii_case(id));
        let mut items: Vec<RestoreItem> = Vec::new();
        for e in &self.entrees {
            let mut avant = e.avant.clone();
            if en_echec(&avant.id) {
                match (e.portee, biblio.livre(&avant.id)) {
                    (RestoreScope::Full, Some(courante)) => {
                        avant.file = courante.file;
                        avant.file_size = courante.file_size;
                        avant.file_modified_time = courante.file_modified_time;
                        avant.file_creation_time = courante.file_creation_time;
                    }
                    _ => continue,
                }
            }
            items.push(e.a_remettre(avant));
        }
        let rapport = {
            let ecrire = |cible: EditTarget<'_>| restore_books(cible, &items);
            match &cible {
                Cible::Store(cfg) => Store::open_existing(cfg).and_then(|mut st| ecrire(EditTarget::Store(&mut st))),
                // Déjà traitées : base de ComicRack plus haut, lecture seule par `raison_refus`.
                Cible::Comicrack(_) | Cible::LectureSeule(_) => {
                    return Err(ErreurAnnulation::Impossible(crate::edition::AUCUNE_BIBLIOTHEQUE.into()))
                }
            }
        };
        let rapport = match rapport {
            Ok(r) => r,
            Err(e) => {
                let rollback = refaire(&defaits, &mut lot);
                // La base a pu enregistrer sans que sa réponse arrive : l'ouverture suivante tranchera.
                if e.to_string().contains(ECRITURE_INTERROMPUE) {
                    defaits.iter().for_each(|d| lot.desaccord(&d.livre));
                }
                lot.fini();
                return Err(ErreurAnnulation::Impossible(format!(
                    "base inaccessible, rien n'a été annulé : {e}{rollback}"
                )));
            }
        };
        if !rapport.missing.is_empty() || !rapport.conflicts.is_empty() {
            // Modification de dernière minute : fichiers remis là où l'action les avait mis.
            let rollback = refaire(&defaits, &mut lot);
            lot.fini();
            return Err(ErreurAnnulation::Conflit(format!(
                "Un livre a été modifié pendant l'annulation : annulation impossible (l'action est retirée de l'historique).{rollback}"
            )));
        }
        lot.fini();
        // Après les fiches : jusque-là, une coupure peut obliger à y remettre un fichier.
        defaits.iter().for_each(|d| retirer_dossiers(&d.fichier));
        // 5. Affichage et surveillance.
        publier(biblio, &rapport, lecteur.as_ref(), &defaits, items.iter().any(|i| i.scope == RestoreScope::Full));
        // Les actions précédentes sur ces livres doivent retrouver le nouveau compteur des lignes.
        let nouveaux: HashMap<String, i64> = match rapport.store_counter {
            Some(c) => rapport.written.iter().map(|b| (b.id.to_ascii_lowercase(), c)).collect(),
            None => HashMap::new(),
        };
        let chaine: Vec<(String, i64, i64)> = self
            .entrees
            .iter()
            .filter_map(|e| {
                let id = e.avant.id.to_ascii_lowercase();
                let nouveau = nouveaux.get(&id).copied().unwrap_or(e.compteur);
                Some((id, e.compteur_avant?, nouveau))
            })
            .collect();
        biblio.historique().rechainer(&chaine);
        if !rapport.failed.is_empty() || !echecs.is_empty() {
            let mut m: Vec<String> = rapport.failed.iter().map(|(id, m)| format!("{id} : {m}")).collect();
            m.extend(echecs.iter().map(|(d, e)| format!("{} : {e}", d.fichier.to.display())));
            return Err(ErreurAnnulation::Conflit(format!(
                "Annulation partielle (l'action est retirée de l'historique) : {}.",
                m.join(" ; ")
            )));
        }
        Ok(())
    }
}

/// Au-delà, la base ne répond plus aux écritures : les livres suivants ne sont pas essayés.
const ECHECS_DE_SUITE: usize = 3;

/// Sort d'un livre dans une annulation livre par livre.
enum Issue {
    Fait(Box<RestoreReport>),
    /// Fiche changée ou supprimée entre-temps : ce livre ne s'annulera plus.
    Perdu,
    /// Pas annulé, peut l'être plus tard. `fiche_seule` : son fichier est déjà revenu et n'a pas pu repartir.
    Reste {
        motif: String,
        fiche_seule: bool,
    },
}

impl DeltaFiches {
    /// Base de ComicRack : fichier et fiche défaits ensemble, un livre à la fois (dernier déplacé d'abord).
    fn annuler_par_livre(
        &self,
        biblio: &Biblio,
        cfg: &DbConfig,
        lecteur: Option<&Lecteur>,
    ) -> Result<(), ErreurAnnulation> {
        let mut ordre: Vec<&EntreeFiche> = Vec::new();
        for d in self.deplacements.iter().rev() {
            let e = self.entrees.iter().find(|e| e.avant.id.eq_ignore_ascii_case(&d.livre));
            ordre.extend(e.filter(|e| !ordre.iter().any(|o| std::ptr::eq(*o, *e))));
        }
        let deplaces = ordre.len();
        ordre.extend(self.entrees.iter().filter(|e| !self.deplacements.iter().any(|d| d.concerne(e))));
        let mut issues: Vec<(&EntreeFiche, Issue)> = Vec::new();
        // Sans fichier, rien ne peut se désaccorder : ces fiches partent ensemble.
        let (avec, sans) = ordre.split_at(deplaces);
        let mut echecs = 0;
        let mut lot = self.noter(biblio);
        for e in avec {
            let issue = if echecs >= ECHECS_DE_SUITE {
                Issue::Reste { motif: "pas essayé, la base refuse les écritures".into(), fiche_seule: false }
            } else {
                let siens: Vec<&Deplacement> = self.deplacements.iter().rev().filter(|d| d.concerne(e)).collect();
                self.annuler_un_livre(&mut lot, cfg, lecteur, e, &siens)
            };
            echecs = if matches!(issue, Issue::Reste { .. }) { echecs + 1 } else { 0 };
            issues.push((e, issue));
        }
        lot.fini();
        if !sans.is_empty() {
            issues.extend(remettre_fiches(cfg, sans));
        }
        self.conclure(biblio, lecteur, issues)
    }

    fn annuler_un_livre(
        &self,
        lot: &mut Lot,
        cfg: &DbConfig,
        lecteur: Option<&Lecteur>,
        e: &EntreeFiche,
        siens: &[&Deplacement],
    ) -> Issue {
        let chemins: Vec<PathBuf> = siens.iter().map(|d| d.fichier.to.clone()).collect();
        let _libere = lecteur.map(|l| l.liberer(&chemins));
        let mut defaits: Vec<&Deplacement> = Vec::new();
        let mut echec = None;
        for d in siens {
            match remettre_fichier(&d.fichier) {
                Ok(()) => defaits.push(d),
                Err(m) => {
                    lot.echec(&d.livre, &d.fichier.to, &m.to_string());
                    echec = Some(Issue::Reste { motif: m.to_string(), fiche_seule: false });
                    break;
                }
            }
        }
        let issue = echec.unwrap_or_else(|| {
            let mut v = remettre_fiches(cfg, &[e]);
            v.pop().map_or(Issue::Perdu, |(_, i)| i)
        });
        if matches!(issue, Issue::Fait(_)) {
            siens.iter().for_each(|d| retirer_dossiers(&d.fichier));
            return issue;
        }
        if matches!(&issue, Issue::Reste { motif, .. } if motif.contains(ECRITURE_INTERROMPUE)) {
            // La base a pu enregistrer sans que sa réponse arrive : l'ouverture suivante tranchera.
            defaits.iter().for_each(|d| lot.desaccord(&d.livre));
        }
        // La fiche n'a pas suivi : le fichier repart où elle le dit.
        let rollback = refaire(&defaits, lot);
        if rollback.is_empty() {
            return issue;
        }
        // Resté noté : l'ouverture suivante de la bibliothèque réessaiera.
        let motif = match issue {
            Issue::Reste { motif, .. } => motif,
            _ => "fiche modifiée entre-temps".into(),
        };
        Issue::Reste { motif: format!("{motif}.{rollback}"), fiche_seule: true }
    }

    /// Affichage, historique et message d'une annulation livre par livre.
    fn conclure(
        &self,
        biblio: &Biblio,
        lecteur: Option<&Lecteur>,
        issues: Vec<(&EntreeFiche, Issue)>,
    ) -> Result<(), ErreurAnnulation> {
        let (mut faits, mut perdus, mut restes) = (0, Vec::new(), Vec::new());
        let mut reste = DeltaFiches::default();
        let mut chaine = Vec::new();
        for (e, issue) in issues {
            let siens = self.deplacements.iter().filter(|d| d.concerne(e));
            match issue {
                Issue::Fait(r) => {
                    faits += 1;
                    publier(biblio, &r, lecteur, &siens.collect::<Vec<_>>(), e.portee == RestoreScope::Full);
                    let ecrite = r.comicrack.as_ref().and_then(|w| w.written.first()).map(|w| w.record.counter);
                    if let Some(avant) = e.compteur_avant {
                        chaine.push((e.avant.id.to_ascii_lowercase(), avant, ecrite.unwrap_or(e.compteur)));
                    }
                }
                Issue::Perdu => perdus.push(e.avant.caption()),
                Issue::Reste { motif, fiche_seule } => {
                    restes.push((e.avant.caption(), motif));
                    reste.entrees.push(e.clone());
                    if !fiche_seule {
                        reste.deplacements.extend(siens.cloned());
                    }
                }
            }
        }
        biblio.historique().rechainer(&chaine);
        if perdus.is_empty() && restes.is_empty() {
            return Ok(());
        }
        // Dossiers créés par l'action et encore là : au dernier livre remis de les retirer.
        let mut dossiers: Vec<PathBuf> =
            self.deplacements.iter().flat_map(|d| d.fichier.created_dirs.clone()).collect();
        dossiers.retain(|d| d.is_dir());
        dossiers.sort_by_key(|d| d.components().count());
        dossiers.dedup();
        if let Some(d) = reste.deplacements.first_mut() {
            d.fichier.created_dirs = dossiers;
        }
        let mut m = if faits > 0 {
            format!(
                "Annulation partielle : {} annulé{}.",
                libelle_livres("", faits).trim(),
                if faits > 1 { "s" } else { "" }
            )
        } else {
            "Rien n'a été annulé.".to_string()
        };
        if !perdus.is_empty() {
            m.push_str(&format!(" Modifiés entre-temps, laissés tels quels : {}.", citer(&perdus)));
        }
        if let Some((_, motif)) = restes.first() {
            let titres: Vec<String> = restes.iter().map(|r| r.0.clone()).collect();
            m.push_str(&format!(" Pas encore annulés, « Annuler » peut être relancé : {} ({motif}).", citer(&titres)));
        }
        biblio.historique().garder_reste((!reste.entrees.is_empty()).then_some(Inverse::Fiches(reste)));
        Err(ErreurAnnulation::Partielle(m))
    }
}

/// « A », « B », « C » et 4 autres.
fn citer(titres: &[String]) -> String {
    const MAX: usize = 5;
    let cites: Vec<String> = titres.iter().take(MAX).map(|t| format!("« {t} »")).collect();
    let suite = titres.len().saturating_sub(MAX);
    let autres = if suite > 0 { format!(" et {suite} autre(s)") } else { String::new() };
    format!("{}{autres}", cites.join(", "))
}

/// Remet des fiches dans la base de ComicRack ; le sort de chacune.
fn remettre_fiches<'a>(cfg: &DbConfig, entrees: &[&'a EntreeFiche]) -> Vec<(&'a EntreeFiche, Issue)> {
    let items: Vec<RestoreItem> = entrees.iter().map(|e| e.a_remettre(e.avant.clone())).collect();
    let r = match restore_books(EditTarget::ComicRack(cfg), &items) {
        Ok(r) => r,
        Err(m) => {
            let reste = || Issue::Reste { motif: m.to_string(), fiche_seule: false };
            return entrees.iter().map(|e| (*e, reste())).collect();
        }
    };
    entrees
        .iter()
        .map(|e| {
            let a = |l: &[String]| l.iter().any(|i| i.eq_ignore_ascii_case(&e.avant.id));
            let ecrite = r.written.iter().find(|b| b.id.eq_ignore_ascii_case(&e.avant.id));
            let issue = if ecrite.is_some() || a(&r.unchanged) {
                // Ce qui concerne ce livre seul.
                let comicrack = r.comicrack.as_ref().map(|w| WriteReport {
                    written: w.written.iter().filter(|x| x.id.eq_ignore_ascii_case(&e.avant.id)).cloned().collect(),
                    chemins: w
                        .chemins
                        .iter()
                        .filter(|(i, _)| i.eq_ignore_ascii_case(&e.avant.id))
                        .map(|(i, c)| (i.clone(), c.clone()))
                        .collect(),
                    ..Default::default()
                });
                Issue::Fait(Box::new(RestoreReport {
                    written: ecrite.cloned().into_iter().collect(),
                    comicrack,
                    ..Default::default()
                }))
            } else if a(&r.conflicts) || a(&r.missing) {
                Issue::Perdu
            } else {
                let motif = r.failed.iter().find(|(i, _)| i.eq_ignore_ascii_case(&e.avant.id)).map(|(_, m)| m.clone());
                Issue::Reste { motif: motif.unwrap_or_else(|| "pas essayé".into()), fiche_seule: false }
            };
            (*e, issue)
        })
        .collect()
}

/// Remet les déplacements `defaits` là où l'action les avait mis (échec de l'écriture des fiches).
/// Rend un complément de message (vide si tout est revenu).
fn refaire(defaits: &[&Deplacement], lot: &mut Lot) -> String {
    let mut pb = Vec::new();
    for d in defaits.iter().rev() {
        if let Err(e) = move_file(&d.fichier.from, &d.fichier.to) {
            lot.desaccord(&d.livre);
            pb.push(format!("{} : {e}", d.fichier.from.display()));
        }
    }
    if pb.is_empty() {
        String::new()
    } else {
        format!(" Fichiers non remis à leur place d'avant l'annulation : {}.", pb.join(" ; "))
    }
}

/// Affichage et surveillance après l'écriture des fiches restaurées.
fn publier(biblio: &Biblio, r: &RestoreReport, lecteur: Option<&Lecteur>, defaits: &[&Deplacement], couv: bool) {
    biblio.signaler_ecriture_autonome(r.written.iter().map(|b| b.id.clone()), r.store_counter);
    if let Some(w) = &r.comicrack {
        biblio.signaler_rapport_comicrack(w);
    }
    if let Some(l) = lecteur {
        for d in defaits {
            l.oublier_fichier(&d.fichier.to);
            l.oublier_fichier(&d.fichier.from);
        }
    }
    let ids = biblio.remplacer_fiches(&r.written, couv);
    biblio.historique().noter_livres(ids);
}

// ───────────────────────────── Lu / non lu ─────────────────────────────

impl DeltaLecture {
    /// Annule : refusé tant qu'un des livres est ouvert dans le lecteur (sa fermeture réécrirait la
    /// page), puis fiches (lecture d'avant) et avancement local.
    pub fn annuler(&self, biblio: &Biblio) -> Result<(), ErreurAnnulation> {
        let _garde = biblio.prendre_edition().map_err(ErreurAnnulation::Impossible)?;
        let lecteur = biblio.lecteur_branche();
        if let Some(l) = &lecteur {
            let ouverts = l.ids_ouverts();
            if self.fiches.entrees.iter().any(|e| ouverts.iter().any(|o| o.eq_ignore_ascii_case(&e.avant.id))) {
                return Err(ErreurAnnulation::Impossible("Un de ces livres est ouvert dans le lecteur.".into()));
            }
        }
        if let Err(e) = self.fiches.annuler_tenu(biblio) {
            if let Some(Inverse::Fiches(fiches)) = biblio.historique().prendre_reste() {
                let avancements = self.avancements.clone();
                biblio.historique().garder_reste(Some(Inverse::Lecture(DeltaLecture { fiches, avancements })));
            }
            return Err(e);
        }
        remettre_avancements(lecteur.as_ref(), &self.avancements);
        Ok(())
    }
}

fn remettre_avancements(lecteur: Option<&Lecteur>, avancements: &[AvancementLocal]) {
    let Some(l) = lecteur else { return };
    for a in avancements {
        // Avancement changé depuis (lecture) : on ne l'écrase pas.
        if l.avancement_de(&a.fichier) == a.apres {
            if let Err(e) = l.fixer_avancement(&a.fichier, a.avant) {
                eprintln!("avancement local non remis ({}) : {e}", a.fichier.display());
            }
        }
    }
}

/// « Marquer comme lu / non lu » sur la base commune du serveur.
#[derive(Debug, Clone)]
pub struct DeltaLectureCommune {
    pub lignes: Vec<crate::lecture_compte::DeltaLigne>,
    pub avancements: Vec<AvancementLocal>,
}

impl DeltaLectureCommune {
    /// Comme [`DeltaLecture::annuler`] ; la base commune n'est ni écrite ni interrogée.
    pub fn annuler(&self, biblio: &Biblio) -> Result<(), ErreurAnnulation> {
        let _garde = biblio.prendre_edition().map_err(ErreurAnnulation::Impossible)?;
        let lecteur = biblio.lecteur_branche();
        let ouverts = lecteur.as_ref().map(|l| l.ids_ouverts()).unwrap_or_default();
        if self.lignes.iter().any(|d| ouverts.iter().any(|o| o.eq_ignore_ascii_case(&d.id))) {
            return Err(ErreurAnnulation::Impossible("Un de ces livres est ouvert dans le lecteur.".into()));
        }
        biblio.annuler_lectures_communes(&self.lignes)?;
        remettre_avancements(lecteur.as_ref(), &self.avancements);
        Ok(())
    }
}

// ───────────────────────────── Retrait de la bibliothèque ─────────────────────────────

impl DeltaRetrait {
    pub fn raison_refus(&self, biblio: &Biblio) -> Option<String> {
        let cible = cible_de(biblio);
        match &cible {
            Cible::Store(_) => refus_ecriture_base(biblio, &cible).err(),
            Cible::LectureSeule(m) => Some(m.clone()),
            Cible::Comicrack(_) => Some("Le retrait ne s'annule que dans la bibliothèque de ComicRust.".into()),
        }
    }

    /// Réinsère les fiches (mêmes identifiants) si aucune n'est déjà revenue (même identifiant, ou
    /// même fichier par une analyse des dossiers) ; sinon conflit, rien n'est écrit.
    pub fn annuler(&self, biblio: &Biblio) -> Result<(), ErreurAnnulation> {
        let _garde = biblio.prendre_edition().map_err(ErreurAnnulation::Impossible)?;
        if let Some(m) = self.raison_refus(biblio) {
            return Err(ErreurAnnulation::Impossible(m));
        }
        let Cible::Store(cfg) = cible_de(biblio) else {
            return Err(ErreurAnnulation::Impossible("Retrait non annulable ici.".into()));
        };
        let ids: Vec<String> = self.fiches.iter().map(|b| b.id.clone()).collect();
        let mut st = Store::open_existing(&cfg)
            .map_err(|e| ErreurAnnulation::Impossible(format!("base ComicRust inaccessible : {e}")))?;
        let deja = st.get(&ids).map_err(|e| ErreurAnnulation::Impossible(format!("lecture de la base : {e}")))?;
        let revenu_par_fichier = self
            .fiches
            .iter()
            .find(|b| b.file.as_deref().is_some_and(|f| biblio.livre_par_chemin(std::path::Path::new(f)).is_some()));
        if let Some(b) = deja.first().or(revenu_par_fichier) {
            return Err(ErreurAnnulation::Conflit(format!(
                "« {} » est déjà revenu dans la bibliothèque (analyse des dossiers ?) : annulation impossible (l'action est retirée de l'historique).",
                b.caption()
            )));
        }
        let compteur = st
            .upsert(&self.fiches)
            .map_err(|e| ErreurAnnulation::Impossible(format!("fiches non réinsérées : {e}")))?;
        if biblio.suit_les_retraits() {
            if let Err(e) = st.oublier_retraits(self.fiches.iter().filter_map(|b| b.file.as_deref())) {
                eprintln!("fichiers retirés de la bibliothèque : liste non mise à jour : {e}");
            }
        }
        biblio.signaler_ecriture_autonome(ids.iter().cloned(), Some(compteur));
        let chaine: Vec<(String, i64, i64)> =
            self.compteurs_avant.iter().map(|(id, avant)| (id.clone(), *avant, compteur)).collect();
        biblio.historique().rechainer(&chaine);
        biblio.ajouter_fiches_memoire(&self.fiches);
        biblio.historique().noter_livres(ids);
        Ok(())
    }
}
