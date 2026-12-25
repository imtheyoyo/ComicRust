//! Bac à sable de chemins (`docs/docker/API.md`, section 8) : **tout** chemin reçu du réseau passe
//! par [`Bac::verifier`], qui rend le chemin canonique (liens symboliques résolus) à utiliser à la
//! place de la saisie.
//!
//! Chaque compte a le sien ([`Bac::administrateur`], [`Bac::pour_compte`]). Ce qu'un compte peut lire
//! est décidé par le [`Perimetre`] du bac, le même objet que celui donné à ses services.

use crate::Erreur;
use comicrust_core::confinement::{resoudre, Perimetre};
use serde::Serialize;
use std::path::{Component, Path, PathBuf};

/// Usage voulu du chemin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Racines de bibliothèque et d'extraction.
    Lecture,
    /// Racine d'extraction seulement.
    Ecriture,
}

/// Nature d'une racine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Genre {
    Bibliotheque,
    Extraction,
    /// Dossier de travail des scripts d'un compte ([`Bac::pour_scripts`]).
    Travail,
}

/// Racine d'un compte : dossier déclaré par l'administrateur, ou partagé avec ce compte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Racine {
    pub chemin: String,
    pub genre: Genre,
    pub ecriture: bool,
    pub libelle: String,
}

/// Ensemble des racines.
#[derive(Debug, Clone)]
pub struct Bac {
    /// (chemin configuré, écriture permise).
    racines: Vec<(PathBuf, bool)>,
    perimetre: Perimetre,
    /// Bac d'un choix de chemin fait pour un script ; vrai si les scripts peuvent écrire dans la bibliothèque.
    scripts: Option<bool>,
}

/// Texte d'une saisie, nettoyé comme le font les commandes (espaces et guillemets).
pub fn nettoyer(saisie: &str) -> &str {
    saisie.trim().trim_matches('"').trim()
}

fn refus() -> Erreur {
    // Même texte que le fichier existe ou non : rien n'est révélé hors des racines.
    Erreur::refus("Chemin refusé : il n'est pas dans un dossier autorisé.")
}

impl Bac {
    /// `bibliotheques` en lecture seule, `extraction` en écriture. `data` (comptes et profils) ne
    /// doit recouper aucune racine.
    pub fn nouveau(bibliotheques: &[PathBuf], extraction: &Path, data: &Path) -> Result<Bac, String> {
        let racines: Vec<(PathBuf, bool)> = bibliotheques
            .iter()
            .map(|p| (p.clone(), false))
            .chain(std::iter::once((extraction.to_path_buf(), true)))
            .collect();
        let data = data.canonicalize().unwrap_or_else(|_| data.to_path_buf());
        for (r, _) in &racines {
            if !r.is_absolute() {
                return Err(format!("racine non absolue : {}", r.display()));
            }
            let c = r.canonicalize().unwrap_or_else(|_| r.clone());
            if c.starts_with(&data) || data.starts_with(&c) {
                return Err(format!(
                    "le dossier de données ({}) et la racine {} se recoupent : les séparer",
                    data.display(),
                    r.display()
                ));
            }
        }
        Ok(Bac { racines, perimetre: Perimetre::illimite(), scripts: None })
    }

    /// Bac d'un administrateur : toutes les racines (révocable séparément).
    pub fn administrateur(&self) -> Bac {
        Bac { racines: self.racines.clone(), perimetre: Perimetre::illimite(), scripts: None }
    }

    /// Dossiers qu'un script peut employer, pour le choix d'un chemin par un administrateur : la bibliothèque et le
    /// dossier de travail du compte, jamais l'extraction.
    pub fn pour_scripts(&self, travail: &Path, ecriture: bool) -> Bac {
        let mut racines: Vec<(PathBuf, bool)> = self.racines.iter().filter(|r| !r.1).cloned().collect();
        racines.push((travail.to_path_buf(), true));
        Bac { racines, perimetre: Perimetre::illimite(), scripts: Some(ecriture) }
    }

    /// Bac d'un compte limité à `dossiers` (chemins canoniques enregistrés) et à son dossier
    /// d'extraction. Un dossier qui n'est plus dans une racine de bibliothèque est ignoré ; sans
    /// aucun dossier, le compte n'a accès à rien, extraction comprise.
    pub fn pour_compte(&self, dossiers: &[String], extraction: Option<PathBuf>) -> Bac {
        let resolues: Vec<(PathBuf, bool)> =
            self.racines.iter().filter_map(|(p, e)| Some((resoudre(p)?, *e))).collect();
        let dossiers: Vec<PathBuf> = dossiers
            .iter()
            .map(PathBuf::from)
            .filter(|d| !d.components().any(|c| c == Component::ParentDir))
            .filter(|d| racine_de(&resolues, d) == Some(false))
            .collect();
        let extraction = extraction.filter(|_| !dossiers.is_empty());
        let exclus = resolues.into_iter().filter(|r| r.1).map(|r| r.0).collect();
        let racines =
            dossiers.iter().map(|d| (d.clone(), false)).chain(extraction.iter().map(|e| (e.clone(), true))).collect();
        Bac { racines, perimetre: Perimetre::restreint(dossiers, extraction, exclus), scripts: None }
    }

    pub fn perimetre(&self) -> &Perimetre {
        &self.perimetre
    }

    /// Dossier qu'un administrateur veut partager : existant, dans une racine de bibliothèque.
    pub fn verifier_partageable(&self, saisie: &str) -> Result<String, Erreur> {
        let c = self.verifier(saisie, Mode::Lecture)?;
        if racine_de(&self.canoniques(), &c) != Some(false) || !c.is_dir() {
            return Err(refus());
        }
        c.into_os_string().into_string().map_err(|_| refus())
    }

    /// Racines canoniques présentes sur le disque.
    fn canoniques(&self) -> Vec<(PathBuf, bool)> {
        self.racines
            .iter()
            .filter_map(|(p, e)| p.canonicalize().ok().map(|c| (p, c, *e)))
            .filter(|(p, c, _)| self.perimetre.admet(p, c))
            .map(|(_, c, e)| (c, e))
            .collect()
    }

    /// Racines annoncées au front.
    pub fn racines(&self) -> Vec<Racine> {
        self.canoniques()
            .into_iter()
            .filter_map(|(c, ecriture)| {
                let chemin = c.to_str()?.to_string();
                let libelle = c.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| chemin.clone());
                let genre = match (ecriture, self.scripts) {
                    (false, _) => Genre::Bibliotheque,
                    (true, None) => Genre::Extraction,
                    (true, Some(_)) => Genre::Travail,
                };
                let libelle = if genre == Genre::Travail { "Dossier de travail des scripts".into() } else { libelle };
                let ecriture = ecriture || self.scripts == Some(true);
                Some(Racine { chemin, genre, ecriture, libelle })
            })
            .collect()
    }

    /// `ecrit`, dont `canonique` est la forme résolue, est-il permis en `mode` ?
    fn autorise(&self, ecrit: &Path, canonique: &Path, mode: Mode) -> bool {
        let ecriture = if self.perimetre.est_restreint() {
            self.perimetre.racine_admise(ecrit, canonique)
        } else {
            racine_de(&self.canoniques(), canonique)
        };
        ecriture.is_some_and(|ecriture| mode == Mode::Lecture || ecriture)
    }

    /// Le chemin, tel qu'écrit, est-il sous une racine ? Contrôlé avant tout accès à ce chemin : ni la
    /// réponse ni sa durée ne disent ce qui existe ailleurs.
    fn ecrit_dedans(&self, chemin: &Path) -> bool {
        if self.perimetre.est_restreint() {
            return self.perimetre.ecrit_permis(chemin);
        }
        self.racines.iter().any(|(r, _)| chemin.starts_with(r))
            || self.canoniques().iter().any(|(r, _)| chemin.starts_with(r))
    }

    /// Vérifie une saisie et rend le chemin canonique. La cible peut ne pas exister (écriture, ou
    /// fichier absent que la commande signalera) : la partie existante est alors canonicalisée.
    pub fn verifier(&self, saisie: &str, mode: Mode) -> Result<PathBuf, Erreur> {
        let texte = nettoyer(saisie);
        let chemin = Path::new(texte);
        if texte.contains('\0') || !chemin.is_absolute() || chemin.components().any(|c| c == Component::ParentDir) {
            return Err(refus());
        }
        if !self.ecrit_dedans(chemin) {
            return Err(refus());
        }
        let canonique = resoudre(chemin).ok_or_else(refus)?;
        // La commande nettoie à nouveau la chaîne reçue : elle ne doit pas changer.
        if canonique.to_str().is_none_or(|s| nettoyer(s) != s) {
            return Err(refus());
        }
        if self.autorise(chemin, &canonique, mode) {
            Ok(canonique)
        } else {
            Err(refus())
        }
    }

    /// Comme [`Bac::verifier`], rend une chaîne (argument de commande).
    pub fn verifier_texte(&self, saisie: &str, mode: Mode) -> Result<String, Erreur> {
        self.verifier(saisie, mode)?.into_os_string().into_string().map_err(|_| refus())
    }

    /// Fichier d'un livre de la base (déjà enregistré, peut-être devenu un lien vers l'extérieur).
    /// Un dossier d'images est refusé s'il contient un lien sortant des racines.
    pub fn verifier_livre(&self, fichier: &str) -> Result<PathBuf, Erreur> {
        let c = self.verifier(fichier, Mode::Lecture)?;
        if c.is_dir() {
            self.verifier_contenu(&c)?;
        }
        Ok(c)
    }

    /// Refuse un dossier contenant (au premier niveau, comme le lecteur) un lien vers l'extérieur.
    pub fn verifier_contenu(&self, dossier: &Path) -> Result<(), Erreur> {
        let entrees = std::fs::read_dir(dossier).map_err(|_| refus())?;
        for e in entrees.flatten() {
            if e.file_type().is_ok_and(|t| t.is_symlink()) {
                let cible = e.path().canonicalize().map_err(|_| refus())?;
                if !self.autorise(&cible, &cible, Mode::Lecture) {
                    return Err(refus());
                }
            }
        }
        Ok(())
    }
}

/// Écriture permise dans la racine la plus précise contenant `canonique` (`None` : aucune).
fn racine_de(racines: &[(PathBuf, bool)], canonique: &Path) -> Option<bool> {
    racines
        .iter()
        .filter(|(r, _)| canonique.starts_with(r))
        // À profondeur égale (même dossier déclaré deux fois), la lecture seule l'emporte.
        .max_by_key(|(r, e)| (r.components().count(), !*e))
        .map(|(_, e)| *e)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn decor() -> (tempfile::TempDir, Bac) {
        let t = tempfile::tempdir().unwrap();
        for d in ["bd", "extraction", "data", "dehors", "bd-voisin"] {
            std::fs::create_dir(t.path().join(d)).unwrap();
        }
        std::fs::write(t.path().join("dehors/secret.cbz"), "x").unwrap();
        std::fs::write(t.path().join("bd/a.cbz"), "x").unwrap();
        let bac = Bac::nouveau(&[t.path().join("bd")], &t.path().join("extraction"), &t.path().join("data")).unwrap();
        (t, bac)
    }

    #[test]
    fn modes_et_sorties() {
        let (t, bac) = decor();
        let p = |s: &str| format!("{}/{s}", t.path().display());
        assert!(bac.verifier(&p("bd/a.cbz"), Mode::Lecture).is_ok());
        assert!(bac.verifier(&p("bd/a.cbz"), Mode::Ecriture).is_err());
        assert!(bac.verifier(&p("extraction/neuf/sous"), Mode::Ecriture).is_ok());
        for mauvais in ["dehors/secret.cbz", "bd/../dehors/secret.cbz", "bd-voisin", "data", "dehors/absent"] {
            assert_eq!(bac.verifier(&p(mauvais), Mode::Lecture).unwrap_err().statut, 403, "{mauvais}");
        }
        assert!(bac.verifier("", Mode::Lecture).is_err());
        assert!(bac.verifier("bd/a.cbz", Mode::Lecture).is_err());
        assert!(bac.verifier("/etc/passwd", Mode::Lecture).is_err());
        assert!(bac.verifier(&format!("  \"{}\" ", p("dehors/secret.cbz")), Mode::Lecture).is_err());
    }

    #[test]
    fn liens_symboliques() {
        let (t, bac) = decor();
        let p = |s: &str| format!("{}/{s}", t.path().display());
        symlink(t.path().join("dehors"), t.path().join("bd/lien")).unwrap();
        symlink(t.path().join("dehors/absent"), t.path().join("extraction/casse")).unwrap();
        symlink(t.path().join("bd"), t.path().join("extraction/vers-bd")).unwrap();
        assert!(bac.verifier(&p("bd/lien/secret.cbz"), Mode::Lecture).is_err());
        assert!(bac.verifier(&p("bd/lien/nouveau"), Mode::Lecture).is_err());
        assert!(bac.verifier(&p("extraction/casse"), Mode::Ecriture).is_err());
        assert!(bac.verifier(&p("extraction/casse/x"), Mode::Ecriture).is_err());
        assert!(bac.verifier(&p("extraction/vers-bd/x"), Mode::Ecriture).is_err());
        assert!(bac.verifier_contenu(&t.path().join("bd")).is_err());
    }

    #[test]
    fn racines_qui_recoupent_les_donnees() {
        let t = tempfile::tempdir().unwrap();
        assert!(Bac::nouveau(&[t.path().into()], &t.path().join("e"), &t.path().join("data")).is_err());
    }

    #[test]
    fn bac_d_un_compte() {
        let t = tempfile::tempdir().unwrap();
        let p = |s: &str| t.path().canonicalize().unwrap().join(s).to_str().unwrap().to_string();
        for d in ["bd/A/sous", "bd/AB", "bd/B", "bd/ex/lea", "bd/ex/tom", "data"] {
            std::fs::create_dir_all(t.path().join(d)).unwrap();
        }
        symlink(t.path().join("bd/B"), t.path().join("bd/A/lien")).unwrap();
        // Cas le plus défavorable : l'extraction est à l'intérieur de la bibliothèque.
        let general = Bac::nouveau(&[t.path().join("bd")], &t.path().join("bd/ex"), &t.path().join("data")).unwrap();
        assert_eq!(general.verifier_partageable(&p("bd/A/lien")).unwrap(), p("bd/B"));
        // Refusé d'après le chemin écrit, avant tout accès au disque, même si un lien mène dans la bibliothèque.
        symlink(t.path().join("bd/A"), t.path().join("dehors")).unwrap();
        assert_eq!(general.verifier(&p("dehors/sous"), Mode::Lecture), Err(refus()));
        assert!(general.verifier_partageable(&p("bd")).is_ok());
        for non in ["bd/ex", "bd/ex/tom", "data", "bd/absent", "bd/../data", "bd/B/../../data"] {
            assert_eq!(general.verifier_partageable(&p(non)).unwrap_err().statut, 403, "{non}");
        }

        let bac = general.pour_compte(&[p("bd/A"), p("data"), p("bd/ex/tom")], Some(p("bd/ex/lea").into()));
        assert_eq!(bac.racines().iter().map(|r| r.chemin.clone()).collect::<Vec<_>>(), [p("bd/A"), p("bd/ex/lea")]);
        for oui in ["bd/A", "bd/A/sous", "bd/A/absent", "bd/ex/lea"] {
            assert!(bac.verifier(&p(oui), Mode::Lecture).is_ok(), "{oui}");
        }
        for non in ["bd", "bd/AB", "bd/B", "bd/A/lien", "bd/A/lien/x", "bd/A/../B", "bd/ex", "bd/ex/tom", "data"] {
            assert_eq!(bac.verifier(&p(non), Mode::Lecture), Err(refus()), "{non}");
        }
        assert!(bac.verifier(&p("bd/A/x"), Mode::Ecriture).is_err());
        assert!(bac.verifier(&p("bd/ex/lea/x"), Mode::Ecriture).is_ok());
        bac.perimetre().revoquer();
        assert!(bac.verifier(&p("bd/A"), Mode::Lecture).is_err() && bac.racines().is_empty());

        // Toute la bibliothèque : l'extraction des autres reste fermée.
        let bac = general.pour_compte(&[p("bd")], Some(p("bd/ex/lea").into()));
        assert!(
            bac.verifier(&p("bd/B"), Mode::Lecture).is_ok() && bac.verifier(&p("bd/ex/tom"), Mode::Lecture).is_err()
        );
        assert!(bac.verifier(&p("bd/ex/lea"), Mode::Ecriture).is_ok());
        // Sans dossier : rien, pas même l'extraction.
        assert!(general.pour_compte(&[], Some(p("bd/ex/lea").into())).racines().is_empty());
    }
}
