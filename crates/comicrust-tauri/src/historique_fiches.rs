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
//! - Les fichiers déplacés ([`Deplacement`]) sont remis par `files::undo_move` **en ordre inverse**,
//!   après contrôle que chaque fichier est toujours à sa nouvelle place et que l'ancienne est libre
//!   (`undo_move_blocker`). `undo_move` ne remplace jamais un fichier et ne supprime que ce que
//!   l'action a créé : la copie faite pour un déplacement entre volumes (une fois l'original
//!   recopié et vérifié) et les dossiers créés, **s'ils sont vides**.
//! - Les fiches sont écrites **après** les fichiers, en une seule écriture contrôlée
//!   (`comicrust_core::edit::restore_books`). Si cette écriture est refusée (conflit de dernière
//!   minute, base injoignable), les fichiers sont remis où l'action les avait mis.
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
use crate::edition::{cible_de, refus_ecriture_base, Cible};
use crate::historique::{ErreurAnnulation, Inverse};
use crate::lecteur::Lecteur;
use comicrust_core::edit::files::{move_file, undo_move, undo_move_blocker, MovedFile};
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
    /// restaurés ([`NOTE_COMICINFO`]) ; les compteurs sont relus à la fin, car l'écriture des
    /// ComicInfo.xml et les renommages ont encore écrit les fiches.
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
            delta.deplacements.push(Deplacement { livre: m.book.id.clone(), fichier: m.moved.clone() });
            if !delta.entrees.iter().any(|e| e.avant.id.eq_ignore_ascii_case(&m.book.id)) {
                // Livre seulement renommé : on ne remet que l'emplacement du fichier.
                let mut avant = m.book.clone();
                avant.file =
                    Some(m.fichier_base.clone().unwrap_or_else(|| m.moved.from.to_string_lossy().into_owned()));
                delta.entrees.push(EntreeFiche::nouvelle(avant, 0, RestoreScope::Location, false, pre));
            }
        }
        if delta.entrees.is_empty() {
            return;
        }
        if !self.actualiser_compteurs(&mut delta) {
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
        // 3. Fichiers remis, en ordre inverse.
        let lecteur = biblio.lecteur_branche();
        let mut defaits: Vec<&Deplacement> = Vec::new();
        let mut echecs: Vec<(&Deplacement, String)> = Vec::new();
        for d in self.deplacements.iter().rev() {
            let _libere = lecteur.as_ref().map(|l| l.liberer(std::slice::from_ref(&d.fichier.to)));
            match undo_move(&d.fichier) {
                Ok(()) => defaits.push(d),
                Err(e) => echecs.push((d, e.to_string())),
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
            items.push(RestoreItem {
                book: avant,
                counter: e.compteur,
                scope: e.portee,
                mark_info_dirty: e.info_ecrit && e.portee == RestoreScope::Full,
            });
        }
        let rapport = {
            let ecrire = |cible: EditTarget<'_>| restore_books(cible, &items);
            match &cible {
                Cible::Store(cfg) => Store::open_existing(cfg).and_then(|mut st| ecrire(EditTarget::Store(&mut st))),
                Cible::Comicrack(cfg) => ecrire(EditTarget::ComicRack(cfg)),
                Cible::LectureSeule(m) => return Err(ErreurAnnulation::Impossible(m.clone())),
            }
        };
        let rapport = match rapport {
            Ok(r) => r,
            Err(e) => {
                let rollback = refaire(&defaits);
                return Err(ErreurAnnulation::Impossible(format!(
                    "base inaccessible, rien n'a été annulé : {e}{rollback}"
                )));
            }
        };
        if !rapport.missing.is_empty() || !rapport.conflicts.is_empty() {
            // Modification de dernière minute : fichiers remis là où l'action les avait mis.
            let rollback = refaire(&defaits);
            return Err(ErreurAnnulation::Conflit(format!(
                "Un livre a été modifié pendant l'annulation : annulation impossible (l'action est retirée de l'historique).{rollback}"
            )));
        }
        // 5. Affichage et surveillance.
        publier(biblio, &rapport, lecteur.as_ref(), &defaits, items.iter().any(|i| i.scope == RestoreScope::Full));
        // Les actions précédentes sur ces livres doivent retrouver le nouveau compteur des lignes.
        let nouveaux: HashMap<String, i64> = match (&rapport.comicrack, rapport.store_counter) {
            (Some(w), _) => w.written.iter().map(|x| (x.id.to_ascii_lowercase(), x.record.counter)).collect(),
            (None, Some(c)) => rapport.written.iter().map(|b| (b.id.to_ascii_lowercase(), c)).collect(),
            _ => HashMap::new(),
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

/// Remet les déplacements `defaits` là où l'action les avait mis (échec de l'écriture des fiches).
/// Rend un complément de message (vide si tout est revenu).
fn refaire(defaits: &[&Deplacement]) -> String {
    let mut pb = Vec::new();
    for d in defaits.iter().rev() {
        if let Err(e) = move_file(&d.fichier.from, &d.fichier.to) {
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
        self.fiches.annuler_tenu(biblio)?;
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
        biblio.signaler_ecriture_autonome(ids.iter().cloned(), Some(compteur));
        let chaine: Vec<(String, i64, i64)> =
            self.compteurs_avant.iter().map(|(id, avant)| (id.clone(), *avant, compteur)).collect();
        biblio.historique().rechainer(&chaine);
        biblio.ajouter_fiches_memoire(&self.fiches);
        biblio.historique().noter_livres(ids);
        Ok(())
    }
}
