//! Déplacements de fichiers en cours : de quoi remettre d'accord un fichier et sa fiche après une coupure.
//!
//! Déplacer un livre, c'est déplacer son fichier **puis** écrire sa fiche (l'inverse pour une annulation). Un arrêt brutal
//! entre les deux laisse une fiche qui désigne un fichier absent, alors qu'il est à côté. Chaque déplacement est donc
//! noté avant, dans [`FICHIER`] (dossier de données du compte), et rayé une fois fichier et fiche d'accord. À l'ouverture
//! suivante de la bibliothèque, ce qui reste est repris ([`Biblio::reprendre_deplacements`]) : **la fiche fait foi**, le
//! fichier va où elle le dit. Aucune fiche n'est écrite, aucun fichier n'est remplacé.
//!
//! La réparation est prudente : elle ne concerne que la bibliothèque qui a noté le déplacement (deux bibliothèques peuvent
//! avoir les mêmes identifiants), ne crée aucun dossier, et attend que le disque de destination soit monté. Ce qu'elle ne
//! peut pas faire reste noté, avec un message au journal, et sera réessayé à l'ouverture suivante.
//!
//! Un échec garde aussi la note quand l'état du fichier ou de la fiche n'est pas certain (partage perdu, réponse de la base
//! perdue) ; un refus net, fichier revenu, la raye. Une note peut donc être périmée quand elle est relue : un fichier qui appartient à une autre fiche
//! n'est pas touché, et une copie en double n'est supprimée que si une copie coupée l'a laissée (`files::copie_a_finir`).
//!
//! Application Windows : un partage ou un lecteur qui ne répond pas est essayé une seule fois, avec un délai, pour ne pas
//! bloquer l'ouverture ; et rien n'est touché tant que la base de ComicRack est ouverte en lecture seule.
//!
//! Une opération note tous ses déplacements en une fois ([`Lot`]), avant le premier : un déplacement pas encore commencé, ou
//! terminé, se reconnaît à ce que fichier et fiche sont d'accord.
//!
//! Tout se fait sous la garde d'édition ([`Biblio::prendre_edition`]) : un seul écrivain à la fois.

use crate::biblio::{Biblio, SourceBiblio};
use crate::edition::cible_de;
use crate::fichier::dossier_existe;
use comicrust_core::confinement::resoudre;
use comicrust_core::db::{DbConfig, ECRITURE_INTERROMPUE};
use comicrust_core::edit::files::{
    copie_a_finir, meme_contenu, meme_fichier, move_file, normalize_rename, provisoire, temoin,
};
use comicrust_core::edit::{rename_or_move, EditTarget, MoveReport};
use comicrust_core::library::LibraryBook;
use comicrust_core::missing::volume_root;
use comicrust_core::scanner::path_key;
use comicrust_core::store::StoreConfig;
use comicrust_core::Error;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Absent en temps normal.
pub const FICHIER: &str = "deplacements-en-cours.json";

/// Attente d'un lecteur ou d'un partage Windows (un disque de NAS peut avoir à redémarrer).
const DELAI_VOLUME: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct EnCours {
    /// Bibliothèque de la fiche ([`Biblio::source_des_notes`]). Absente d'une note d'une version antérieure, qui n'est
    /// pas réparée d'office.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<String>,
    livre: String,
    de: PathBuf,
    vers: PathBuf,
}

/// Notes du journal. `None` : il existe mais ne se lit pas en ce moment, ne pas le réécrire. Un journal abîmé est mis de
/// côté (`.illisible`).
fn lire(data: &Path) -> Option<Vec<EnCours>> {
    let chemin = data.join(FICHIER);
    let octets = match std::fs::read(&chemin) {
        Ok(o) => o,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        Err(e) => {
            eprintln!("{} : {e}", chemin.display());
            return None;
        }
    };
    match serde_json::from_slice(&octets) {
        Ok(l) => Some(l),
        Err(e) => {
            eprintln!("{} illisible, mis de côté : {e}", chemin.display());
            let cote = (1..)
                .map(|n| {
                    data.join(if n == 1 { format!("{FICHIER}.illisible") } else { format!("{FICHIER}.illisible{n}") })
                })
                .find(|c| !c.exists())?;
            std::fs::rename(&chemin, cote).ok().map(|()| Vec::new())
        }
    }
}

#[cfg(test)]
thread_local! {
    /// Écritures du journal par ce fil.
    pub(crate) static ECRITURES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Un journal impossible à écrire n'empêche pas l'opération : elle est seulement moins protégée d'une coupure.
fn ecrire(data: &Path, l: &[EnCours]) {
    #[cfg(test)]
    ECRITURES.set(ECRITURES.get() + 1);
    let chemin = data.join(FICHIER);
    let r = if l.is_empty() {
        match std::fs::remove_file(&chemin) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    } else {
        serde_json::to_vec_pretty(l).map_err(std::io::Error::other).and_then(|o| {
            std::fs::create_dir_all(data).and_then(|()| comicrust_core::atomic::ecrire_atomique(&chemin, &o))
        })
    };
    if let Err(e) = r {
        eprintln!("{} : {e}", chemin.display());
    }
}

/// Déplacements notés ensemble. Restent notés si [`Lot::fini`] n'est pas appelé.
#[must_use = "des déplacements dont la fin n'est pas notée seront repris à la prochaine ouverture"]
pub(crate) struct Lot {
    data: PathBuf,
    source: Option<String>,
    notes: Vec<EnCours>,
    /// Déplacements ratés sans retour possible : fichier et fiche ne sont pas d'accord.
    desaccords: Vec<EnCours>,
}

impl Lot {
    /// Note des déplacements `(livre, de, vers)`, sur le disque, avant d'en commencer aucun.
    pub fn noter<'a>(biblio: &Biblio, l: impl IntoIterator<Item = (&'a str, PathBuf, PathBuf)>) -> Self {
        let mut lot = Lot {
            data: biblio.data().to_path_buf(),
            source: biblio.source_des_notes(),
            notes: Vec::new(),
            desaccords: Vec::new(),
        };
        lot.ajouter(l.into_iter().map(|(livre, de, vers)| (livre.to_string(), de, vers)).collect());
        lot
    }

    fn ajouter(&mut self, l: Vec<(String, PathBuf, PathBuf)>) {
        let source = &self.source;
        let neuves = l.into_iter().map(|(livre, de, vers)| EnCours { source: source.clone(), livre, de, vers });
        let neuves: Vec<EnCours> = neuves.filter(|n| !self.notes.contains(n)).collect();
        if neuves.is_empty() {
            return;
        }
        if let Some(mut tout) = lire(&self.data) {
            tout.extend(neuves.iter().cloned());
            ecrire(&self.data, &tout);
        }
        self.notes.extend(neuves);
    }

    /// Un déplacement a échoué avec `erreur`. La note ne reste que si l'état est incertain : le fichier n'est pas à `de`
    /// (partage perdu compris), ou la base a peut-être enregistré.
    pub fn echec(&mut self, livre: &str, de: &Path, erreur: &str) {
        if erreur.contains(ECRITURE_INTERROMPUE) || !de.exists() {
            self.desaccord(livre);
        }
    }

    /// Le fichier de ce livre n'est peut-être pas où sa fiche le dit : à garder noté.
    pub fn desaccord(&mut self, livre: &str) {
        self.desaccords.extend(self.notes.iter().filter(|n| n.livre.eq_ignore_ascii_case(livre)).cloned());
    }

    /// [`rename_or_move`]. La note est faite ici si la destination n'est pas celle qui était prévue.
    pub fn deplacer(&mut self, cible: EditTarget<'_>, livre: &LibraryBook, vers: &Path) -> Result<MoveReport, Error> {
        let (de, vise) = trajet(livre, vers);
        self.ajouter(vec![(livre.id.clone(), de.clone(), vise)]);
        let r = rename_or_move(cible, livre, vers);
        if let Err(e) = &r {
            self.echec(&livre.id, &de, &e.to_string());
        }
        r
    }

    /// Fin de l'opération : fichiers et fiches sont d'accord, sauf [`Lot::desaccord`].
    pub fn fini(self) {
        if self.notes.is_empty() {
            return;
        }
        let faites: HashSet<&EnCours> = self.notes.iter().filter(|n| !self.desaccords.contains(n)).collect();
        let Some(mut tout) = lire(&self.data) else { return };
        tout.retain(|n| !faites.contains(n));
        ecrire(&self.data, &tout);
    }
}

/// Fichier d'un livre, et chemin que [`rename_or_move`] prendra vers `vers` (refusé, il ne déplacera rien).
pub(crate) fn trajet(livre: &LibraryBook, vers: &Path) -> (PathBuf, PathBuf) {
    let de = livre.file.as_deref().unwrap_or_default();
    let vise = normalize_rename(de, &vers.to_string_lossy()).map_or(vers.to_path_buf(), PathBuf::from);
    (PathBuf::from(de), vise)
}

/// Les deux écritures d'un même chemin : le dossier réel peut avoir une autre casse que celui de la fiche.
fn meme_chemin(a: &Path, b: &str) -> bool {
    a.to_str().is_some_and(|a| a == b || a.to_lowercase() == b.to_lowercase())
}

/// Racine d'un chemin de forme Windows : `Z:\` ou `\\SERVEUR\partage\`. `None` : autre chemin.
fn racine_windows(chemin: &Path) -> Option<PathBuf> {
    let texte = chemin.to_str()?;
    if texte.starts_with('/') && !texte.starts_with("//") {
        return None;
    }
    let racine = volume_root(texte)?;
    Some(format!("{}\\", racine.trim_end_matches('\\')).into())
}

/// `dossier` est-il `racine` ou dedans ? Casse ignorée pour un chemin Windows.
fn sous(dossier: &Path, racine: &Path) -> bool {
    let (d, r) = (path_key(&dossier.to_string_lossy()), path_key(&racine.to_string_lossy()));
    d == r || d.starts_with(&format!("{}/", r.trim_end_matches('/')))
}

/// Le disque de `fichier` est-il monté ? Son dossier doit exister, et la racine de bibliothèque dont il dépend contenir
/// quelque chose : un disque absent laisse en général un dossier vide, où il ne faut rien écrire.
fn disque_present(fichier: &Path, racines: &[PathBuf]) -> Result<(), String> {
    let dossier = fichier.parent().unwrap_or(fichier);
    if !dossier.is_dir() {
        return Err(format!("dossier absent, disque non monté ? {}", dossier.display()));
    }
    let rempli = |r: &Path| std::fs::read_dir(r).is_ok_and(|mut d| d.next().is_some());
    // Windows : un lecteur ou un partage absent ne laisse pas de dossier vide. Un dossier surveillé vidé par le déplacement
    // lui-même est normal.
    if racine_windows(dossier).is_some_and(|v| rempli(&v)) {
        return Ok(());
    }
    // Racines imbriquées : toutes doivent être là. Aucune connue : le dossier lui-même en tient lieu.
    let mut siennes: Vec<&Path> = racines.iter().map(PathBuf::as_path).filter(|r| sous(dossier, r)).collect();
    if siennes.is_empty() {
        siennes.push(dossier);
    }
    match siennes.iter().find(|r| !rempli(r)) {
        Some(r) => Err(format!("dossier vide, disque non monté ? {}", r.display())),
        None => Ok(()),
    }
}

/// Met le fichier de `n` là où la fiche le dit. `Ok(None)` : rien à faire. `pris` : ce fichier est-il celui d'un autre
/// livre ? `permis` : le compte a-t-il droit à ce chemin ? `interdit` : pourquoi aucun fichier ne doit être touché.
fn reprendre(
    n: &EnCours,
    fiche: &str,
    racines: &[PathBuf],
    pris: impl FnOnce(&Path) -> bool,
    permis: impl Fn(&Path) -> bool,
    interdit: impl FnOnce() -> Option<String>,
) -> Result<Option<String>, String> {
    let (attendu, autre) = match (meme_chemin(&n.de, fiche), meme_chemin(&n.vers, fiche)) {
        (true, false) => (&n.de, &n.vers),
        (false, true) => (&n.vers, &n.de),
        // Fiche changée depuis (ou simple changement de casse) : elle ne parle plus de ce déplacement.
        _ => return Ok(None),
    };
    if pris(autre) {
        // Note périmée : l'emplacement a servi à un autre livre depuis.
        return Ok(None);
    }
    if !permis(attendu) || !permis(autre) {
        return Err("chemin hors des dossiers autorisés".into());
    }
    let en_place = attendu.is_file();
    // Coupure entre la copie et la suppression de l'original (deux volumes), à l'aller ou au retour : une seule des deux
    // suffit. Une copie remise là par l'utilisateur n'est jamais supprimée.
    let deux = en_place && autre.is_file() && !meme_fichier(attendu, autre);
    let prouve = deux && (copie_a_finir(attendu, autre) || copie_a_finir(autre, attendu));
    let double = prouve && meme_contenu(attendu, autre).map_err(|e| e.to_string())?;
    if deux && !double {
        eprintln!("Déplacement interrompu : deux fichiers laissés, {} et {}", attendu.display(), autre.display());
    }
    let restes = [provisoire(attendu), provisoire(autre), temoin(attendu), temoin(autre)];
    let restes: Vec<PathBuf> = restes.into_iter().filter(|p| p.is_file()).collect();
    if en_place && !double && restes.is_empty() {
        return Ok(None);
    }
    if !en_place && !autre.is_file() {
        return Err(format!("introuvable à {} comme à {}", attendu.display(), autre.display()));
    }
    if let Some(m) = interdit() {
        return Err(format!("le fichier est à {}, la fiche le dit à {} : {m}", autre.display(), attendu.display()));
    }
    if !en_place {
        disque_present(attendu, racines)?;
    }
    // Le double avant son témoin : une nouvelle coupure ne perd pas la preuve.
    if double {
        std::fs::remove_file(autre).map_err(|e| format!("{} : {e}", autre.display()))?;
    }
    for p in restes {
        std::fs::remove_file(&p).map_err(|e| format!("{} : {e}", p.display()))?;
    }
    if double {
        return Ok(Some(format!("copie en double supprimée : {}", autre.display())));
    }
    if en_place {
        return Ok(None);
    }
    move_file(autre, attendu).map_err(|e| e.to_string())?;
    Ok(Some(format!("fichier remis à {}", attendu.display())))
}

impl Biblio {
    /// Nom stable de la bibliothèque ouverte, sans secret : une note ne vaut que pour elle.
    pub(crate) fn source_des_notes(&self) -> Option<String> {
        let mysql = |genre: &str, c: &DbConfig| format!("{genre}:{}:{}/{}", c.host.to_lowercase(), c.port, c.database);
        match self.source() {
            SourceBiblio::Autonome(StoreConfig::Sqlite(_) | StoreConfig::PortableSqlite) => Some("personnelle".into()),
            SourceBiblio::Autonome(StoreConfig::MySql(c)) => Some(mysql("comicrust", &c)),
            SourceBiblio::ComicrackMysql(c) => Some(mysql("comicrack", &c)),
            SourceBiblio::ComicrackXml | SourceBiblio::Aucune => None,
        }
    }

    /// Dossiers dont l'absence ou le vide veut dire « disque non monté ».
    fn racines_connues(&self) -> Vec<PathBuf> {
        let mut r = comicrust_core::confinement::racines();
        if let Some(c) = self.commune() {
            r.extend(c.source().table().lignes().iter().map(|l| l.dossier.clone()));
        }
        r.extend(self.dossiers().unwrap_or_default().into_iter().map(PathBuf::from));
        r
    }

    /// Pourquoi aucun fichier ne doit être touché par la réparation.
    pub(crate) fn motif_sans_reparation(&self) -> Option<String> {
        let proteges = self.motif_fichiers_proteges();
        // Application : base de ComicRack repassée en lecture seule depuis le déplacement. Le serveur a son propre motif.
        proteges
            .or_else(|| self.commune().is_none().then(|| cible_de(self).lecture_seule().map(String::from)).flatten())
    }

    /// Le compte a-t-il droit à ce chemin, qui peut ne pas exister ? Toujours vrai dans l'application Windows.
    fn chemin_permis(&self, chemin: &Path) -> bool {
        let p = self.perimetre();
        p.permis(chemin) || (!chemin.exists() && resoudre(chemin).is_some_and(|reel| p.admet(chemin, &reel)))
    }

    /// Termine les déplacements qu'un arrêt brutal a coupés, d'après la bibliothèque qui vient d'être chargée. Ce qui ne
    /// peut pas l'être reste noté, et le journal le dit.
    pub(crate) fn reprendre_deplacements(&self) {
        if !self.data().join(FICHIER).exists() {
            return;
        }
        // Une opération en cours : c'est la sienne.
        let Ok(_garde) = self.prendre_edition() else { return };
        let Some(source) = self.source_des_notes() else { return };
        let racines = self.racines_connues();
        let Some(notes) = lire(self.data()) else { return };
        let Ok(base) = self.base() else { return };
        let mut fichiers: HashMap<String, Vec<&str>> = HashMap::new();
        for b in &base.books {
            fichiers.entry(path_key(b.file.as_deref().unwrap_or_default())).or_default().push(&b.id);
        }
        let total = notes.len();
        let mut restes = Vec::new();
        let mut volumes: HashMap<PathBuf, bool> = HashMap::new();
        let mut repond = |chemin: &Path| {
            let Some(racine) = racine_windows(chemin) else { return true };
            *volumes.entry(racine.clone()).or_insert_with(|| dossier_existe(racine, DELAI_VOLUME))
        };
        for n in notes {
            if n.source.is_none() {
                eprintln!(
                    "Déplacement interrompu, noté par une version précédente : à vérifier à la main (livre {}, entre {} et {}).",
                    n.livre,
                    n.de.display(),
                    n.vers.display()
                );
            }
            // Autre bibliothèque, ou livre retiré.
            let fiche = self.livre(&n.livre).filter(|_| n.source.as_ref() == Some(&source)).and_then(|b| b.file);
            let Some(fiche) = fiche else {
                restes.push(n);
                continue;
            };
            if !repond(&n.de) || !repond(&n.vers) {
                eprintln!("Déplacement interrompu par un arrêt, disque absent : repris plus tard (livre {})", n.livre);
                restes.push(n);
                continue;
            }
            let pris = |f: &Path| {
                let livres = fichiers.get(&path_key(&f.to_string_lossy()));
                livres.is_some_and(|l| l.iter().any(|id| !id.eq_ignore_ascii_case(&n.livre)))
            };
            match reprendre(&n, &fiche, &racines, pris, |f| self.chemin_permis(f), || self.motif_sans_reparation()) {
                Ok(None) => {}
                Ok(Some(m)) => {
                    eprintln!("Déplacement interrompu par un arrêt, terminé : {m}");
                    self.etat_fichier(&n.livre);
                }
                Err(m) => {
                    eprintln!("Déplacement interrompu par un arrêt, à terminer (livre {}) : {m}", n.livre);
                    restes.push(n);
                }
            }
        }
        if restes.len() != total {
            ecrire(self.data(), &restes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use comicrust_core::edit::files::poser_temoin;

    fn reprendre(
        n: &EnCours,
        fiche: &str,
        racines: &[PathBuf],
        interdit: impl FnOnce() -> Option<String>,
    ) -> Result<Option<String>, String> {
        super::reprendre(n, fiche, racines, |_| false, |_| true, interdit)
    }

    #[test]
    fn la_fiche_fait_foi() {
        let t = tempfile::tempdir().unwrap();
        let (de, vers) = (t.path().join("Un/a.cbz"), t.path().join("Deux/b.cbz"));
        for d in ["Un", "Deux"] {
            std::fs::create_dir(t.path().join(d)).unwrap();
        }
        let racines = [t.path().to_path_buf()];
        let n = EnCours { source: None, livre: "x".into(), de: de.clone(), vers: vers.clone() };
        let vide = |a: bool, b: bool| {
            for (p, la) in [(&de, a), (&vers, b)] {
                let _ = std::fs::remove_file(p);
                if la {
                    std::fs::write(p, "contenu").unwrap();
                }
            }
        };
        let (fde, fvers) = (de.to_str().unwrap().to_uppercase(), vers.to_str().unwrap().to_string());
        // Coupé avant l'écriture de la fiche, puis après ; dans les deux sens.
        vide(false, true);
        assert!(reprendre(&n, &fde, &racines, || None).unwrap().is_some());
        assert!(de.is_file() && !vers.exists());
        assert!(reprendre(&n, &fde, &racines, || None).unwrap().is_none(), "déjà d'accord");
        assert!(reprendre(&n, &fvers, &racines, || None).unwrap().is_some());
        assert!(!de.exists() && vers.is_file());
        // Copie entre deux volumes terminée, original pas encore supprimé.
        vide(true, true);
        std::fs::write(provisoire(&vers), "con").unwrap();
        poser_temoin(&de, &vers).unwrap();
        assert!(reprendre(&n, &fde, &racines, || None).unwrap().unwrap().contains("double"));
        assert!(de.is_file() && !vers.exists() && !provisoire(&vers).exists() && !temoin(&de).exists());
        // Copie de retour coupée : l'original est du côté que la fiche ne dit pas.
        vide(true, true);
        poser_temoin(&vers, &de).unwrap();
        assert!(reprendre(&n, &fde, &racines, || None).unwrap().unwrap().contains("double"));
        assert!(de.is_file() && !vers.exists() && !temoin(&vers).exists());
        // Même contenu sans preuve que la copie vient d'ici (remise à la main) : gardée.
        vide(true, true);
        assert!(reprendre(&n, &fde, &racines, || None).unwrap().is_none() && de.is_file() && vers.is_file());
        poser_temoin(&de, &t.path().join("Deux/c.cbz")).unwrap();
        assert!(reprendre(&n, &fde, &racines, || None).unwrap().is_none() && vers.is_file(), "autre copie");
        // Deux fichiers différents, fiche qui parle d'ailleurs, plus rien : on ne touche à rien.
        vide(true, true);
        std::fs::write(&vers, "autre").unwrap();
        assert!(reprendre(&n, &fde, &racines, || None).unwrap().is_none() && vers.is_file());
        assert!(
            reprendre(&n, "/ailleurs/c.cbz", &racines, || None).unwrap().is_none() && vers.is_file() && de.is_file()
        );
        vide(false, false);
        assert!(reprendre(&n, &fde, &racines, || None).is_err());
    }

    /// Disque non monté : rien n'est écrit sous le point de montage, l'original reste.
    #[test]
    fn rien_sans_le_disque_ni_l_autorisation() {
        let t = tempfile::tempdir().unwrap();
        let (nas, local) = (t.path().join("nas"), t.path().join("local"));
        for d in [&nas, &local] {
            std::fs::create_dir(d).unwrap();
        }
        let autre = local.join("b.cbz");
        std::fs::write(&autre, "contenu").unwrap();
        let racines = [t.path().to_path_buf(), nas.clone()];
        // Dossier surveillé vide : refusé sauf sous Windows, où le lecteur juge (voir `dossier_vide_par_le_deplacement`).
        let absents = [nas.join("Serie/a.cbz"), nas.join("a.cbz")];
        for attendu in absents.iter().take(if cfg!(windows) { 1 } else { 2 }) {
            let n = EnCours { source: None, livre: "x".into(), de: attendu.clone(), vers: autre.clone() };
            let fiche = attendu.to_str().unwrap();
            let e = reprendre(&n, fiche, &racines, || None).unwrap_err();
            assert!(e.contains("disque non monté"), "{e}");
            assert!(autre.is_file() && std::fs::read_dir(&nas).unwrap().count() == 0);
        }
        // Monté.
        std::fs::create_dir(nas.join("Serie")).unwrap();
        let n = EnCours { source: None, livre: "x".into(), de: nas.join("Serie/a.cbz"), vers: autre.clone() };
        let fiche = n.de.to_str().unwrap().to_string();
        let e = reprendre(&n, &fiche, &racines, || Some("lecture seule".into())).unwrap_err();
        assert!(e.contains("lecture seule") && autre.is_file() && !n.de.exists(), "{e}");
        assert!(reprendre(&n, &fiche, &racines, || None).unwrap().is_some());
        assert!(n.de.is_file() && !autre.exists());
    }

    #[test]
    fn chemins_windows() {
        let racine = |c: &str| racine_windows(Path::new(c)).map(|p| p.display().to_string());
        assert_eq!(racine(r"\\SERVEUR\partage\Un\a.cbz").as_deref(), Some(r"\\SERVEUR\partage\"));
        assert_eq!(racine(r"z:\Un\a.cbz").as_deref(), Some(r"Z:\"));
        assert_eq!(racine("/bd/Un/a.cbz"), None);
        let dans = |d: &str, r: &str| sous(Path::new(d), Path::new(r));
        assert!(dans(r"\\serveur\Partage\BD\Un", r"\\SERVEUR\partage\bd"));
        assert!(dans(r"Z:\BD", "z:/bd/") && dans(r"Z:\BD", r"Z:\") && dans("/bd/Un", "/") && dans("/bd", "/bd"));
        assert!(!dans(r"Z:\BD2\Un", r"Z:\BD") && !dans(r"Y:\BD", r"Z:\"));
    }

    /// Partage qui ne répond pas à l'ouverture : la note reste, même si le fichier est en place (l'autre copie est peut-être
    /// sur ce partage).
    #[test]
    fn partage_absent_a_l_ouverture() {
        use comicrust_core::store::{Store, SQLITE_FILE_NAME};
        let t = tempfile::tempdir().unwrap();
        let local = t.path().join("a.cbz");
        std::fs::write(&local, "contenu").unwrap();
        let loin = r"\\127.0.0.1\comicrust-partage-absent\Un\a.cbz";
        let fiche = LibraryBook { id: "x".into(), file: Some(local.display().to_string()), ..Default::default() };
        let base = StoreConfig::Sqlite(t.path().join("data").join(SQLITE_FILE_NAME));
        std::fs::create_dir(t.path().join("data")).unwrap();
        Store::open(&base).unwrap().upsert(&[fiche]).unwrap();
        crate::reglages::modifier(&t.path().join("data"), |r| r.mode = Some(crate::reglages::Mode::Autonome)).unwrap();
        let b = Biblio::nouvelle(t.path().join("data"));
        let n = EnCours { source: Some("personnelle".into()), livre: "x".into(), de: loin.into(), vers: local.clone() };
        ecrire(b.data(), std::slice::from_ref(&n));
        b.ouvrir().unwrap();
        assert_eq!(lire(b.data()).unwrap(), [n]);
        assert!(local.is_file());
    }

    /// Windows, sans dossier surveillé connu (base de ComicRack) : le dossier que le déplacement a vidé n'est pas pris pour
    /// un disque absent.
    #[cfg(windows)]
    #[test]
    fn dossier_vide_par_le_deplacement() {
        let t = tempfile::tempdir().unwrap();
        let (de, vers) = (t.path().join("Un").join("a.cbz"), t.path().join("b.cbz"));
        std::fs::create_dir(t.path().join("Un")).unwrap();
        std::fs::write(&vers, "contenu").unwrap();
        let n = EnCours { source: None, livre: "x".into(), de: de.clone(), vers: vers.clone() };
        assert!(reprendre(&n, de.to_str().unwrap(), &[], || None).unwrap().is_some());
        assert!(de.is_file() && !vers.exists());
    }

    /// Compte limité à un dossier (serveur) : rien n'est pris ni posé ailleurs, la note reste.
    #[cfg(unix)]
    #[test]
    fn rien_hors_des_dossiers_du_compte() {
        use comicrust_core::confinement::Perimetre;
        use comicrust_core::store::{Store, SQLITE_FILE_NAME};
        let t = tempfile::tempdir().unwrap();
        let r = t.path().canonicalize().unwrap();
        let (a_lui, ailleurs, data) = (r.join("a_lui"), r.join("ailleurs"), r.join("data"));
        for d in [&a_lui, &ailleurs, &data] {
            std::fs::create_dir(d).unwrap();
        }
        std::fs::write(a_lui.join("autre.txt"), "").unwrap();
        let de = a_lui.join("a.cbz");
        let fiche = LibraryBook { id: "x".into(), file: Some(de.display().to_string()), ..Default::default() };
        Store::open(&StoreConfig::Sqlite(data.join(SQLITE_FILE_NAME))).unwrap().upsert(&[fiche]).unwrap();
        crate::reglages::modifier(&data, |r| r.mode = Some(crate::reglages::Mode::Autonome)).unwrap();
        for (vers, repare) in [(ailleurs.join("a.cbz"), false), (a_lui.join("b.cbz"), true)] {
            std::fs::write(&vers, "contenu").unwrap();
            let perimetre = Perimetre::restreint(vec![a_lui.clone()], None, Vec::new());
            let b = Biblio::nouvelle(data.clone()).avec_perimetre(perimetre);
            let n =
                EnCours { source: Some("personnelle".into()), livre: "x".into(), de: de.clone(), vers: vers.clone() };
            ecrire(&data, &[n]);
            b.ouvrir().unwrap();
            assert_eq!((de.is_file(), vers.is_file()), (repare, !repare));
            assert_eq!(lire(&data).unwrap().is_empty(), repare);
        }
    }

    /// Journal abîmé : mis de côté. Journal qui ne se lit pas : laissé tel quel.
    #[test]
    fn journal_illisible_jamais_ecrase() {
        let t = tempfile::tempdir().unwrap();
        let b = Biblio::nouvelle(t.path().to_path_buf());
        let journal = t.path().join(FICHIER);
        let un = || [("1", PathBuf::from("/a"), PathBuf::from("/b"))];
        for (n, cote) in ["", "2"].iter().enumerate() {
            std::fs::write(&journal, format!("[{{abîmé {n}")).unwrap();
            Lot::noter(&b, un()).fini();
            let garde = std::fs::read_to_string(t.path().join(format!("{FICHIER}.illisible{cote}"))).unwrap();
            assert_eq!(garde, format!("[{{abîmé {n}"));
            assert!(!journal.exists());
        }
        std::fs::create_dir(&journal).unwrap();
        assert!(lire(t.path()).is_none());
        Lot::noter(&b, un()).fini();
        assert!(journal.is_dir());
    }

    /// Un dossier surveillé que le déplacement a vidé.
    #[cfg(windows)]
    #[test]
    fn dossier_surveille_vide_par_le_deplacement() {
        let t = tempfile::tempdir().unwrap();
        let un = t.path().join("Un");
        std::fs::create_dir(&un).unwrap();
        assert!(disque_present(&un.join("a.cbz"), std::slice::from_ref(&un)).is_ok());
    }

    #[test]
    fn journal_raye_a_la_fin() {
        let t = tempfile::tempdir().unwrap();
        let b = Biblio::nouvelle(t.path().to_path_buf());
        let un = |l: &'static str| (l, PathBuf::from("/a"), PathBuf::from("/b"));
        let notes = || lire(t.path()).unwrap().iter().map(|n| n.livre.clone()).collect::<Vec<_>>();
        let (a, mut c) = (Lot::noter(&b, [un("1"), un("2")]), Lot::noter(&b, [un("3"), un("4")]));
        assert_eq!(notes(), ["1", "2", "3", "4"]);
        a.fini();
        assert_eq!(notes(), ["3", "4"]);
        c.desaccord("4");
        c.fini();
        assert_eq!(notes(), ["4"], "seul le désaccord reste");
        Lot::noter(&b, []).fini();
        assert_eq!(notes(), ["4"]);
    }
}
