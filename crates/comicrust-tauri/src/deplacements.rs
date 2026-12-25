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
//! Une opération note tous ses déplacements en une fois ([`Lot`]), avant le premier : un déplacement pas encore commencé, ou
//! terminé, se reconnaît à ce que fichier et fiche sont d'accord.
//!
//! Tout se fait sous la garde d'édition ([`Biblio::prendre_edition`]) : un seul écrivain à la fois.

use crate::biblio::{Biblio, SourceBiblio};
use comicrust_core::db::DbConfig;
use comicrust_core::edit::files::{meme_contenu, meme_fichier, move_file, normalize_rename, provisoire};
use comicrust_core::edit::{rename_or_move, EditTarget, MoveReport};
use comicrust_core::library::LibraryBook;
use comicrust_core::store::StoreConfig;
use comicrust_core::Error;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Absent en temps normal.
pub const FICHIER: &str = "deplacements-en-cours.json";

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

fn lire(data: &Path) -> Vec<EnCours> {
    let chemin = data.join(FICHIER);
    match std::fs::read(&chemin) {
        Ok(o) => serde_json::from_slice(&o).unwrap_or_else(|e| {
            eprintln!("{} illisible : {e}", chemin.display());
            Vec::new()
        }),
        Err(_) => Vec::new(),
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
        let mut tout = lire(&self.data);
        tout.extend(neuves.iter().cloned());
        ecrire(&self.data, &tout);
        self.notes.extend(neuves);
    }

    /// Le fichier de ce livre n'est pas revenu où sa fiche le dit : à garder noté.
    pub fn desaccord(&mut self, livre: &str) {
        self.desaccords.extend(self.notes.iter().filter(|n| n.livre.eq_ignore_ascii_case(livre)).cloned());
    }

    /// [`rename_or_move`]. La note est faite ici si la destination n'est pas celle qui était prévue.
    pub fn deplacer(&mut self, cible: EditTarget<'_>, livre: &LibraryBook, vers: &Path) -> Result<MoveReport, Error> {
        let (de, vise) = trajet(livre, vers);
        self.ajouter(vec![(livre.id.clone(), de.clone(), vise.clone())]);
        let r = rename_or_move(cible, livre, vers);
        // Échec : le fichier est normalement revenu.
        if r.is_err() && !de.exists() && vise.exists() {
            self.desaccord(&livre.id);
        }
        r
    }

    /// Fin de l'opération : fichiers et fiches sont d'accord, sauf [`Lot::desaccord`].
    pub fn fini(self) {
        if self.notes.is_empty() {
            return;
        }
        let faites: HashSet<&EnCours> = self.notes.iter().filter(|n| !self.desaccords.contains(n)).collect();
        let mut tout = lire(&self.data);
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

/// Le disque de `fichier` est-il monté ? Son dossier doit exister, et la racine de bibliothèque dont il dépend contenir
/// quelque chose : un disque absent laisse en général un dossier vide, où il ne faut rien écrire.
fn disque_present(fichier: &Path, racines: &[PathBuf]) -> Result<(), String> {
    let dossier = fichier.parent().unwrap_or(fichier);
    if !dossier.is_dir() {
        return Err(format!("dossier absent, disque non monté ? {}", dossier.display()));
    }
    // Racines imbriquées : toutes doivent être là. Aucune connue : le dossier lui-même en tient lieu.
    let mut siennes: Vec<&Path> = racines.iter().map(PathBuf::as_path).filter(|r| dossier.starts_with(r)).collect();
    if siennes.is_empty() {
        siennes.push(dossier);
    }
    match siennes.iter().find(|r| !std::fs::read_dir(r).is_ok_and(|mut d| d.next().is_some())) {
        Some(r) => Err(format!("dossier vide, disque non monté ? {}", r.display())),
        None => Ok(()),
    }
}

/// Met le fichier de `n` là où la fiche le dit. `Ok(None)` : rien à faire. `interdit` : pourquoi aucun fichier ne doit être
/// touché.
fn reprendre(
    n: &EnCours,
    fiche: &str,
    racines: &[PathBuf],
    interdit: impl FnOnce() -> Option<String>,
) -> Result<Option<String>, String> {
    let (attendu, autre) = match (meme_chemin(&n.de, fiche), meme_chemin(&n.vers, fiche)) {
        (true, false) => (&n.de, &n.vers),
        (false, true) => (&n.vers, &n.de),
        // Fiche changée depuis (ou simple changement de casse) : elle ne parle plus de ce déplacement.
        _ => return Ok(None),
    };
    let en_place = attendu.is_file();
    let restes: Vec<PathBuf> = [attendu, autre].map(|c| provisoire(c)).into_iter().filter(|p| p.is_file()).collect();
    // Coupure entre la copie et la suppression de l'original (deux volumes) : une seule des deux suffit.
    let double = en_place && autre.is_file() && !meme_fichier(attendu, autre);
    let double = double && meme_contenu(attendu, autre).map_err(|e| e.to_string())?;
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
    for p in restes {
        std::fs::remove_file(&p).map_err(|e| format!("{} : {e}", p.display()))?;
    }
    if double {
        std::fs::remove_file(autre).map_err(|e| format!("{} : {e}", autre.display()))?;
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
        let notes = lire(self.data());
        let total = notes.len();
        let mut restes = Vec::new();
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
            match reprendre(&n, &fiche, &racines, || self.motif_fichiers_proteges()) {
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
        assert!(reprendre(&n, &fde, &racines, || None).unwrap().unwrap().contains("double"));
        assert!(de.is_file() && !vers.exists() && !provisoire(&vers).exists());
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
        for attendu in [nas.join("Serie/a.cbz"), nas.join("a.cbz")] {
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
    fn journal_raye_a_la_fin() {
        let t = tempfile::tempdir().unwrap();
        let b = Biblio::nouvelle(t.path().to_path_buf());
        let un = |l: &'static str| (l, PathBuf::from("/a"), PathBuf::from("/b"));
        let notes = || lire(t.path()).iter().map(|n| n.livre.clone()).collect::<Vec<_>>();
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
