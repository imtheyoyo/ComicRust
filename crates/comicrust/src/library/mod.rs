//! Bibliothèque : livres de la base MySQL de ComicRack, chargés en arrière-plan puis
//! tenus à jour (voir `watch`), filtrés, triés et regroupés pour la vue Bibliothèque.

pub mod comicrack_write;
pub mod covers;
pub mod files;
pub mod info_form;
pub mod keynav;
pub mod lists_ops;
pub mod missing;
pub mod mouse;
pub mod scan;
pub mod sorting;
pub mod watch;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

use comicrust_core::comic_lists::{ComicList, Members};
use comicrust_core::db::{Applied, ComicDatabase, DbConfig, LoadProgress};
use comicrust_core::library::LibraryBook;
use comicrust_core::store::{Store, StoreConfig};
use eframe::egui;

pub use sorting::{GroupKey, SortKey};

pub enum Status {
    /// Aucune base configurée.
    NotConfigured,
    Loading {
        rx: Receiver<Result<ComicDatabase, String>>,
        progress: Arc<LoadProgress>,
        what: String,
    },
    Loaded(Arc<ComicDatabase>),
    Failed(String),
}

/// D'où vient la bibliothèque affichée.
#[derive(Debug, Clone, PartialEq)]
pub enum LibrarySource {
    /// Base MySQL de ComicRack (lecture seule, ou écriture ciblée si
    /// `Settings::comicrack_write`, voir `comicrack_write`).
    ComicRackMySql(DbConfig),
    /// Bibliothèque `ComicDb.xml` de ComicRack (lecture seule, relue quand elle change).
    ComicRackXml(PathBuf),
    /// Base propre à ComicRust (mode autonome).
    Standalone(StoreConfig),
}

impl LibrarySource {
    pub fn describe(&self) -> String {
        match self {
            LibrarySource::ComicRackMySql(c) => format!("base ComicRack {}", c.describe()),
            // Livres en lecture seule (ComicRack réécrit ce fichier lui-même) ; les listes
            // suivent l'option d'écriture (`lists_target`).
            LibrarySource::ComicRackXml(p) => format!("ComicRack {} (livres en lecture seule)", p.display()),
            LibrarySource::Standalone(c) => format!("base ComicRust {}", c.describe()),
        }
    }

    /// Lit toute la bibliothèque (dans un fil d'arrière-plan).
    pub fn load(&self, progress: Option<&LoadProgress>) -> Result<ComicDatabase, String> {
        let no_password = match self {
            LibrarySource::ComicRackMySql(c) | LibrarySource::Standalone(StoreConfig::MySql(c)) => {
                c.password.is_empty()
            }
            _ => false,
        };
        self.load_inner(progress).map_err(|e| {
            if no_password {
                format!(
                    "{e}\n\nAucun mot de passe enregistré pour cette base (ComicRust copié sur un autre PC ou \
                     ouvert par un autre compte Windows) : le saisir à nouveau dans l'assistant de configuration (⚙)."
                )
            } else {
                e
            }
        })
    }

    fn load_inner(&self, progress: Option<&LoadProgress>) -> Result<ComicDatabase, String> {
        match self {
            LibrarySource::ComicRackMySql(c) => ComicDatabase::load(c, progress).map_err(|e| e.to_string()),
            LibrarySource::ComicRackXml(p) => load_comicdb_xml(p),
            LibrarySource::Standalone(c) => {
                Store::open_existing(c).and_then(|mut s| s.load(progress)).map_err(|e| e.to_string())
            }
        }
    }
}

/// Livres d'un `ComicDb.xml` de ComicRack (bibliothèque sans MySQL).
pub fn load_comicdb_xml(path: &std::path::Path) -> Result<ComicDatabase, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{} : {e}", path.display()))?;
    let lib = comicrust_core::Library::from_xml(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("{} illisible : {e}", path.display()))?;
    Ok(ComicDatabase::from_books(lib.books.book))
}

/// Ligne de la vue : titre de groupe ou rangée de couvertures.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Header {
        title: String,
        count: usize,
    },
    Covers(Vec<usize>),
    /// Piles (une par série) quand la vue est empilée.
    Stacks(Vec<Stack>),
}

/// Pile de livres d'une même série (vue « Empiler par série »).
#[derive(Debug, Clone, PartialEq)]
pub struct Stack {
    /// Nom de la série (« (sans série) » si vide).
    pub series: String,
    /// Livres de la série, dans l'ordre de la vue ; le premier sert de couverture.
    pub books: Vec<usize>,
}

/// Contenu calculé de toutes les listes, pour un état donné de la base et des listes.
pub struct Resolved {
    pub key: (u64, u64, chrono::NaiveDate),
    pub members: HashMap<String, Members>,
    /// Nombre de livres présents dans la base (`None` : liste non calculable).
    pub counts: HashMap<String, Option<usize>>,
}

fn compute_resolved(key: (u64, u64, chrono::NaiveDate), lists: &[ComicList], db: &ComicDatabase) -> Resolved {
    let members = comicrust_core::comic_lists::resolve_all(lists, db);
    let counts = members
        .iter()
        .map(|(id, m)| {
            let n = match m {
                Members::All => Some(db.len()),
                Members::Ids(ids) => Some(ids.iter().filter(|i| db.index_of(i).is_some()).count()),
                Members::Unknown(_) => None,
            };
            (id.clone(), n)
        })
        .collect();
    Resolved { key, members, counts }
}

/// Listes de ComicRack (`ComicDb.xml`).
#[derive(Default)]
pub struct Lists {
    pub path: Option<PathBuf>,
    pub items: Vec<ComicList>,
    pub error: Option<String>,
    /// Augmente à chaque relecture de `ComicDb.xml`.
    version: u64,
    /// Dernier calcul terminé (éventuellement un peu ancien pendant qu'un autre tourne).
    resolved: Option<Arc<Resolved>>,
    /// Calcul en cours dans un fil.
    pending: Option<((u64, u64, chrono::NaiveDate), Receiver<Resolved>)>,
}

impl Lists {
    pub fn set(&mut self, path: Option<PathBuf>, result: Result<Vec<ComicList>, String>) {
        self.path = path;
        match result {
            Ok(items) => {
                self.items = items;
                self.error = None;
            }
            Err(e) => {
                self.items.clear();
                self.error = Some(e);
            }
        }
        self.version += 1;
    }

    pub fn count(&self, id: &str) -> Option<usize> {
        self.resolved.as_ref()?.counts.get(id).copied().flatten()
    }

    /// Calcul en cours (affiché par un petit indicateur).
    pub fn computing(&self) -> bool {
        self.pending.is_some()
    }
}

/// Ce dont dépend la vue : recherche, options, liste, version de la base et des listes,
/// pile ouverte.
type ViewKey = (String, ViewOptions, Option<String>, u64, Option<String>, bool);

/// Options d'affichage qui déterminent la vue (cache invalidé quand elles changent).
#[derive(Debug, Clone, PartialEq)]
pub struct ViewOptions {
    pub sort: SortKey,
    pub descending: bool,
    pub group: GroupKey,
}

pub struct LibraryState {
    pub status: Status,
    pub search: String,
    /// Liste ComicRack affichée (`None` : toute la bibliothèque).
    pub selected_list: Option<String>,
    /// Livre sélectionné (panneau de détails).
    pub selected_book: Option<String>,
    /// Sélection multiple (Ctrl+clic, Maj+clic) : comptée seulement si elle contient
    /// `selected_book` (sinon la sélection est `selected_book` seul).
    pub selected_books: std::collections::HashSet<String>,
    /// Pile ouverte (série) dans la vue empilée.
    pub open_stack: Option<String>,
    /// Pile sélectionnée (un clic) dans la vue empilée.
    pub selected_stack: Option<String>,
    pub lists: Lists,
    /// Dernière actualisation automatique (bilan affiché dans la barre d'état).
    pub last_refresh: Option<Applied>,
    /// Erreur de la surveillance (base injoignable…), effacée au retour.
    pub watch_error: Option<String>,
    /// Augmente à chaque modification de la base (invalide le cache de la vue).
    generation: u64,
    view: Vec<usize>,
    /// Rang de chaque livre dans la liste affichée (ordre de lecture).
    positions: HashMap<usize, usize>,
    view_key: Option<ViewKey>,
    pub last_loaded_from: Option<String>,
    pub watcher: Option<watch::WatchHandle>,
    /// Bibliothèque chargée (pour la surveillance).
    pub source: Option<LibrarySource>,
    /// Analyse des dossiers de BD en cours (mode autonome).
    pub scan: Option<scan::ScanJob>,
    /// Sélection à la souris en cours (rectangle, balayage du tableau).
    pub gesture: Gesture,
    /// Curseur du clavier (livre atteint par les flèches ; `None` : le livre sélectionné).
    /// Différent de `selected_book` après Maj+flèche (l'ancre reste `selected_book`) ou
    /// Ctrl+flèche (seul le curseur bouge).
    pub cursor: Option<String>,
    /// Titre de la dernière série cliquée sans Maj (repère de Maj+clic sur une série).
    pub group_anchor: Option<String>,
    /// Navigation au clavier : panneau actif, défilement, arbre des listes.
    pub nav: keynav::NavState,
    /// Livres manquants : vérification, résultats, opérations sur les fiches.
    pub missing: missing::MissingState,
    /// Filtre « Livres manquants » : seuls les livres manquants de la bibliothèque.
    pub missing_only: bool,
}

/// Sélection à la souris en cours.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Gesture {
    #[default]
    None,
    /// Rectangle de sélection (vue des couvertures) : point de départ en coordonnées du
    /// contenu ; `base` : sélection gardée (Ctrl), à laquelle s'ajoutent les livres touchés.
    Marquee { start: egui::Pos2, base: std::collections::HashSet<String> },
    /// Balayage des lignes du tableau depuis la ligne `anchor` (rang dans la vue).
    Sweep { anchor: usize, base: std::collections::HashSet<String> },
}

impl Default for LibraryState {
    fn default() -> Self {
        Self {
            status: Status::NotConfigured,
            search: String::new(),
            selected_list: None,
            selected_book: None,
            selected_books: Default::default(),
            open_stack: None,
            selected_stack: None,
            lists: Lists::default(),
            last_refresh: None,
            watch_error: None,
            generation: 0,
            view: Vec::new(),
            positions: HashMap::new(),
            view_key: None,
            last_loaded_from: None,
            watcher: None,
            source: None,
            scan: None,
            gesture: Gesture::None,
            cursor: None,
            group_anchor: None,
            nav: Default::default(),
            missing: Default::default(),
            missing_only: false,
        }
    }
}

impl LibraryState {
    /// Lance le chargement de la bibliothèque dans un fil.
    pub fn start_loading(&mut self, source: LibrarySource, ctx: &egui::Context) {
        // Une analyse en cours concerne l'ancienne bibliothèque : arrêtée et oubliée.
        if let Some(job) = self.scan.take() {
            job.stop();
        }
        let (tx, rx) = mpsc::channel();
        let progress = Arc::new(LoadProgress::default());
        let p = progress.clone();
        let ctx = ctx.clone();
        let what = source.describe();
        let src = source.clone();
        std::thread::Builder::new()
            .name("comicrust-db".into())
            .spawn(move || {
                let _ = tx.send(src.load(Some(&p)));
                ctx.request_repaint();
            })
            .expect("fil de chargement de la base");
        self.status = Status::Loading { rx, progress, what: what.clone() };
        // Vérification des fichiers de l'ancienne bibliothèque : abandonnée.
        if let Some(job) = self.missing.check.take() {
            job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.missing = Default::default();
        self.missing_only = false;
        self.forget_view();
        self.source = Some(source);
        self.watcher = None;
        self.last_loaded_from = Some(what);
        self.view_key = None;
    }

    /// Remplace toute la base (ComicDb.xml relu après une modification par ComicRack).
    pub fn replace(&mut self, db: ComicDatabase) {
        if matches!(self.status, Status::Loaded(_)) {
            self.status = Status::Loaded(Arc::new(db));
            self.reapply_missing();
            self.generation += 1;
            // Même bibliothèque relue : la sélection est gardée, seuls les rangs sont oubliés.
            self.view.clear();
            self.positions.clear();
            self.view_key = None;
        }
    }

    /// Vue calculée sur une autre base : les rangs de livres n'y ont plus de sens.
    fn forget_view(&mut self) {
        self.view.clear();
        self.positions.clear();
        self.view_key = None;
        self.selected_book = None;
        self.open_stack = None;
        self.selected_stack = None;
        self.gesture = Gesture::None;
        self.cursor = None;
    }

    /// Mode autonome ?
    pub fn standalone(&self) -> Option<&StoreConfig> {
        match &self.source {
            Some(LibrarySource::Standalone(c)) => Some(c),
            _ => None,
        }
    }

    /// À appeler à chaque image : renvoie `true` quand la base vient d'arriver.
    pub fn poll(&mut self) -> bool {
        if let Status::Loading { rx, .. } = &self.status {
            if let Ok(res) = rx.try_recv() {
                self.status = match res {
                    Ok(db) => Status::Loaded(Arc::new(db)),
                    Err(e) => Status::Failed(e),
                };
                self.forget_view();
                return matches!(self.status, Status::Loaded(_));
            }
        }
        false
    }

    pub fn database(&self) -> Option<Arc<ComicDatabase>> {
        match &self.status {
            Status::Loaded(db) => Some(db.clone()),
            _ => None,
        }
    }

    /// Applique des modifications lues dans la base ComicRack.
    pub fn apply_changes(&mut self, ch: comicrust_core::db::Changes) -> Applied {
        let Status::Loaded(db) = &mut self.status else { return Applied::default() };
        let applied = Arc::make_mut(db).apply(ch);
        self.reapply_missing();
        self.generation += 1;
        self.last_refresh = Some(applied);
        applied
    }

    /// Fiches réécrites par ComicRust lui-même (base de ComicRust : modifications des
    /// scripts), relues après écriture ; `rows` : compteurs des lignes écrites.
    pub fn update_books(&mut self, books: Vec<LibraryBook>, rows: Vec<(String, i64)>) {
        let Status::Loaded(db) = &mut self.status else { return };
        if books.is_empty() {
            return;
        }
        let db = Arc::make_mut(db);
        let counters = db.counters;
        db.apply(comicrust_core::db::Changes { updated: books, rows, counters, present: None });
        self.reapply_missing();
        self.generation += 1;
        self.view_key = None;
    }

    /// Reporte les livres écrits par ComicRust dans la base MySQL de ComicRack (fiches
    /// relues après l'écriture). Renvoie le nombre de livres remplacés.
    pub fn apply_written(&mut self, report: &comicrust_core::db::WriteReport) -> usize {
        let Status::Loaded(db) = &mut self.status else { return 0 };
        if report.written.is_empty() {
            return 0;
        }
        let n = Arc::make_mut(db).apply_written(report);
        self.reapply_missing();
        self.generation += 1;
        self.view_key = None;
        n
    }

    /// Livres dont ComicRust a écrit les infos dans le fichier : ils ne sont plus « à mettre
    /// à jour » tant que leur fiche n'a pas changé dans ComicRack (sinon l'entrée est
    /// oubliée). Renvoie `true` si un livre a changé d'état.
    pub fn apply_info_written(&mut self, written: &mut HashMap<String, i64>) -> bool {
        let Status::Loaded(db) = &mut self.status else { return false };
        // ComicDb.xml (pas de compteurs) : l'entrée reste jusqu'à ce que ComicRack réécrive la fiche.
        if !db.rows.is_empty() {
            written.retain(|id, counter| db.rows.get(id) == Some(counter));
        }
        let to_clear: Vec<String> = written
            .keys()
            .filter(|id| db.get(id).is_some_and(|b| b.comic_info_is_dirty == Some(true)))
            .cloned()
            .collect();
        if to_clear.is_empty() {
            return false;
        }
        let db = Arc::make_mut(db);
        for id in &to_clear {
            if let Some(b) = db.get_mut(id) {
                b.comic_info_is_dirty = Some(false);
            }
        }
        self.generation += 1;
        self.view_key = None;
        true
    }

    /// Nombre de séries (piles) parmi les livres affichés.
    pub fn stacks_shown(&self) -> usize {
        let Some(db) = self.database() else { return 0 };
        // `view` peut dater d'une autre base (changement de bibliothèque) : rangs vérifiés.
        self.view
            .iter()
            .filter_map(|&i| db.books.get(i))
            .map(|b| GroupKey::Series.label(b))
            .collect::<std::collections::HashSet<_>>()
            .len()
    }

    /// Clic sur un livre : seul (clic), ajouté ou retiré (Ctrl), ou plage depuis le livre
    /// sélectionné jusqu'à lui dans l'ordre de la vue (Maj).
    pub fn click_book(&mut self, id: &str, ctrl: bool, shift: bool) {
        let id = id.to_string();
        self.cursor = Some(id.clone());
        if shift {
            if let (Some(anchor), Some(db)) = (self.selected_book.clone(), self.database()) {
                let pos = |x: &str| self.view.iter().position(|&i| db.books.get(i).is_some_and(|b| b.id == x));
                if let (Some(a), Some(b)) = (pos(&anchor), pos(&id)) {
                    let (lo, hi) = (a.min(b), a.max(b));
                    self.selected_books = self.view[lo..=hi].iter().map(|&i| db.books[i].id.clone()).collect();
                    // L'ancre reste le livre de départ (Maj+clic suivant depuis lui).
                    return;
                }
            }
        }
        if ctrl {
            if let Some(cur) = self.selected_book.clone() {
                if !self.selected_books.contains(&cur) {
                    self.selected_books = [cur].into();
                }
            }
            if self.selected_books.remove(&id) {
                if self.selected_book.as_deref() == Some(id.as_str()) {
                    let set = &self.selected_books;
                    self.selected_book = self.database().and_then(|db| {
                        self.view
                            .iter()
                            .filter_map(|&i| db.books.get(i))
                            .find(|b| set.contains(&b.id))
                            .map(|b| b.id.clone())
                    });
                }
            } else {
                self.selected_books.insert(id.clone());
                self.selected_book = Some(id);
            }
            return;
        }
        self.selected_books = [id.clone()].into();
        self.selected_book = Some(id);
    }

    /// Sélection à la souris : `base` plus les livres de rangs `indices` dans la vue. Le livre
    /// courant (fiche, point de départ de Maj+clic) est gardé s'il reste sélectionné, sinon
    /// c'est le premier de la vue.
    pub fn select_view_indices(&mut self, indices: impl IntoIterator<Item = usize>, base: &HashSet<String>) {
        let Some(db) = self.database() else { return };
        let mut set = base.clone();
        set.extend(
            indices.into_iter().filter_map(|k| self.view.get(k)).filter_map(|&i| db.books.get(i)).map(|b| b.id.clone()),
        );
        self.cursor = None;
        let keep = self.selected_book.as_ref().is_some_and(|b| set.contains(b));
        if !keep {
            self.selected_book =
                self.view.iter().filter_map(|&i| db.books.get(i)).find(|b| set.contains(&b.id)).map(|b| b.id.clone());
            if self.selected_book.is_none() {
                // Livres de `base` hors de la vue (recherche) : n'importe lequel.
                self.selected_book = set.iter().next().cloned();
            }
        }
        self.selected_books = set;
    }

    /// Clic sur la série `gi` de `groups` (titre, livres ; dans l'ordre de la vue) : Maj =
    /// toutes les séries entre la dernière cliquée et celle-ci (ajoutées à la sélection avec
    /// Ctrl) ; sinon [`Self::select_group`].
    pub fn click_group(&mut self, groups: &[(String, Vec<String>)], gi: usize, ctrl: bool, shift: bool) {
        let Some((title, ids)) = groups.get(gi) else { return };
        let anchor = self.group_anchor.as_ref().and_then(|a| groups.iter().position(|(t, _)| t == a));
        match (shift, anchor) {
            (true, Some(a)) => {
                let range: Vec<String> = groups[a.min(gi)..=a.max(gi)].iter().flat_map(|g| g.1.clone()).collect();
                if ctrl {
                    let mut set = self.selection_set();
                    set.extend(range.iter().cloned());
                    let keep: Vec<String> = set.into_iter().collect();
                    self.select_group(&keep, false);
                    // Livre courant : le premier de la série cliquée.
                    self.selected_book = ids.first().cloned().or(self.selected_book.take());
                } else {
                    self.select_group(&range, false);
                }
            }
            _ => {
                self.select_group(ids, ctrl);
                self.group_anchor = Some(title.clone());
            }
        }
    }

    /// Clic sur une série (titre de groupe, pile) : tous ses livres sélectionnés ; avec Ctrl,
    /// ajoutés à la sélection, ou retirés s'ils y étaient déjà tous (v0.10.2).
    pub fn select_group(&mut self, ids: &[String], ctrl: bool) {
        if ids.is_empty() {
            return;
        }
        let mut set: HashSet<String> = if ctrl { self.selection_set() } else { HashSet::new() };
        if ctrl && ids.iter().all(|id| set.contains(id)) {
            for id in ids {
                set.remove(id);
            }
            if set.is_empty() {
                self.clear_selection();
                return;
            }
        } else {
            set.extend(ids.iter().cloned());
        }
        self.cursor = None;
        if !self.selected_book.as_ref().is_some_and(|b| set.contains(b)) {
            self.selected_book = ids.iter().find(|b| set.contains(*b)).or_else(|| set.iter().next()).cloned();
        }
        self.selected_books = set;
    }

    /// Tous les livres `ids` sont-ils sélectionnés ?
    pub fn group_selected(&self, ids: &[String]) -> bool {
        !ids.is_empty() && ids.iter().all(|id| self.is_selected(id))
    }

    /// Ctrl+A : tous les livres affichés.
    pub fn select_all(&mut self) {
        let all = 0..self.view.len();
        self.select_view_indices(all, &HashSet::new());
    }

    /// Échap, clic dans le vide : plus aucun livre sélectionné.
    pub fn clear_selection(&mut self) {
        self.selected_book = None;
        self.selected_books.clear();
        self.cursor = None;
    }

    /// Rang d'un livre dans la vue.
    pub fn view_index(&self, id: &str) -> Option<usize> {
        let db = self.database()?;
        self.view.iter().position(|&i| db.books.get(i).is_some_and(|b| b.id == id))
    }

    /// Identifiant du livre de rang `k` dans la vue.
    pub fn view_id(&self, k: usize) -> Option<String> {
        let db = self.database()?;
        self.view.get(k).and_then(|&i| db.books.get(i)).map(|b| b.id.clone())
    }

    /// Livre du curseur du clavier : le curseur s'il est affiché, sinon le livre sélectionné.
    pub fn cursor_id(&self) -> Option<String> {
        self.cursor.clone().filter(|c| self.view_index(c).is_some()).or_else(|| self.selected_book.clone())
    }

    /// Rang du curseur du clavier dans la vue.
    pub fn cursor_index(&self) -> Option<usize> {
        self.view_index(&self.cursor_id()?)
    }

    /// Flèches : le livre de rang `k` est atteint (`mode` : effet des modificateurs).
    pub fn key_select(&mut self, k: usize, mode: keynav::SelectMode) {
        let Some(id) = self.view_id(k) else { return };
        match mode {
            keynav::SelectMode::Replace => self.click_book(&id, false, false),
            keynav::SelectMode::MoveOnly => self.cursor = Some(id),
            keynav::SelectMode::Extend => {
                let anchor = self.selected_book.as_deref().and_then(|a| self.view_index(a));
                match anchor {
                    Some(a) => {
                        let ids: HashSet<String> = keynav::extend_range(a, k).filter_map(|i| self.view_id(i)).collect();
                        self.selected_books = ids;
                        self.cursor = Some(id);
                    }
                    None => self.click_book(&id, false, false),
                }
            }
        }
        self.nav.scroll_to_cursor = true;
    }

    /// Espace : ajoute ou retire le livre du curseur de la sélection (comme Ctrl+clic).
    pub fn toggle_cursor(&mut self) {
        if let Some(id) = self.cursor_id() {
            self.click_book(&id, true, false);
        }
    }

    /// Identifiants des livres affichés, dans l'ordre de la vue.
    pub fn view_ids(&self) -> Vec<String> {
        let Some(db) = self.database() else { return Vec::new() };
        self.view.iter().filter_map(|&i| db.books.get(i)).map(|b| b.id.clone()).collect()
    }

    /// Sélection courante sous forme d'ensemble (base d'une sélection à la souris avec Ctrl).
    pub fn selection_set(&self) -> HashSet<String> {
        self.selection().into_iter().collect()
    }

    /// Le livre fait-il partie de la sélection ?
    pub fn is_selected(&self, id: &str) -> bool {
        match &self.selected_book {
            None => false,
            Some(b) if self.selected_books.contains(b) => self.selected_books.contains(id),
            Some(b) => b == id,
        }
    }

    /// Livres sélectionnés, dans l'ordre de la vue.
    pub fn selection(&self) -> Vec<String> {
        let Some(db) = self.database() else { return Vec::new() };
        let v: Vec<String> = self
            .view
            .iter()
            .filter_map(|&i| db.books.get(i))
            .filter(|b| self.is_selected(&b.id))
            .map(|b| b.id.clone())
            .collect();
        if v.is_empty() {
            self.selected_book.iter().cloned().collect()
        } else {
            v
        }
    }

    /// Livres sélectionnés **et affichés**, dans l'ordre de la vue, sans repli sur
    /// `selected_book` : pour les actions destructives (retrait de la bibliothèque, d'une
    /// liste), qui ne doivent jamais viser un livre masqué (recherche, filtre, autre liste).
    pub fn visible_selection(&self) -> Vec<String> {
        let Some(db) = self.database() else { return Vec::new() };
        self.view
            .iter()
            .filter_map(|&i| db.books.get(i))
            .filter(|b| self.is_selected(&b.id))
            .map(|b| b.id.clone())
            .collect()
    }

    /// Nombre de livres affichés lors du dernier calcul de la vue.
    pub fn shown(&self) -> usize {
        self.view.len()
    }

    /// Recalcule le contenu des listes dans un fil quand la base, les listes ou le jour
    /// (listes « des N derniers jours ») ont changé ; récupère le résultat terminé.
    pub fn poll_lists(&mut self, ctx: &egui::Context) {
        let Some(db) = self.database() else { return };
        let key = (self.generation, self.lists.version, chrono::Local::now().date_naive());
        if let Some((k, rx)) = &self.lists.pending {
            match rx.try_recv() {
                Ok(r) => {
                    let done = *k;
                    self.lists.resolved = Some(Arc::new(r));
                    self.lists.pending = None;
                    if done == key {
                        self.view_key = None; // la liste affichée a pu changer
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => self.lists.pending = None,
            }
        }
        if self.lists.resolved.as_ref().is_some_and(|r| r.key == key) || self.lists.pending.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let items = self.lists.items.clone();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("comicrust-listes".into())
            .spawn(move || {
                let _ = tx.send(compute_resolved(key, &items, &db));
                ctx.request_repaint();
            })
            .expect("fil de calcul des listes");
        self.lists.pending = Some((key, rx));
    }

    /// Contenu de la liste affichée : celui du calcul en arrière-plan s'il est à jour,
    /// sinon calculé ici (une seule liste, rapide).
    fn selected_members(&self, db: &ComicDatabase) -> Members {
        let Some(list) = self.selected_list() else { return Members::All };
        let key = (self.generation, self.lists.version, chrono::Local::now().date_naive());
        if let Some(m) = self.lists.resolved.as_ref().filter(|r| r.key == key).and_then(|r| r.members.get(&list.id)) {
            return m.clone();
        }
        list.resolve(db, &self.lists.items)
    }

    /// Contenu d'une liste (pour l'affichage de son état).
    pub fn list_members(&self, id: &str) -> Option<Members> {
        let db = self.database()?;
        let list = ComicList::find(&self.lists.items, id)?;
        Some(match self.lists.resolved.as_ref().and_then(|r| r.members.get(&list.id)) {
            Some(m) => m.clone(),
            None => list.resolve(&db, &self.lists.items),
        })
    }

    pub fn selected_list(&self) -> Option<&ComicList> {
        let id = self.selected_list.as_deref()?;
        ComicList::find(&self.lists.items, id)
    }

    /// La liste affichée est-elle une liste de lecture (ordre significatif) ?
    pub fn reading_list_shown(&self) -> bool {
        self.selected_list().is_some_and(|l| matches!(l.kind, comicrust_core::comic_lists::ListKind::Ids(_)))
    }

    /// Rang d'un livre dans la liste ComicRack affichée.
    pub fn position(&self, index: usize) -> Option<usize> {
        self.positions.get(&index).copied()
    }

    /// Livres affichés (liste choisie, recherche, tri).
    pub fn view(&mut self, opts: &ViewOptions) -> &[usize] {
        let Some(db) = self.database() else {
            self.view.clear();
            return &self.view;
        };
        let key = (
            self.search.clone(),
            opts.clone(),
            self.selected_list.clone(),
            self.generation + self.lists.version,
            self.open_stack.clone(),
            self.missing_only,
        );
        if self.view_key.as_ref() == Some(&key) {
            return &self.view;
        }
        // Livres de la liste choisie, dans l'ordre de la liste.
        let members = self.selected_members(&db);
        let base: Vec<usize> = match members {
            Members::All => (0..db.books.len()).collect(),
            Members::Ids(ids) => ids.iter().filter_map(|id| db.index_of(id)).collect(),
            Members::Unknown(_) => Vec::new(),
        };
        self.positions = base.iter().enumerate().map(|(pos, &i)| (i, pos)).collect();
        let stack = self.open_stack.clone();
        let missing_only = self.missing_only;
        let candidates: Vec<usize> =
            base.into_iter().filter(|&i| !missing_only || missing::is_missing(&db.books[i])).collect();
        // Recherche rapide fidèle à ComicRack (critère « Toutes les propriétés »).
        let mut v = sorting::filter(&db.books, candidates, &self.search);
        v.retain(|&i| stack.as_ref().is_none_or(|s| GroupKey::Series.label(&db.books[i]) == *s));
        let positions = &self.positions;
        sorting::sort(&mut v, &db.books, opts, |i| positions.get(&i).copied());
        self.view = v;
        self.view_key = Some(key);
        &self.view
    }

    /// Découpe la vue en rangées de `columns` couvertures, avec un titre par groupe.
    /// Piles de la vue (une par série, dans l'ordre d'apparition).
    pub fn stacks(&mut self, opts: &ViewOptions) -> Vec<Stack> {
        let db = self.database();
        let view = self.view(opts).to_vec();
        let Some(db) = db else { return Vec::new() };
        let mut index: HashMap<String, usize> = HashMap::new();
        let mut out: Vec<Stack> = Vec::new();
        for i in view {
            let series = GroupKey::Series.label(&db.books[i]);
            match index.get(&series) {
                Some(&k) => out[k].books.push(i),
                None => {
                    index.insert(series.clone(), out.len());
                    out.push(Stack { series, books: vec![i] });
                }
            }
        }
        out
    }

    /// Rangées de la vue empilée : des piles, avec un titre par groupe (sauf groupe
    /// « Série », redondant avec les piles).
    pub fn stacked_rows(&mut self, opts: &ViewOptions, columns: usize) -> Vec<Row> {
        let columns = columns.max(1);
        let stacks = self.stacks(opts);
        let Some(db) = self.database() else { return Vec::new() };
        if matches!(opts.group, GroupKey::None | GroupKey::Series) {
            return stacks.chunks(columns).map(|c| Row::Stacks(c.to_vec())).collect();
        }
        let mut rows = Vec::new();
        let mut i = 0;
        while i < stacks.len() {
            let title = opts.group.label(&db.books[stacks[i].books[0]]);
            let start = i;
            while i < stacks.len() && opts.group.label(&db.books[stacks[i].books[0]]) == title {
                i += 1;
            }
            let items = &stacks[start..i];
            rows.push(Row::Header { title, count: items.iter().map(|s| s.books.len()).sum() });
            rows.extend(items.chunks(columns).map(|c| Row::Stacks(c.to_vec())));
        }
        rows
    }

    pub fn rows(&mut self, opts: &ViewOptions, columns: usize) -> Vec<Row> {
        let columns = columns.max(1);
        let db = self.database();
        let view = self.view(opts).to_vec();
        let Some(db) = db else { return Vec::new() };
        if opts.group == GroupKey::None {
            return view.chunks(columns).map(|c| Row::Covers(c.to_vec())).collect();
        }
        let mut rows = Vec::new();
        let mut i = 0;
        while i < view.len() {
            let title = opts.group.label(&db.books[view[i]]);
            let start = i;
            while i < view.len() && opts.group.label(&db.books[view[i]]) == title {
                i += 1;
            }
            let items = &view[start..i];
            rows.push(Row::Header { title, count: items.len() });
            rows.extend(items.chunks(columns).map(|c| Row::Covers(c.to_vec())));
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use comicrust_core::comic_lists::ListKind;
    use comicrust_core::library::LibraryBook;

    fn book(id: &str, series: &str, number: &str, writer: &str) -> LibraryBook {
        LibraryBook {
            id: id.into(),
            series: Some(series.into()),
            number: Some(number.into()),
            writer: Some(writer.into()),
            file: Some(format!("Z:\\{series} {number}.cbz")),
            ..Default::default()
        }
    }

    fn state() -> LibraryState {
        let db = ComicDatabase::from_books(vec![
            book("a", "Thalor", "10", "Jim Stelling"),
            book("b", "Thalor", "2", "Jim Stelling"),
            book("c", "COMET COLLECTION", "224", "Jason Arrow"),
            book("d", "Warrick", "1", "Jim Stelling"),
            book("e", "Thalor", "1", "Jim Stelling"),
        ]);
        LibraryState { status: Status::Loaded(Arc::new(db)), ..Default::default() }
    }

    #[test]
    fn switching_to_an_empty_library_forgets_the_old_view() {
        let mut s = state();
        let o = series();
        assert_eq!(s.view(&o).len(), 5);
        // Nouvelle bibliothèque vide (assistant → base MySQL neuve).
        let (tx, rx) = mpsc::channel();
        s.status = Status::Loading { rx, progress: Default::default(), what: String::new() };
        tx.send(Ok(ComicDatabase::default())).unwrap();
        assert!(s.poll());
        assert_eq!(s.stacks_shown(), 0, "pas de rang périmé");
        assert_eq!(s.shown(), 0);
        assert!(s.view(&o).is_empty());
        let mut s = state();
        s.view(&o);
        s.replace(ComicDatabase::default());
        assert_eq!(s.stacks_shown(), 0);
    }

    #[test]
    fn info_written_clears_dirty_flag_until_comicrack_changes_the_book() {
        let mut a = book("a", "Thalor", "1", "Jim Stelling");
        a.comic_info_is_dirty = Some(true);
        let mut db = ComicDatabase::from_books(vec![a, book("b", "Thalor", "2", "Jim Stelling")]);
        db.rows.insert("a".into(), 7);
        let mut s = LibraryState { status: Status::Loaded(Arc::new(db)), ..Default::default() };
        let mut written = HashMap::from([("a".to_string(), 7), ("b".to_string(), 3)]);
        assert!(s.apply_info_written(&mut written));
        assert_eq!(s.database().unwrap().get("a").unwrap().comic_info_is_dirty, Some(false));
        assert_eq!(written.len(), 1, "b : compteur inconnu, entrée oubliée");
        assert!(!s.apply_info_written(&mut written), "déjà fait");

        // ComicRack modifie la fiche (nouveau compteur, de nouveau « à mettre à jour »).
        let mut changed = book("a", "Thalor", "1", "Jim Stelling");
        changed.comic_info_is_dirty = Some(true);
        s.apply_changes(comicrust_core::db::Changes {
            updated: vec![changed],
            rows: vec![("a".into(), 8)],
            ..Default::default()
        });
        assert!(!s.apply_info_written(&mut written));
        assert!(written.is_empty());
        assert_eq!(s.database().unwrap().get("a").unwrap().comic_info_is_dirty, Some(true));
    }

    fn series() -> ViewOptions {
        ViewOptions { sort: SortKey::Series, descending: false, group: GroupKey::Series }
    }

    fn ids(s: &mut LibraryState, o: &ViewOptions) -> Vec<String> {
        let db = s.database().unwrap();
        s.view(o).iter().map(|&i| db.books[i].id.clone()).collect()
    }

    #[test]
    fn sorted_by_series_then_natural_number() {
        let mut s = state();
        assert_eq!(ids(&mut s, &series()), ["c", "e", "b", "a", "d"]);
        let desc = ViewOptions { descending: true, group: GroupKey::None, ..series() };
        assert_eq!(ids(&mut s, &desc), ["d", "a", "b", "e", "c"]);
    }

    #[test]
    fn search_all_words_in_one_field_case_insensitive() {
        let mut s = state();
        s.search = "THALOR".into();
        assert_eq!(s.view(&series()).len(), 3);
        s.search = "jim stelling".into();
        assert_eq!(s.view(&series()).len(), 4);
        // Comme ComicRack : tous les mots doivent être dans un même champ.
        s.search = "stelling THALOR".into();
        assert_eq!(s.view(&series()).len(), 0);
        s.search = "arrow".into();
        assert_eq!(s.view(&series()).len(), 1);
    }

    #[test]
    fn rows_with_group_headers() {
        let mut s = state();
        let rows = s.rows(&series(), 2);
        assert_eq!(rows[0], Row::Header { title: "COMET COLLECTION".into(), count: 1 });
        assert!(matches!(&rows[1], Row::Covers(v) if v.len() == 1));
        assert_eq!(rows[2], Row::Header { title: "Thalor".into(), count: 3 });
        assert!(matches!(&rows[3], Row::Covers(v) if v.len() == 2));
        assert!(matches!(&rows[4], Row::Covers(v) if v.len() == 1));
        let flat = ViewOptions { group: GroupKey::None, ..series() };
        assert_eq!(s.rows(&flat, 2).len(), 3);
        let by_writer = ViewOptions { group: GroupKey::Writer, ..series() };
        let rows = s.rows(&by_writer, 10);
        assert_eq!(rows[0], Row::Header { title: "Jason Arrow".into(), count: 1 });
        assert_eq!(rows[2], Row::Header { title: "Jim Stelling".into(), count: 4 });
    }

    #[test]
    fn reading_list_keeps_its_order() {
        let mut s = state();
        s.lists.items = vec![ComicList {
            id: "l".into(),
            name: "Ordre".into(),
            description: String::new(),
            kind: ListKind::Ids(vec!["d".into(), "zzz".into(), "a".into(), "c".into()]),
            comicrack_count: 0,
        }];
        s.selected_list = Some("l".into());
        let o = ViewOptions { sort: SortKey::Position, descending: false, group: GroupKey::None };
        assert_eq!(ids(&mut s, &o), ["d", "a", "c"], "identifiant absent de la base ignoré");
        let db = s.database().unwrap();
        assert_eq!(s.position(db.index_of("c").unwrap()), Some(2));
    }

    #[test]
    fn multiple_selection() {
        let mut s = state();
        assert_eq!(ids(&mut s, &series()), ["c", "e", "b", "a", "d"]);
        s.click_book("e", false, false);
        assert_eq!(s.selection(), ["e"]);
        s.click_book("a", false, true);
        assert_eq!(s.selection(), ["e", "b", "a"], "Maj : plage dans l'ordre de la vue");
        s.click_book("b", true, false);
        assert_eq!(s.selection(), ["e", "a"], "Ctrl : retiré");
        s.click_book("c", true, false);
        assert_eq!(s.selection(), ["c", "e", "a"]);
        assert!(s.is_selected("c") && !s.is_selected("d"));
        s.click_book("c", true, false);
        assert_eq!(s.selected_book.as_deref(), Some("e"), "livre courant retiré : le suivant sélectionné");
        // Autre code qui change le livre courant (Échap, fiche) : sélection simple.
        s.selected_book = Some("d".into());
        assert_eq!(s.selection(), ["d"]);
        s.selected_book = None;
        assert!(s.selection().is_empty() && !s.is_selected("e"));
    }

    #[test]
    fn mouse_selection() {
        let mut s = state();
        assert_eq!(ids(&mut s, &series()), ["c", "e", "b", "a", "d"]);
        assert_eq!(s.view_ids(), ["c", "e", "b", "a", "d"]);
        // Rectangle (ou balayage) sur les rangs 1 à 3.
        s.select_view_indices(1..=3, &HashSet::new());
        assert_eq!(s.selection(), ["e", "b", "a"]);
        assert_eq!(s.selected_book.as_deref(), Some("e"), "fiche : premier livre touché");
        // Le rectangle rétrécit : le livre courant reste s'il est encore dedans.
        s.selected_book = Some("b".into());
        s.select_view_indices(2..=3, &HashSet::new());
        assert_eq!((s.selection(), s.selected_book.as_deref()), (vec!["b".to_string(), "a".into()], Some("b")));
        // Avec Ctrl : ajouté à la sélection de départ.
        let base = s.selection_set();
        s.select_view_indices([0], &base);
        assert_eq!(s.selection(), ["c", "b", "a"]);
        // Rien touché, sans Ctrl : plus de sélection.
        s.select_view_indices(std::iter::empty(), &HashSet::new());
        assert!(s.selection().is_empty() && s.selected_book.is_none());
        // Rangs hors de la vue ignorés.
        s.select_view_indices([4, 99], &HashSet::new());
        assert_eq!(s.selection(), ["d"]);
        s.select_all();
        assert_eq!(s.selection(), ["c", "e", "b", "a", "d"]);
        assert_eq!(s.selected_book.as_deref(), Some("d"), "Ctrl+A garde le livre courant");
        s.clear_selection();
        assert!(s.selection().is_empty() && s.selected_books.is_empty());
    }

    /// Clic sur une série : tous ses livres ; Ctrl : ajoutés, puis retirés au 2e clic.
    #[test]
    fn group_selection() {
        let mut s = state();
        assert_eq!(ids(&mut s, &series()), ["c", "e", "b", "a", "d"]);
        let g1 = vec!["e".to_string(), "b".into()];
        let g2 = vec!["d".to_string()];
        s.select_group(&g1, false);
        assert_eq!(s.selection(), ["e", "b"]);
        assert!(s.group_selected(&g1) && !s.group_selected(&g2));
        s.select_group(&g2, true);
        assert_eq!(s.selection(), ["e", "b", "d"]);
        s.select_group(&g1, true);
        assert_eq!(s.selection(), ["d"]);
        assert_eq!(s.selected_book.as_deref(), Some("d"));
        s.select_group(&g2, true);
        assert!(s.selection().is_empty());
        // Sans Ctrl : remplace la sélection.
        s.select_group(&g2, false);
        s.select_group(&g1, false);
        assert_eq!(s.selection(), ["e", "b"]);
        assert!(!s.group_selected(&[]));
    }

    /// Maj+clic sur une série : toutes les séries entre la dernière cliquée et celle-ci.
    #[test]
    fn group_range_selection() {
        let mut s = state();
        let g = |t: &str, b: &[&str]| (t.to_string(), b.iter().map(|x| x.to_string()).collect::<Vec<_>>());
        let groups = vec![g("A", &["a"]), g("B", &["b", "e"]), g("C", &["c"]), g("D", &["d"])];
        let sel = |s: &LibraryState| {
            let mut v: Vec<String> = s.selected_books.iter().cloned().collect();
            v.sort();
            v
        };
        // Maj sans repère : comme un clic simple.
        s.click_group(&groups, 1, false, true);
        assert_eq!(sel(&s), ["b", "e"]);
        s.click_group(&groups, 3, false, true);
        assert_eq!(sel(&s), ["b", "c", "d", "e"]);
        // Vers le haut, depuis le même repère (B).
        s.click_group(&groups, 0, false, true);
        assert_eq!(sel(&s), ["a", "b", "e"]);
        // Ctrl+Maj : la plage s'ajoute à la sélection.
        s.click_group(&groups, 3, false, false);
        s.click_group(&groups, 2, true, false);
        assert_eq!(sel(&s), ["c", "d"]);
        s.click_group(&groups, 0, true, true);
        assert_eq!(sel(&s), ["a", "b", "c", "d", "e"]);
        assert_eq!(s.selected_book.as_deref(), Some("a"));
    }

    #[test]
    fn keyboard_selection() {
        use keynav::SelectMode::*;
        let mut s = state();
        assert_eq!(ids(&mut s, &series()), ["c", "e", "b", "a", "d"]);
        assert_eq!(s.cursor_index(), None, "rien de sélectionné");
        s.key_select(1, Replace);
        assert_eq!((s.selection(), s.cursor_index()), (vec!["e".to_string()], Some(1)));
        assert!(std::mem::take(&mut s.nav.scroll_to_cursor), "la vue défile jusqu'au curseur");
        // Maj+flèches : de l'ancre (« e ») au curseur, dans les deux sens.
        s.key_select(3, Extend);
        assert_eq!(s.selection(), ["e", "b", "a"]);
        assert_eq!((s.selected_book.as_deref(), s.cursor_index()), (Some("e"), Some(3)), "l'ancre reste");
        s.key_select(0, Extend);
        assert_eq!(s.selection(), ["c", "e"]);
        // Ctrl+flèches : le curseur seul ; Espace (dé)sélectionne.
        s.key_select(4, MoveOnly);
        assert_eq!(s.selection(), ["c", "e"]);
        assert_eq!(s.cursor_index(), Some(4));
        s.toggle_cursor();
        assert_eq!(s.selection(), ["c", "e", "d"]);
        s.toggle_cursor();
        assert_eq!(s.selection(), ["c", "e"]);
        // Clic : le curseur suit ; Échap : plus de curseur.
        s.click_book("b", false, false);
        assert_eq!(s.cursor_index(), Some(2));
        s.clear_selection();
        assert_eq!(s.cursor_index(), None);
        // Maj+flèche sans sélection : sélection simple.
        s.key_select(2, Extend);
        assert_eq!(s.selection(), ["b"]);
        // Curseur sorti de la vue (recherche) : on repart du livre sélectionné.
        s.key_select(4, MoveOnly);
        s.search = "thalor".into();
        assert_eq!(ids(&mut s, &series()), ["e", "b", "a"]);
        assert_eq!(s.cursor_index(), Some(1), "livre sélectionné « b »");
    }

    #[test]
    fn changes_refresh_the_view() {
        let mut s = state();
        assert_eq!(s.view(&series()).len(), 5);
        let mut ch = comicrust_core::db::Changes::default();
        ch.updated.push(book("f", "Adam Warrick", "1", "Jim Stelling"));
        let applied = s.apply_changes(ch);
        assert_eq!(applied.added, 1);
        assert_eq!(ids(&mut s, &series())[0], "f");
    }

    #[test]
    fn stacks_by_series() {
        let mut s = state();
        let flat = ViewOptions { group: GroupKey::None, ..series() };
        let stacks = s.stacks(&flat);
        let names: Vec<(&str, usize)> = stacks.iter().map(|x| (x.series.as_str(), x.books.len())).collect();
        assert_eq!(names, [("COMET COLLECTION", 1), ("Thalor", 3), ("Warrick", 1)]);
        let db = s.database().unwrap();
        assert_eq!(db.books[stacks[1].books[0]].id, "e", "couverture de la pile : Thalor #1");
        assert_eq!(s.stacked_rows(&flat, 2).len(), 2);
        // Pile ouverte : seulement ses livres.
        s.open_stack = Some("Thalor".into());
        assert_eq!(ids(&mut s, &flat), ["e", "b", "a"]);
        let by_writer = ViewOptions { group: GroupKey::Writer, ..series() };
        s.open_stack = None;
        let rows = s.stacked_rows(&by_writer, 5);
        assert_eq!(rows[0], Row::Header { title: "Jason Arrow".into(), count: 1 });
        assert!(matches!(&rows[3], Row::Stacks(v) if v.len() == 2), "Stelling : Thalor et Warrick");
    }
}
