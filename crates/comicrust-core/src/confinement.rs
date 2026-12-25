//! Mode confiné, pour un serveur qui lit des fichiers fournis par des tiers au nom d'utilisateurs
//! distants (version Docker). Réglage du processus entier, activé une fois au démarrage du serveur ;
//! jamais activé par l'application Windows ni par la ligne de commande (comportement inchangé).
//!
//! Confiné :
//! - le format WebComic est refusé partout : il référence des adresses `file://`, relatives ou
//!   `http(s)`, donc n'importe quel fichier du serveur ou service du réseau ;
//! - l'analyse des dossiers ne suit pas un lien symbolique dont la cible sort des racines.
//!
//! Ce réglage est l'enceinte commune du serveur. Ce que **chaque compte** a le droit de lire est
//! décidé par son [`Perimetre`], que ses services emportent partout, fils de fond compris.

use crate::Error;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

/// `None` : pas de confinement. Sinon, racines autorisées.
static RACINES: RwLock<Option<Vec<PathBuf>>> = RwLock::new(None);

/// Active le confinement et ajoute `racines` à celles déjà autorisées. Il n'y a pas de retour arrière.
pub fn activer(racines: impl IntoIterator<Item = PathBuf>) {
    let mut g = RACINES.write().unwrap_or_else(PoisonError::into_inner);
    let liste = g.get_or_insert_with(Vec::new);
    for r in racines {
        if !liste.contains(&r) {
            liste.push(r);
        }
    }
}

/// Le processus est-il confiné ?
pub fn actif() -> bool {
    RACINES.read().unwrap_or_else(PoisonError::into_inner).is_some()
}

/// `chemin`, liens résolus, est-il dans une racine ? Toujours vrai sans confinement ; faux pour un
/// chemin qui n'existe pas.
pub fn permis(chemin: &Path) -> bool {
    let g = RACINES.read().unwrap_or_else(PoisonError::into_inner);
    let Some(racines) = g.as_ref() else { return true };
    let Ok(reel) = chemin.canonicalize() else { return false };
    racines.iter().filter_map(|r| r.canonicalize().ok()).any(|r| reel.starts_with(r))
}

/// Racines du serveur (vide hors mode confiné).
pub fn racines() -> Vec<PathBuf> {
    RACINES.read().unwrap_or_else(PoisonError::into_inner).clone().unwrap_or_default()
}

/// Refuse le format WebComic en mode confiné.
pub(crate) fn verifier_webcomic() -> Result<(), Error> {
    if actif() {
        return Err(Error::Unsupported("WebComic (désactivé sur le serveur)".into()));
    }
    Ok(())
}

/// Canonicalise la plus longue partie existante, puis ajoute le reste (disque absent, fichier à
/// créer). `None` : lien cassé, accès refusé ou élément qui n'est pas un dossier sur le trajet.
pub fn resoudre(chemin: &Path) -> Option<PathBuf> {
    let mut existant = chemin.to_path_buf();
    let mut reste = Vec::new();
    loop {
        match std::fs::symlink_metadata(&existant) {
            Ok(_) => break,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                reste.push(existant.file_name()?.to_os_string());
                if !existant.pop() {
                    return None;
                }
            }
            Err(_) => return None,
        }
    }
    let mut c = existant.canonicalize().ok()?;
    c.extend(reste.into_iter().rev());
    Some(c)
}

/// Dossiers qu'un compte peut lire. Tous les chemins sont canoniques.
#[derive(Debug, Default)]
struct Limites {
    /// Dossiers partagés (bibliothèque).
    dossiers: Vec<PathBuf>,
    /// Les mêmes, pour les retrouver sans les parcourir.
    index: HashSet<PathBuf>,
    /// Dossier propre au compte (pages extraites), hors bibliothèque.
    annexe: Option<PathBuf>,
    /// Interdits même à l'intérieur d'un dossier partagé (sauf `annexe`).
    exclus: Vec<PathBuf>,
}

/// Un dossier autorisé remplacé depuis par un lien ne donne accès à rien.
fn en_place(dossier: &Path) -> bool {
    resoudre(dossier).is_some_and(|c| c == dossier)
}

impl Limites {
    /// Dossier autorisé qui contient `chemin`, et s'il s'agit de l'annexe. Remonte les ancêtres du
    /// chemin : le coût ne dépend pas du nombre de dossiers partagés. Sans accès au disque.
    fn racine<'a>(&self, chemin: &'a Path) -> Option<(&'a Path, bool)> {
        if let Some(a) = chemin.ancestors().find(|a| self.annexe.as_deref() == Some(*a)) {
            return Some((a, true));
        }
        if self.exclus.iter().any(|e| chemin.starts_with(e)) {
            return None;
        }
        chemin.ancestors().find(|a| self.index.contains(*a)).map(|a| (a, false))
    }

    /// `chemin`, tel qu'écrit, est-il sous un dossier autorisé ? Sans accès au disque.
    fn ecrit_dedans(&self, chemin: &Path) -> bool {
        chemin.is_absolute() && !chemin.components().any(|c| c == Component::ParentDir) && self.racine(chemin).is_some()
    }
}

/// Contrôle fait juste avant chaque ouverture : chemin réel à lire, ou `None`.
type ControleOuverture = dyn Fn(&Path) -> Option<PathBuf> + Send + Sync;

/// Voir [`Perimetre::avec_garde`].
#[derive(Clone)]
struct Garde(Arc<ControleOuverture>);

impl std::fmt::Debug for Garde {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Garde")
    }
}

/// Ce qu'un compte du serveur a le droit de lire. Point de décision unique : le bac à sable des
/// commandes, la vue de la bibliothèque, l'analyse, les couvertures, les pages et l'extraction
/// interrogent le même objet.
///
/// [`Perimetre::illimite`] (valeur par défaut : application Windows, ligne de commande, comptes
/// administrateurs) ne filtre rien et n'accède pas au disque. Les copies partagent la révocation.
#[derive(Debug, Clone, Default)]
pub struct Perimetre {
    limites: Option<Arc<Limites>>,
    revoque: Arc<AtomicBool>,
    /// Base commune ([`Perimetre::avec_garde`]).
    garde: Option<Garde>,
}

impl Perimetre {
    pub fn illimite() -> Perimetre {
        Perimetre::default()
    }

    /// `dossiers` (partagés), `annexe` et `exclus` sont canoniques ; voir [`resoudre`].
    pub fn restreint(dossiers: Vec<PathBuf>, annexe: Option<PathBuf>, exclus: Vec<PathBuf>) -> Perimetre {
        let index = dossiers.iter().cloned().collect();
        Perimetre {
            limites: Some(Arc::new(Limites { dossiers, index, annexe, exclus })),
            revoque: Arc::default(),
            garde: None,
        }
    }

    /// Les mêmes droits (révocation partagée), avec un contrôle de plus à chaque ouverture de fichier, y
    /// compris pour un compte sans restriction. Base commune :
    /// [`Correspondances::chemin_sur`](crate::chemins::Correspondances::chemin_sur).
    pub fn avec_garde(self, garde: impl Fn(&Path) -> Option<PathBuf> + Send + Sync + 'static) -> Perimetre {
        Perimetre { garde: Some(Garde(Arc::new(garde))), ..self }
    }

    /// Le compte est-il limité à certains dossiers ?
    pub fn est_restreint(&self) -> bool {
        self.limites.is_some()
    }

    /// Droits remplacés : plus aucun fichier n'est lu avec celui-ci. Sans retour.
    pub fn revoquer(&self) {
        self.revoque.store(true, Ordering::SeqCst);
    }

    pub fn est_revoque(&self) -> bool {
        self.revoque.load(Ordering::SeqCst)
    }

    /// Dossiers partagés (vide sans restriction).
    pub fn dossiers(&self) -> &[PathBuf] {
        self.limites.as_ref().map_or(&[], |l| &l.dossiers)
    }

    /// Chemin à lire, liens résolus, si le compte y a droit. Le fichier doit exister, être écrit sous
    /// un dossier autorisé **et** s'y trouver réellement. Sans restriction ni garde : `chemin` tel quel.
    pub fn canonique(&self, chemin: &Path) -> Option<PathBuf> {
        if self.est_revoque() {
            return None;
        }
        let Some(l) = &self.limites else {
            return match &self.garde {
                Some(g) => g.0(chemin),
                None => Some(chemin.to_path_buf()),
            };
        };
        let reel = l.ecrit_dedans(chemin).then(|| chemin.canonicalize().ok()).flatten()?;
        // Les deux contrôles doivent porter sur le même fichier (lien changé entre-temps : refus).
        let garde = self.garde.as_ref().is_none_or(|g| g.0(chemin).as_ref() == Some(&reel));
        (garde && self.admet(chemin, &reel)).then_some(reel)
    }

    /// Voir [`Perimetre::canonique`].
    pub fn permis(&self, chemin: &Path) -> bool {
        self.canonique(chemin).is_some()
    }

    /// `ecrit` (saisie) et `reel` (le même, résolu par [`resoudre`], qui peut ne pas exister)
    /// sont-ils tous deux dans un dossier autorisé ?
    pub fn admet(&self, ecrit: &Path, reel: &Path) -> bool {
        !self.est_revoque() && (self.limites.is_none() || self.racine_admise(ecrit, reel).is_some())
    }

    /// Compte restreint : dans quoi se trouve le chemin (`Some(true)` : son annexe, `Some(false)` : un
    /// dossier partagé, `None` : refusé). Voir [`Perimetre::admet`].
    pub fn racine_admise(&self, ecrit: &Path, reel: &Path) -> Option<bool> {
        let l = self.limites.as_ref().filter(|_| !self.est_revoque())?;
        if !l.ecrit_dedans(ecrit) {
            return None;
        }
        l.racine(reel).filter(|(racine, _)| en_place(racine)).map(|(_, annexe)| annexe)
    }

    /// Le chemin, tel qu'écrit, peut-il être permis ? Premier contrôle, avant tout accès au disque.
    pub fn ecrit_permis(&self, chemin: &Path) -> bool {
        !self.est_revoque() && self.limites.as_ref().is_none_or(|l| l.ecrit_dedans(chemin))
    }

    /// `dossier` est-il dans un dossier **partagé** (pas l'annexe) ? Il peut être absent du disque.
    pub fn est_partage(&self, dossier: &Path) -> bool {
        let Some(l) = &self.limites else { return true };
        l.ecrit_dedans(dossier)
            && resoudre(dossier).is_some_and(|c| l.racine(&c).is_some_and(|(r, annexe)| !annexe && en_place(r)))
    }

    /// `dossier` (canonique) existe-t-il en ce moment, sans être devenu un lien ?
    pub fn est_dossier_en_place(dossier: &Path) -> bool {
        dossier.is_dir() && en_place(dossier)
    }

    /// Filtre de la vue de la bibliothèque, à créer pour chaque chargement.
    pub fn filtre(&self) -> Filtre {
        Filtre { limites: self.limites.clone(), en_place: HashMap::new(), parents: HashMap::new() }
    }
}

/// Dossier contenant des livres, lu une seule fois par chargement.
struct Parent {
    reel: PathBuf,
    /// Écrit et réel sont dans un dossier autorisé : un fichier ordinaire l'est donc aussi.
    admis: bool,
    /// Noms des liens symboliques qu'il contient, seuls à résoudre un par un.
    liens: HashSet<OsString>,
}

/// Décide quels livres un compte voit (voir [`Perimetre::filtre`]). Un livre dont le fichier est
/// absent reste visible s'il est à sa place dans un dossier autorisé.
///
/// Un seul parcours par dossier de livres, aucun accès par livre (disques froids, NAS). Ce filtre ne
/// décide que de l'affichage : l'ouverture d'un fichier passe par [`Perimetre::canonique`].
pub struct Filtre {
    limites: Option<Arc<Limites>>,
    en_place: HashMap<PathBuf, bool>,
    parents: HashMap<PathBuf, Option<Parent>>,
}

impl Filtre {
    pub fn retient(&mut self, fichier: Option<&str>) -> bool {
        let Some(l) = self.limites.clone() else { return true };
        let Some(fichier) = fichier.filter(|f| !f.trim().is_empty()) else {
            // Fiche sans fichier, propre au compte : visible s'il a accès à quelque chose.
            return !l.dossiers.is_empty();
        };
        let chemin = Path::new(fichier);
        if !l.ecrit_dedans(chemin) {
            return false;
        }
        let Some((parent, nom)) = chemin.parent().zip(chemin.file_name()) else { return false };
        if !self.parents.contains_key(parent) {
            let lu = self.lire_parent(&l, parent);
            self.parents.insert(parent.to_path_buf(), lu);
        }
        let Some(p) = &self.parents[parent] else { return false };
        let reel = if p.liens.contains(nom) {
            match chemin.canonicalize() {
                Ok(c) => c,
                Err(_) => return false,
            }
        } else {
            let reel = p.reel.join(nom);
            if p.admis && !l.exclus.contains(&reel) {
                return true;
            }
            reel
        };
        self.contient(&l, &reel)
    }

    fn contient(&mut self, l: &Limites, reel: &Path) -> bool {
        l.racine(reel).is_some_and(|(r, _)| match self.en_place.get(r) {
            Some(oui) => *oui,
            None => *self.en_place.entry(r.to_path_buf()).or_insert_with(|| en_place(r)),
        })
    }

    /// `None` : dossier illisible (ses livres sont masqués).
    fn lire_parent(&mut self, l: &Limites, parent: &Path) -> Option<Parent> {
        let reel = resoudre(parent)?;
        let mut liens = HashSet::new();
        match std::fs::read_dir(&reel) {
            Ok(entrees) => {
                for e in entrees {
                    let e = e.ok()?;
                    if e.file_type().ok()?.is_symlink() {
                        liens.insert(e.file_name());
                    }
                }
            }
            // Dossier absent (disque débranché) : ses livres restent affichés, manquants.
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(_) => return None,
        }
        let admis = l.ecrit_dedans(parent) && self.contient(l, &reel);
        Some(Parent { reel, admis, liens })
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn perimetre_d_un_compte() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path().canonicalize().unwrap();
        for d in ["bd/A/sous", "bd/AB", "bd/B", "bd/A/ex/autre", "ex-lea"] {
            std::fs::create_dir_all(r.join(d)).unwrap();
        }
        for f in ["bd/A/a.cbz", "bd/A/sous/s.cbz", "bd/AB/ab.cbz", "bd/B/b.cbz", "bd/A/ex/autre/p.png", "ex-lea/p.png"]
        {
            std::fs::write(r.join(f), "x").unwrap();
        }
        symlink(r.join("bd/B/b.cbz"), r.join("bd/A/lien.cbz")).unwrap();
        symlink(r.join("bd/B"), r.join("bd/A/vers-b")).unwrap();
        symlink(r.join("bd/A"), r.join("bd/B/vers-a")).unwrap();
        let p = Perimetre::restreint(vec![r.join("bd/A")], Some(r.join("ex-lea")), vec![r.join("bd/A/ex")]);
        let vus = |f: &str| {
            let c = r.join(f);
            let (lu, vu) = (p.permis(&c), p.filtre().retient(c.to_str()));
            assert_eq!(lu, vu, "{f} : lecture et vue doivent s'accorder");
            lu
        };
        for oui in ["bd/A/a.cbz", "bd/A/sous/s.cbz", "ex-lea/p.png"] {
            assert!(vus(oui), "{oui}");
        }
        let non = [
            "bd/AB/ab.cbz",
            "bd/B/b.cbz",
            "bd/A/lien.cbz",
            "bd/A/vers-b/b.cbz",
            "bd/B/vers-a/a.cbz",
            "bd/A/../B/b.cbz",
            "bd/A/ex/autre/p.png",
        ];
        for f in non {
            assert!(!vus(f), "{f}");
        }
        // Fichier absent : visible à sa place, jamais lisible.
        let absent = r.join("bd/A/parti/x.cbz");
        assert!(p.filtre().retient(absent.to_str()) && !p.permis(&absent));
        assert!(!p.filtre().retient(r.join("bd/A/vers-b/parti.cbz").to_str()));
        assert!(!p.filtre().retient(Some("a.cbz")) && p.filtre().retient(None));
        assert!(p.est_partage(&r.join("bd/A/sous")) && !p.est_partage(&r.join("ex-lea")));
        assert!(!p.est_partage(&r.join("bd")) && !p.est_partage(&r.join("bd/A/vers-b")));

        // Dossier partagé remplacé par un lien vers un dossier interdit : plus rien.
        std::fs::rename(r.join("bd/A"), r.join("bd/ancien")).unwrap();
        symlink(r.join("bd/B"), r.join("bd/A")).unwrap();
        assert!(!vus("bd/A/b.cbz"));
        std::fs::remove_file(r.join("bd/A")).unwrap();
        std::fs::rename(r.join("bd/ancien"), r.join("bd/A")).unwrap();
        assert!(vus("bd/A/a.cbz"));

        let copie = p.clone();
        p.revoquer();
        assert!(!copie.permis(&r.join("bd/A/a.cbz")));
        let vide = Perimetre::restreint(Vec::new(), None, Vec::new());
        assert!(!vide.permis(&r.join("bd/A/a.cbz")) && !vide.filtre().retient(None));
        let tout = Perimetre::illimite();
        assert!(tout.permis(Path::new("n'importe où")) && tout.filtre().retient(Some("Z:\\x.cbz")));
    }
}
