//! Part de la bibliothèque dédiée à la base commune du serveur (module `commune`, contrat
//! `docs/docker/API.md`, section 11). Sous-module de `biblio` : accès à son état interne.
//!
//! La vue d'un compte est faite de la base commune **convertie** (chemins du conteneur), **filtrée**
//! (périmètre du compte, livres sans correspondance) puis **habillée** (avancement du compte) :
//! [`Biblio::restreindre`](super::Biblio) au chargement, `appliquer_changements` ensuite.

use super::*;
use crate::commune::{CibleBase, SourceCommune, ATTENTE_TOUR, CHARGEMENTS_EN_COURS};
use crate::historique::ErreurAnnulation;
use crate::lecture_compte::{DeltaLigne, Lecture, LectureCompte};
use comicrust_core::chemins::{CheminLivre, Conversion, EtatChemin};
use comicrust_core::comic_lists::{ComicList, ListKind, Members};
use std::collections::HashSet;

pub(super) fn sans_correspondance(base: &ComicDatabase, id: &str) -> bool {
    base.chemin(id).is_some_and(|c| c.etat == EtatChemin::SansCorrespondance)
}

/// Livres de la base commune qu'un compte limité à des dossiers ne voit jamais.
pub(super) struct HorsCommune {
    commune: bool,
    sans: HashSet<String>,
}

impl HorsCommune {
    pub fn contains(&self, b: &LibraryBook) -> bool {
        // Une fiche sans fichier n'est dans aucun dossier partagé.
        self.commune && (non_vide(&b.file).is_none() || self.sans.contains(&b.id.to_ascii_lowercase()))
    }
}

/// Décompte d'une vérification des fichiers.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Verification {
    pub presents: usize,
    pub absents: usize,
    pub sans_correspondance: usize,
    /// Dossiers de la table qui ne répondent pas, et leurs livres.
    pub injoignables: Vec<(String, usize)>,
    pub inconnus: usize,
    /// Livres dont l'état a changé.
    pub changes: Vec<String>,
}

impl Biblio {
    /// Utilise la base commune au lieu de celle du compte. À appeler après
    /// [`Biblio::avec_perimetre`] : chaque ouverture de fichier passe ensuite par la table de
    /// correspondance, pour un administrateur aussi.
    pub fn avec_commune(self, commune: Option<CompteCommun>) -> Self {
        let Some(c) = commune else { return self };
        let table = c.source().table().clone();
        Biblio {
            perimetre: self.perimetre.avec_garde(move |f| table.chemin_sur(f)),
            commune: Some(Arc::new(c)),
            ..self
        }
    }

    /// Usage de la base commune par ce compte (`None` : base personnelle, application).
    pub fn commune(&self) -> Option<&Arc<CompteCommun>> {
        self.commune.as_ref()
    }

    pub(crate) fn source_commune(&self) -> Option<&Arc<SourceCommune>> {
        self.commune.as_ref().map(|c| c.source())
    }

    /// Avancement du compte sur la base commune.
    pub(crate) fn lectures_communes(&self) -> Option<Result<&LectureCompte, String>> {
        self.commune.as_ref().map(|c| c.lectures())
    }

    /// Une bibliothèque est-elle chargée ?
    pub fn est_chargee(&self) -> bool {
        self.verrou().base.is_some()
    }

    // ───────────── Ouverture ─────────────

    /// Charge la base commune. `forcer` : sans attendre après un échec récent.
    pub(super) fn ouvrir_commune(&self, c: &CompteCommun, forcer: bool) -> Result<EtatBiblio, String> {
        c.lectures()?;
        let Some(_tour) = c.source().tour(ATTENTE_TOUR) else {
            self.connexion.passer_hors_ligne(CHARGEMENTS_EN_COURS.into());
            return Err(CHARGEMENTS_EN_COURS.into());
        };
        if self.perimetre.est_revoque() {
            return Err("droits du compte modifiés avant le chargement".into());
        }
        // Chargée pendant l'attente (sondage et première commande du même compte).
        if let Some(n) = self.verrou().base.as_ref().map(|b| b.len()).filter(|_| !forcer) {
            return Ok(etat_commun(mode_de(c), n));
        }
        let mut essai = 1;
        loop {
            let avant = self.etat_contenu();
            let (cfg, base) = c.source().charger(c.est_admin(), forcer).map_err(|detail| {
                let m = c.message(&detail);
                self.connexion.passer_hors_ligne(m.clone());
                m
            })?;
            if self.perimetre.est_revoque() {
                return Err("droits du compte modifiés pendant le chargement".into());
            }
            let base = self.restreindre(base);
            let nb_livres = base.base.len();
            // Lecture notée ou fiches changées pendant le chargement : recommencer (voir `ouvrir`).
            let attendu = (essai < ESSAIS_CHARGEMENT).then_some(avant);
            let (store, comicrack) = match c.source().cible() {
                CibleBase::Comicrack => (None, Some(cfg)),
                CibleBase::Autonome => (Some(StoreConfig::MySql(cfg)), None),
            };
            if self.installer_si(mode_de(c), base, store, comicrack, attendu) {
                self.connexion.revenir_en_ligne();
                comicrust_core::db::rendre_memoire();
                return Ok(etat_commun(mode_de(c), nb_livres));
            }
            essai += 1;
        }
    }

    /// Base déjà chargée : gardée telle quelle, le sondage la tient à jour. Elle reste ainsi consultable
    /// quand le serveur MySQL est arrêté.
    pub(super) fn reprendre_commune(&self, c: &CompteCommun) -> Result<EtatBiblio, String> {
        let deja = self.verrou().base.as_ref().map(|b| b.len());
        match deja {
            Some(n) => Ok(etat_commun(mode_de(c), n)),
            None => self.ouvrir_commune(c, false),
        }
    }

    // ───────────── Vue du compte ─────────────

    pub(super) fn hors_commune(&self, chemins: &HashMap<String, CheminLivre>) -> HorsCommune {
        let sans = chemins.iter().filter(|(_, c)| c.etat == EtatChemin::SansCorrespondance);
        HorsCommune { commune: self.commune.is_some(), sans: sans.map(|(id, _)| id.clone()).collect() }
    }

    /// Fiches lues dans la base commune : l'avancement devient celui du compte, et « manquant » l'état constaté
    /// sur le disque (`chemins`), pas la marque enregistrée. Ces fiches ne sont que montrées, jamais réécrites.
    pub(super) fn habiller(&self, fiches: &mut [LibraryBook], chemins: &HashMap<String, CheminLivre>) {
        let Some(Ok(l)) = self.lectures_communes() else { return };
        l.habiller(fiches.iter_mut());
        if let Some(source) = self.source_commune() {
            source.partager_pages(fiches);
        }
        let autonome = self.commune.as_ref().is_some_and(|c| !c.est_comicrack());
        for b in fiches {
            let marque = b.missing.filter(|m| *m && autonome);
            b.missing = match chemins.get(&b.id.to_ascii_lowercase()).map(|c| c.etat) {
                Some(EtatChemin::Absent) => Some(true),
                // Dossier vidé : l'analyse, qui sait reconnaître un disque non monté, a tranché.
                Some(EtatChemin::Inconnu) => marque,
                // Dossier lu avant l'analyse qui a marqué ce livre : le disque fait foi.
                Some(EtatChemin::Present) => {
                    marque.filter(|_| !b.file.as_deref().is_some_and(|f| Path::new(f).exists()))
                }
                _ => None,
            };
        }
    }

    /// Fiches relues après une écriture de ce compte, montrées en attendant le sondage qui suit.
    pub(super) fn habiller_ecrites(&self, fiches: &mut [LibraryBook]) {
        if self.commune.is_none() {
            return;
        }
        if let Ok(base) = self.base() {
            self.habiller(fiches, base.chemins());
        }
    }

    /// Livres tels qu'enregistrés, pour une analyse : la vue du compte est habillée.
    pub(super) fn livres_enregistres(&self, store: &mut Store) -> Result<Option<Vec<LibraryBook>>, String> {
        if self.commune.is_none() {
            return Ok(None);
        }
        store.load(None).map(|b| Some(b.books)).map_err(|e| e.to_string())
    }

    /// Reporte dans la vue l'avancement actuel de ces livres.
    pub(crate) fn reporter_lectures(&self, ids: &[String]) -> Vec<String> {
        let Some(Ok(l)) = self.lectures_communes() else { return Vec::new() };
        self.degager_base();
        let mut g = self.verrou();
        let Some(base) = g.base.as_mut() else { return Vec::new() };
        let base = Arc::make_mut(base);
        let mut faits = Vec::new();
        for id in ids {
            if let Some(b) = base.get_mut(id) {
                l.lire(id).poser(b);
                faits.push(b.id.clone());
            }
        }
        if !faits.is_empty() {
            g.contenu += 1;
            g.vue.clear();
        }
        faits
    }

    /// Fin d'une séance de lecture sur la base commune.
    pub(crate) fn noter_lecture_commune(&self, l: &LectureCompte, id: &str, page: u32, vue: u32) -> Result<(), String> {
        l.noter(id, page, vue, &comicrust_core::scanner::now_iso())?;
        self.reporter_lectures(&[id.to_string()]);
        Ok(())
    }

    /// Annule « Marquer comme lu / non lu ».
    pub(crate) fn annuler_lectures_communes(&self, deltas: &[DeltaLigne]) -> Result<(), ErreurAnnulation> {
        let l = match self.lectures_communes() {
            Some(Ok(l)) => l,
            Some(Err(m)) => return Err(ErreurAnnulation::Impossible(m)),
            None => return Err(ErreurAnnulation::Conflit("La bibliothèque a changé.".into())),
        };
        if !l.annuler(deltas).map_err(ErreurAnnulation::Impossible)? {
            return Err(ErreurAnnulation::Conflit(
                "Un de ces livres a été lu depuis : annulation impossible (l'action est retirée de l'historique)."
                    .into(),
            ));
        }
        let ids: Vec<String> = deltas.iter().map(|d| d.id.clone()).collect();
        self.historique().noter_livres(self.reporter_lectures(&ids));
        Ok(())
    }

    // ───────────── Fichiers des livres ─────────────

    /// Contrôle à faire avant d'ouvrir le fichier d'un livre de la base commune, sur le disque. `None` : base
    /// personnelle, livre inconnu ou fiche sans fichier. `Present` : le fichier est lisible par ce compte.
    pub fn etat_fichier(&self, id: &str) -> Option<EtatChemin> {
        let source = self.source_commune()?;
        let base = self.base().ok()?;
        let (livre, chemin) = base.get(id).zip(base.chemin(id))?;
        let lisible = |f: Option<&str>| f.is_some_and(|f| self.perimetre.permis(Path::new(f)));
        if chemin.etat == EtatChemin::Present && lisible(livre.file.as_deref()) {
            return Some(EtatChemin::Present);
        }
        // Déplacé, revenu, ou disque remonté : ses dossiers sont relus.
        let mut conv = source.table().conversion_fraiche();
        let c = conv.convertir(&chemin.base);
        if c.etat != chemin.etat || (c.fichier.is_some() && c.fichier != livre.file) {
            self.revoir_chemins(&mut source.table().conversion(), Some(id));
        }
        Some(match c.etat {
            EtatChemin::Present if !lisible(c.fichier.as_deref()) => EtatChemin::SansCorrespondance,
            etat => etat,
        })
    }

    /// Reconvertit les chemins de la vue (`seul` : d'un livre). Renvoie les livres changés.
    fn revoir_chemins(&self, conv: &mut Conversion, seul: Option<&str>) -> Vec<String> {
        for _ in 0..ESSAIS_CHARGEMENT {
            let avant = self.etat_contenu();
            let Ok(base) = self.base() else { return Vec::new() };
            let mut copie = (*base).clone();
            let changes = match seul {
                Some(id) => {
                    if copie.revoir_chemin(id, conv) {
                        vec![id.to_string()]
                    } else {
                        Vec::new()
                    }
                }
                None => copie.revoir_chemins(conv),
            };
            if changes.is_empty() {
                return changes;
            }
            let mut sortis = HashSet::new();
            if self.perimetre.est_restreint() {
                let mut filtre = self.perimetre.filtre();
                let hors = self.hors_commune(copie.chemins());
                sortis = copie.masquer(|b| !hors.contains(b) && filtre.retient(b.file.as_deref()));
            }
            let mut g = self.verrou();
            if (g.generation, g.contenu) != avant {
                continue;
            }
            g.base = Some(Arc::new(copie));
            g.masques.extend(sortis);
            g.contenu += 1;
            g.vue.clear();
            drop(g);
            let mut negatif = self.negatif.lock().unwrap_or_else(|e| e.into_inner());
            for id in &changes {
                negatif.remove(id);
            }
            return changes;
        }
        Vec::new()
    }

    /// Des dossiers ont été relus par un autre compte, ou un disque est revenu (`relire`). `None` : pas pu,
    /// à refaire. Sinon, livres changés et nombre de livres sortis ou entrés dans la vue.
    pub(crate) fn suivre_chemins(&self, relire: bool) -> Option<(Vec<String>, usize)> {
        let c = self.commune.as_ref()?;
        let table = c.source().table();
        let mut conv = if relire { table.conversion_fraiche() } else { table.conversion() };
        if !self.perimetre.est_restreint() {
            return Some((self.revoir_chemins(&mut conv, None), 0));
        }
        let ancienne = self.base().ok()?;
        // Compte limité : un livre masqué peut devenir visible, la base est relue. Les dossiers d'abord : au
        // chargement, un livre déjà trouvé n'y serait pas cherché de nouveau.
        if relire {
            self.revoir_chemins(&mut conv, None);
        }
        self.ouvrir_commune(c, true).ok()?;
        let neuve = self.base().ok()?;
        let changes: Vec<String> = neuve
            .books
            .iter()
            .filter(|b| ancienne.get(&b.id).is_none_or(|a| (&a.file, a.missing) != (&b.file, b.missing)))
            .map(|b| b.id.clone())
            .collect();
        let partis = ancienne.books.iter().filter(|b| neuve.get(&b.id).is_none()).count();
        Some((changes, partis))
    }

    /// Vérification des fichiers : relit chaque dossier de livres une fois. N'écrit rien.
    pub(crate) fn verifier_fichiers_communs(&self) -> Option<Verification> {
        let source = self.source_commune()?;
        let changes = self.revoir_chemins(&mut source.table().conversion_fraiche(), None);
        source.dossiers_relus();
        let base = self.base().ok()?;
        let mut v = Verification { changes, ..Default::default() };
        let mut injoignables: HashMap<String, usize> = HashMap::new();
        for b in &base.books {
            match base.chemin(&b.id).map(|c| c.etat) {
                Some(EtatChemin::Present) => v.presents += 1,
                Some(EtatChemin::Absent) => v.absents += 1,
                Some(EtatChemin::SansCorrespondance) => v.sans_correspondance += 1,
                Some(EtatChemin::Inconnu) => {
                    v.inconnus += 1;
                    let f = Path::new(b.file.as_deref().unwrap_or_default());
                    let ligne = source.table().lignes().iter().filter(|l| f.starts_with(&l.dossier));
                    let dossier = ligne.max_by_key(|l| l.dossier.components().count());
                    if let Some(l) = dossier {
                        *injoignables.entry(l.dossier.display().to_string()).or_default() += 1;
                    }
                }
                None => {}
            }
        }
        v.injoignables = injoignables.into_iter().collect();
        v.injoignables.sort();
        Some(v)
    }

    // ───────────── Listes ─────────────

    /// Base commune, compte limité à des dossiers : seules les listes où il voit au moins un livre existent
    /// pour lui, le nom des autres en dirait trop.
    pub(crate) fn listes_visibles(
        &self,
        items: &[ComicList],
        membres: &HashMap<String, Members>,
        base: &ComicDatabase,
    ) -> Vec<ComicList> {
        let visible = |l: &ComicList| match membres.get(&l.id) {
            Some(Members::Ids(ids)) => ids.iter().any(|i| base.index_of(i).is_some()),
            Some(Members::All) => matches!(l.kind, ListKind::Library) || !base.is_empty(),
            Some(Members::Unknown(_)) | None => false,
        };
        items
            .iter()
            .filter_map(|l| match &l.kind {
                ListKind::Folder { combine, children } => {
                    let children = self.listes_visibles(children, membres, base);
                    (!children.is_empty())
                        .then(|| ComicList { kind: ListKind::Folder { combine: *combine, children }, ..l.clone() })
                }
                _ => visible(l).then(|| l.clone()),
            })
            .collect()
    }
}

fn mode_de(c: &CompteCommun) -> Mode {
    match c.source().cible() {
        CibleBase::Comicrack => Mode::Comicrack,
        CibleBase::Autonome => Mode::Autonome,
    }
}

fn etat_commun(mode: Mode, nb_livres: usize) -> EtatBiblio {
    EtatBiblio { mode, nb_livres, premier_demarrage: false, source: SourceBase::Mysql, base_absente: None }
}

// ───────────────────────────── Copie de l'avancement ─────────────────────────────

/// Copie l'avancement d'un compte de sa base personnelle vers la base commune, ou l'inverse, pour les livres
/// qui ont le **même fichier** des deux côtés. `commune` : base commune, déjà chargée ([`SourceCommune::charger`]),
/// pour ne pas l'attendre pendant que le profil est fermé. `profil` : dossier du compte, bibliothèque fermée. Rend
/// le nombre de livres mis à jour.
pub fn copier_avancement(
    mut commune: ComicDatabase,
    profil: &Path,
    suit_comicrack: bool,
    vers_commune: bool,
) -> Result<usize, String> {
    let personnelle = StoreConfig::Sqlite(profil.join(SQLITE_FILE_NAME));
    if !profil.join(SQLITE_FILE_NAME).is_file() {
        return Err("aucune bibliothèque personnelle".into());
    }
    let lectures = LectureCompte::ouvrir(profil, suit_comicrack)?;
    lectures.habiller(&mut commune.books);
    let mut store = Store::open_existing(&personnelle).map_err(|e| e.to_string())?;
    let perso = store.load(None).map_err(|e| e.to_string())?;
    let present = |b: &&LibraryBook| b.file.as_deref().is_some_and(|f| Path::new(f).is_absolute());
    if vers_commune {
        let par_fichier: HashMap<&str, &str> =
            commune.books.iter().filter(present).map(|b| (b.file.as_deref().unwrap_or(""), b.id.as_str())).collect();
        let lues = perso.books.iter().filter_map(|b| {
            let l = Lecture::de(b);
            let id = par_fichier.get(b.file.as_deref()?).filter(|_| !l.est_vide())?;
            Some((id.to_string(), l))
        });
        return lectures.importer(lues.collect());
    }
    let par_fichier: HashMap<&str, Lecture> =
        commune.books.iter().filter(present).map(|b| (b.file.as_deref().unwrap_or(""), Lecture::de(b))).collect();
    let mut changes = Vec::new();
    for b in &perso.books {
        let Some(l) = b.file.as_deref().and_then(|f| par_fichier.get(f)).filter(|l| !l.est_vide()) else { continue };
        let actuelle = Lecture::de(b);
        let fusion = actuelle.fusionner(l);
        if fusion != actuelle {
            let mut b = b.clone();
            fusion.poser(&mut b);
            changes.push(b);
        }
    }
    if !changes.is_empty() {
        store.upsert(&changes).map_err(|e| e.to_string())?;
    }
    Ok(changes.len())
}
