//! Part de la bibliothèque dédiée au périmètre du compte (serveur : dossiers partagés, voir
//! `docs/docker/API.md`, section 10). Sous-module de `biblio` : accès à son état interne.
//!
//! La bibliothèque en mémoire est une **vue** de la base : toute base chargée passe par
//! [`Biblio::restreindre`], seule façon d'obtenir la [`BaseVisible`] que [`poser`] installe, et toute
//! fiche ajoutée ou remplacée ensuite par [`Biblio::trier_fiches`]. Livres, listes et totaux, piles,
//! suggestions, manquants, rapports et exports partent de cette vue : ils ne connaissent pas les
//! livres masqués. La base du compte, elle, garde tout.
//!
//! Sans restriction (application Windows, administrateur), rien n'est filtré ni lu sur le disque.

use super::*;
use crate::reglages::Recent;
use comicrust_core::chemins::CheminLivre;
use comicrust_core::comic_lists::{resolve_all, ComicList, Members};
use comicrust_core::confinement::Perimetre;
use std::collections::HashSet;

/// Dossiers partagés déjà mis d'office sous surveillance, dans le dossier de données du compte. Un
/// dossier que l'utilisateur a retiré de sa surveillance n'y est pas remis.
const FICHIER_PARTAGES: &str = "dossiers-partages.json";

/// Base passée par le périmètre du compte.
pub(super) struct BaseVisible {
    pub base: ComicDatabase,
    masques: HashSet<String>,
}

/// Installe la base dans l'état de la bibliothèque.
pub(super) fn poser(g: &mut Interne, b: BaseVisible) {
    g.base = Some(Arc::new(b.base));
    g.masques = b.masques;
}

/// Dossiers surveillés après un changement de droits. `avant` : ceux de la base, y compris ceux que le
/// compte ne voit plus ; `connus` et `partages` : dossiers partagés avant et maintenant ; `visible` : le
/// dossier est-il partagé, directement ou par un parent ?
///
/// - Un dossier partagé nouveau est ajouté, sauf s'il était déjà accessible par un parent que le compte a
///   retiré de sa surveillance : ce retrait vaut toujours pour lui.
/// - Un dossier est retiré quand un de ses parents est surveillé aussi. Un parent que le compte a retiré,
///   ou qu'il ne voit plus, ne compte pas.
fn dossiers_a_surveiller(
    avant: &[PathBuf],
    connus: &[PathBuf],
    partages: &[PathBuf],
    visible: impl Fn(&Path) -> bool,
) -> Vec<PathBuf> {
    let dans = |d: &Path, liste: &[PathBuf]| liste.iter().any(|p| d.starts_with(p));
    let actifs: Vec<PathBuf> = avant.iter().filter(|d| dans(d, connus)).cloned().collect();
    let mut liste = avant.to_vec();
    for d in partages {
        let retire = dans(d, connus) && !dans(d, &actifs);
        if !retire && !liste.contains(d) {
            liste.push(d.clone());
        }
    }
    let visibles: Vec<PathBuf> = liste.iter().filter(|d| visible(d)).cloned().collect();
    liste.retain(|d| !(visibles.contains(d) && visibles.iter().any(|p| p != d && d.starts_with(p))));
    liste
}

/// Met sous surveillance les dossiers partagés avec un compte qui ne l'ont jamais été. `data` : son dossier de données ;
/// `cfg` : sa base. Sans effet pour un compte sans restriction.
pub fn surveiller_partages(data: &Path, perimetre: &Perimetre, cfg: &StoreConfig) -> Result<(), String> {
    if !perimetre.est_restreint() {
        return Ok(());
    }
    let chemin = data.join(FICHIER_PARTAGES);
    // Illisible ou absent : tout est remis sous surveillance, sans autre conséquence.
    let connus: Vec<PathBuf> =
        std::fs::read(&chemin).ok().and_then(|o| serde_json::from_slice(&o).ok()).unwrap_or_default();
    let partages = perimetre.dossiers();
    if connus == partages {
        return Ok(());
    }
    let mut store = Store::open_existing(cfg).map_err(|e| e.to_string())?;
    let avant = store.folders().map_err(|e| e.to_string())?;
    let liste = dossiers_a_surveiller(&avant, &connus, partages, |d| perimetre.est_partage(d));
    if liste != avant {
        store.set_folders(&liste).map_err(|e| e.to_string())?;
    }
    // Un dossier qui n'est plus partagé est oublié : partagé de nouveau, il sera remis d'office.
    let texte = serde_json::to_vec(partages).map_err(|e| e.to_string())?;
    reglages::ecrire_atomique(&chemin, &texte, None)
}

impl Biblio {
    /// Limite cette bibliothèque au périmètre d'un compte (serveur web).
    pub fn avec_perimetre(self, perimetre: Perimetre) -> Self {
        Biblio { perimetre, ..self }
    }

    /// Ce que cette bibliothèque a le droit de lire.
    pub fn perimetre(&self) -> &Perimetre {
        &self.perimetre
    }

    pub(super) fn restreindre(&self, mut base: ComicDatabase) -> BaseVisible {
        let mut masques = HashSet::new();
        if self.perimetre.est_restreint() {
            let mut filtre = self.perimetre.filtre();
            let hors = self.hors_commune(base.chemins());
            masques = base.masquer(|b| !hors.contains(b) && filtre.retient(b.file.as_deref()));
        }
        base.habiller_avec(|fiches, chemins| self.habiller(fiches, chemins));
        BaseVisible { base, masques }
    }

    /// Fiches relues dans la base : (visibles, identifiants en minuscules des autres).
    pub(super) fn trier_fiches(&self, mut fiches: Vec<LibraryBook>) -> (Vec<LibraryBook>, HashSet<String>) {
        self.habiller_ecrites(&mut fiches);
        self.trier_fiches_avec(fiches, &HashMap::new())
    }

    /// Comme [`Biblio::trier_fiches`], avec les chemins de ces fiches dans la base commune.
    pub(super) fn trier_fiches_avec(
        &self,
        fiches: Vec<LibraryBook>,
        chemins: &HashMap<String, CheminLivre>,
    ) -> (Vec<LibraryBook>, HashSet<String>) {
        if !self.perimetre.est_restreint() {
            return (fiches, HashSet::new());
        }
        let mut filtre = self.perimetre.filtre();
        let sans = self.hors_commune(chemins);
        let (visibles, hors): (Vec<_>, Vec<_>) =
            fiches.into_iter().partition(|b| !sans.contains(b) && filtre.retient(b.file.as_deref()));
        (visibles, hors.into_iter().map(|b| b.id.to_ascii_lowercase()).collect())
    }

    /// Reporte un tri de fiches dans la vue : `hors` en sort, `visibles` n'est plus masqué. Renvoie le
    /// nombre de livres sortis de la vue.
    pub(super) fn noter_masques(g: &mut Interne, visibles: &[LibraryBook], hors: HashSet<String>) -> usize {
        if hors.is_empty() && g.masques.is_empty() {
            return 0;
        }
        for b in visibles {
            g.masques.remove(&b.id.to_ascii_lowercase());
        }
        let mut sortis = 0;
        if let Some(base) = g.base.as_mut().filter(|b| hors.iter().any(|id| b.index_of(id).is_some())) {
            sortis = Arc::make_mut(base).masquer(|b| !hors.contains(&b.id.to_ascii_lowercase())).len();
        }
        g.masques.extend(hors);
        sortis
    }

    /// Le livre `id` est-il dans la base du compte mais hors de ses dossiers ?
    pub fn est_masque(&self, id: &str) -> bool {
        let g = self.verrou();
        !g.masques.is_empty() && g.masques.contains(&id.trim().to_ascii_lowercase())
    }

    /// Fiches masquées, relues dans la base (elles ne sont pas gardées en mémoire).
    pub(super) fn fiches_masquees(&self, store: &mut Store) -> Result<Vec<LibraryBook>, String> {
        let masques = self.verrou().masques.clone();
        if masques.is_empty() {
            return Ok(Vec::new());
        }
        store.get(&masques.into_iter().collect::<Vec<_>>()).map_err(|e| e.to_string())
    }

    /// Un de ces livres est-il masqué ?
    pub(crate) fn contient_masques<'a>(&self, ids: impl IntoIterator<Item = &'a String>) -> bool {
        let g = self.verrou();
        !g.masques.is_empty() && ids.into_iter().any(|i| g.masques.contains(&i.trim().to_ascii_lowercase()))
    }

    /// Des livres masqués feraient-ils partie de la liste `id` si le compte les voyait ? Calculé sur la
    /// base entière.
    pub(crate) fn liste_a_des_masques(&self, items: &[ComicList], id: &str) -> Result<bool, String> {
        // Base commune : ses listes ne se suppriment ni ne se convertissent ici.
        if self.verrou().masques.is_empty() || self.commune.is_some() {
            return Ok(false);
        }
        let tout =
            Store::open_existing(&self.config_store()?).and_then(|mut s| s.load(None)).map_err(|e| e.to_string())?;
        Ok(match resolve_all(items, &tout).into_iter().find(|(l, _)| l.eq_ignore_ascii_case(id.trim())) {
            Some((_, Members::Ids(ids))) => self.contient_masques(&ids),
            Some((_, Members::All)) => true,
            _ => false,
        })
    }

    /// Analyse ou opération d'édition en cours.
    pub fn est_occupee(&self) -> bool {
        let g = self.verrou();
        g.scan_en_cours || g.edition_en_cours
    }

    /// Fichier à lire pour ce compte : liens résolus quand il est restreint.
    pub(super) fn fichier_lisible(&self, fichier: Option<PathBuf>) -> Result<Option<PathBuf>, String> {
        fichier
            .map(|f| self.perimetre.canonique(&f).ok_or("fichier hors des dossiers autorisés"))
            .transpose()
            .map_err(Into::into)
    }

    // ───────────── Dossiers surveillés ─────────────

    /// Dossiers surveillés que le compte peut voir (les autres restent dans la base).
    pub(crate) fn dossiers_visibles(&self, dossiers: Vec<PathBuf>) -> Vec<PathBuf> {
        if !self.perimetre.est_restreint() {
            return dossiers;
        }
        dossiers.into_iter().filter(|d| self.perimetre.est_partage(d)).collect()
    }

    /// Met sous surveillance les dossiers partagés qui ne l'ont jamais été. Un échec n'empêche pas
    /// d'ouvrir la bibliothèque : il sera retenté à l'ouverture suivante.
    pub(super) fn surveiller_partages(&self) {
        if !self.perimetre.est_restreint() {
            return;
        }
        if let Err(e) = self.config_store().and_then(|cfg| surveiller_partages(&self.data, &self.perimetre, &cfg)) {
            eprintln!("dossiers partagés non mis sous surveillance : {e}");
        }
    }

    // ───────────── Fichiers récents ─────────────

    fn recents_visibles(&self, mut recents: Vec<Recent>) -> Vec<Recent> {
        if self.perimetre.est_restreint() {
            let mut filtre = self.perimetre.filtre();
            recents.retain(|r| filtre.retient(Some(&r.chemin)));
        }
        recents
    }

    pub fn lire_recents(&self) -> Result<Vec<Recent>, String> {
        reglages::lire_recents(&self.data).map(|r| self.recents_visibles(r))
    }

    pub fn ajouter_recent(&self, chemin: &str) -> Result<Vec<Recent>, String> {
        reglages::ajouter_recent(&self.data, chemin).map(|r| self.recents_visibles(r))
    }

    pub fn retirer_recent(&self, chemin: &str) -> Result<Vec<Recent>, String> {
        if self.perimetre.est_restreint() && !self.perimetre.filtre().retient(Some(chemin.trim())) {
            return self.lire_recents();
        }
        reglages::retirer_recent(&self.data, chemin).map(|r| self.recents_visibles(r))
    }

    /// Vide la liste ; les entrées que le compte ne voit pas sont gardées.
    pub fn vider_recents(&self) -> Result<Vec<Recent>, String> {
        if !self.perimetre.est_restreint() {
            return reglages::vider_recents(&self.data);
        }
        for r in self.lire_recents()? {
            reglages::retirer_recent(&self.data, &r.chemin)?;
        }
        self.lire_recents()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surveillance_apres_un_changement_de_droits() {
        let v = |l: &[&str]| l.iter().map(PathBuf::from).collect::<Vec<_>>();
        // (cas, surveillés avant, partagés avant, partagés maintenant, attendu)
        type Cas<'a> = (&'a str, &'a [&'a str], &'a [&'a str], &'a [&'a str], &'a [&'a str]);
        let cas: &[Cas] = &[
            ("premier partage", &[], &[], &["/A", "/B"], &["/A", "/B"]),
            ("élargi au parent", &["/A/s"], &["/A/s"], &["/A"], &["/A"]),
            ("nom voisin gardé", &["/A", "/AB"], &["/A", "/AB"], &["/A", "/AB", "/C"], &["/A", "/AB", "/C"]),
            ("réduit : le parent invisible reste, sans effet", &["/A"], &["/A"], &["/A/s"], &["/A", "/A/s"]),
            ("réduit puis rétabli", &["/A", "/A/s"], &["/A/s"], &["/A"], &["/A"]),
            ("dossier retiré par le compte", &["/B"], &["/A", "/B"], &["/A", "/B", "/C"], &["/B", "/C"]),
            ("parent retiré, sous-dossier choisi", &["/A/s"], &["/A"], &["/A", "/B"], &["/A/s", "/B"]),
            ("parent retiré, puis réduit", &["/B"], &["/A", "/B"], &["/A/s", "/B"], &["/B"]),
            ("retrait malgré un ancien parent", &["/A"], &["/A/s"], &["/A/s/x"], &["/A"]),
            ("partage cessé puis rendu", &["/B"], &["/B"], &["/A", "/B"], &["/B", "/A"]),
            ("accès retirés", &["/A", "/A/s"], &["/A"], &[], &["/A", "/A/s"]),
        ];
        for (nom, avant, connus, partages, attendu) in cas {
            let partages = v(partages);
            let visible = |d: &Path| partages.iter().any(|p| d.starts_with(p));
            assert_eq!(dossiers_a_surveiller(&v(avant), &v(connus), &partages, visible), v(attendu), "{nom}");
        }
    }
}
