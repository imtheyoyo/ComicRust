//! Règles des scripts d'un compte : où ils sont, comment les lancer, quels fichiers ils peuvent faire modifier,
//! et leurs réglages secrets.

use super::lanceur::Politique;
use super::maj::Lot;
use super::ServiceScripts;
use crate::bac::{Bac, Genre, Mode};
use crate::base_commune::secret::Destinataire;
use comicrust_core::scripting::{Lanceur, ScriptEntry};
use comicrust_tauri::scripts::encadrement::{DossierScripts, Encadrement, Lancement};
use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use unicode_normalization::UnicodeNormalization;

/// Scripts fournis qui ne servent qu'à modifier, renommer ou déplacer des fichiers (`#@Key`).
pub const MODIFIENT_DES_FICHIERS: &[&str] = &[
    "convertir-webp",
    "library-organizer",
    "library-organizer-quick",
    "library-organizer-annuler",
    "library-organizer-dossiers-vides",
    "ranger-fichiers",
];

/// Début du nom des fichiers provisoires des scripts, suivi d'un nombre aléatoire propre à l'exécution.
const PROVISOIRE: &str = ".comicrust-provisoire-";

/// Attente d'une réponse dans l'interface.
const ATTENTE_REPONSE: Duration = Duration::from_secs(30 * 60);

pub struct ReglesCompte {
    pub service: Arc<ServiceScripts>,
    pub bac: Bac,
    /// Dossier de données du compte.
    pub profil: PathBuf,
}

/// Nom sans la casse ni la façon de composer les accents.
fn cle(nom: &str) -> String {
    nom.nfc().collect::<String>().to_lowercase()
}

/// Écriture permise par le système de fichiers ? `Err` : la raison.
fn inscriptible(dossier: &Path) -> Result<(), String> {
    let c = std::ffi::CString::new(dossier.as_os_str().as_bytes()).map_err(|_| "chemin invalide".to_string())?;
    // SAFETY : chaîne C valide pendant l'appel.
    if unsafe { libc::access(c.as_ptr(), libc::W_OK) } == 0 {
        return Ok(());
    }
    let e = std::io::Error::last_os_error();
    Err(match e.raw_os_error() {
        Some(libc::EROFS) => {
            format!("Le dossier {} est relié au serveur en lecture seule.", dossier.display())
        }
        Some(libc::EACCES) => {
            format!("Le serveur n'a pas le droit d'écrire dans le dossier {}.", dossier.display())
        }
        _ => format!("Le serveur ne peut pas écrire dans le dossier {} : {e}", dossier.display()),
    })
}

/// Ce que contient `dossier` sous le nom `nom` : le nom exact, sinon le seul qui ne diffère que par la casse ou les
/// accents. `Ok(None)` : rien.
fn nom_present(dossier: &Path, nom: &str) -> Result<Option<String>, String> {
    if dossier.join(nom).symlink_metadata().is_ok() {
        return Ok(Some(nom.to_string()));
    }
    let voulu = cle(nom);
    let lecture = std::fs::read_dir(dossier).map_err(|e| format!("{} illisible : {e}", dossier.display()))?;
    let mut memes = lecture.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| cle(n) == voulu);
    match (memes.next(), memes.next()) {
        (Some(a), Some(b)) => Err(format!("« {a} » et « {b} » ne diffèrent que par la casse : renommer l'un des deux")),
        (un, _) => Ok(un),
    }
}

impl ReglesCompte {
    /// Racines de bibliothèque, canoniques.
    fn racines(&self) -> Vec<PathBuf> {
        let biblio = self.bac.racines().into_iter().filter(|r| r.genre == Genre::Bibliotheque);
        biblio.map(|r| PathBuf::from(r.chemin)).collect()
    }

    /// Dossier de travail des scripts du compte.
    pub fn travail(&self) -> PathBuf {
        travail(&self.profil)
    }

    /// `chemin`, liens résolus, strictement sous une racine de bibliothèque.
    fn dans_les_livres(&self, chemin: &Path) -> Result<PathBuf, String> {
        let texte = chemin.to_str().ok_or("chemin illisible (Unicode invalide)")?;
        let refus = || format!("« {texte} » n'est pas dans la bibliothèque");
        let reel = self.bac.verifier(texte, Mode::Lecture).map_err(|_| refus())?;
        if self.racines().iter().any(|r| reel.starts_with(r) && reel != *r) {
            Ok(reel)
        } else {
            Err(refus())
        }
    }

    /// Racine, telle qu'écrite dans `chemin`, et noms qui la suivent.
    fn decouper<'a>(&self, chemin: &'a Path) -> Option<(PathBuf, Vec<&'a str>)> {
        let ecrites = self.service.bibliotheques.iter().cloned().chain(self.racines());
        let racine = ecrites.filter(|r| chemin.starts_with(r)).max_by_key(|r| r.components().count())?;
        let suite = chemin.strip_prefix(&racine).ok()?.iter().map(|n| n.to_str()).collect::<Option<Vec<_>>>()?;
        Some((racine, suite))
    }
}

/// Dossier de travail des scripts, dans les données du compte.
pub fn travail(profil: &Path) -> PathBuf {
    profil.join("travail-scripts")
}

/// Place parmi les scripts en cours du serveur.
struct Place {
    service: Arc<ServiceScripts>,
    /// Une mise à jour des scripts n'efface pas ceux qui tournent.
    _lot: Arc<Lot>,
}

impl Drop for Place {
    fn drop(&mut self) {
        self.service.en_cours.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Encadrement for ReglesCompte {
    fn dossiers(&self) -> Vec<DossierScripts> {
        vec![
            DossierScripts { chemin: self.service.fournis.actif().dossier.clone(), prefixe: "", origine: "fourni" },
            DossierScripts { chemin: self.service.personnels.clone(), prefixe: "perso/", origine: "personnel" },
        ]
    }

    fn generation(&self) -> u64 {
        self.service.fournis.generation()
    }

    fn controler(&self) {
        self.service.fournis.controler();
    }

    fn avis(&self) -> Option<String> {
        self.service.fournis.avis()
    }

    fn service_traduction(&self) -> Option<String> {
        self.service.traduction.clone()
    }

    fn lancer(&self, entree: &ScriptEntry, ecriture: bool) -> Result<Lancement, String> {
        let s = &self.service;
        if let Some(m) = &s.motif {
            return Err(m.clone());
        }
        // Tout vient de ce lot : le script, ses voisins et `lib/`.
        let lot = s.fournis.controler();
        if !entree.file.starts_with(&lot.dossier) && !entree.file.starts_with(&s.personnels) {
            let avis = s.fournis.avis().map(|a| format!(" {a}")).unwrap_or_default();
            return Err(format!("{}{avis}", super::SCRIPTS_CHANGES));
        }
        if s.en_cours.fetch_add(1, Ordering::SeqCst) >= super::SCRIPTS_SIMULTANES {
            s.en_cours.fetch_sub(1, Ordering::SeqCst);
            return Err(super::SERVEUR_OCCUPE.into());
        }
        let place = Box::new(Place { service: s.clone(), _lot: lot.clone() });
        let provisoires = format!("{PROVISOIRE}{}-", crate::comptes::aleatoire_hexa(16));
        let travail = self.travail();
        std::fs::create_dir_all(&travail).map_err(|e| format!("dossier de travail des scripts : {e}"))?;
        let maj = lot.est_une_mise_a_jour();
        let politique = Politique {
            enfermer: !s.sans_protection,
            lecture: if maj { vec![s.personnels.clone()] } else { vec![lot.dossier.clone(), s.personnels.clone()] },
            lot: maj.then(|| lot.dossier.clone()),
            livres: self.racines(),
            ecrire_livres: ecriture,
            module: s.module.clone(),
            travail,
            memoire: s.memoire,
            version_max: None,
        };
        println!(
            "Script « {} » ({}) lancé{}.",
            entree.name,
            entree.rel_path,
            if s.sans_protection { " SANS PROTECTION" } else { "" }
        );
        Ok(Lancement {
            lanceur: Lanceur {
                programme: s.programme.clone(),
                arguments: politique.arguments()?,
                environnement: environnement(&politique, &s.personnels)
                    .into_iter()
                    .chain([("COMICRUST_PROVISOIRE".into(), provisoires.clone().into())])
                    .collect(),
            },
            module_dir: politique.module,
            lib_dirs: vec![s.personnels.join("lib"), lot.dossier.join("lib")],
            delai: s.delai,
            place,
            provisoires,
        })
    }

    fn retirer_provisoires(&self, dossier: &Path, prefixe: &str) -> usize {
        if !prefixe.starts_with(PROVISOIRE) || prefixe.len() <= PROVISOIRE.len() {
            return 0;
        }
        let mut n = 0;
        for e in std::fs::read_dir(dossier).into_iter().flatten().flatten() {
            let a_nous = e.file_name().to_str().is_some_and(|n| n.starts_with(prefixe) && n.ends_with(".tmp"));
            // Un fichier ordinaire, dans la bibliothèque ; jamais un lien.
            if a_nous && self.verifier_fichier(&e.path()).is_ok() && std::fs::remove_file(e.path()).is_ok() {
                n += 1;
            }
        }
        n
    }

    fn motif_fichiers(&self) -> Option<String> {
        if !self.service.ecriture {
            return Some(
                "Sur ce serveur, les scripts n'ont pas le droit de modifier les fichiers des livres. Pour le permettre, \
                 voir la notice d'installation, « Scripts Python »."
                    .into(),
            );
        }
        let racines = self.racines();
        let echecs: Vec<String> = racines.iter().filter_map(|r| inscriptible(r).err()).collect();
        if racines.is_empty() {
            return Some("Aucun dossier de bibliothèque n'est accessible.".into());
        }
        // Une seule racine inscriptible suffit : les autres sont refusées fichier par fichier.
        (echecs.len() == racines.len()).then(|| echecs.join(" "))
    }

    fn modifie_fichiers(&self, id: &str) -> bool {
        MODIFIENT_DES_FICHIERS.contains(&id)
    }

    fn verifier_deplacement(&self, de: &Path, vers: &Path) -> Result<PathBuf, String> {
        self.verifier_fichier(de)?;
        let hors = || format!("« {} » n'est pas dans la bibliothèque", vers.display());
        let (racine, noms) = self.decouper(vers).ok_or_else(hors)?;
        let Some((fichier, dossiers)) = noms.split_last() else { return Err(hors()) };
        if noms.iter().any(|n| *n == "." || *n == "..") {
            return Err(hors());
        }
        // Un dossier déjà là sous une autre casse est réutilisé : sur le partage Windows, c'est le même.
        let mut ici = racine;
        let mut absent = false;
        for nom in dossiers {
            let present = if absent { None } else { nom_present(&ici, nom)? };
            absent |= present.is_none();
            ici.push(present.as_deref().unwrap_or(nom));
            if !absent && !ici.is_dir() {
                return Err(format!("« {} » n'est pas un dossier", ici.display()));
            }
        }
        if !absent {
            if let Some(present) = nom_present(&ici, fichier)? {
                let meme = same_file(&ici.join(&present), de);
                if !meme {
                    return Err("la destination existe déjà".into());
                }
            }
        }
        // Dossier existant le plus proche : il recevra le fichier ou les dossiers créés.
        let existant = ici.ancestors().find(|a| a.is_dir()).unwrap_or(&ici);
        inscriptible(existant)?;
        let vers = ici.join(fichier);
        self.dans_les_livres(&vers)?;
        Ok(vers)
    }

    fn verifier_fichier(&self, chemin: &Path) -> Result<(), String> {
        let m = chemin.symlink_metadata().map_err(|_| "fichier introuvable".to_string())?;
        if !m.is_file() {
            return Err("ce n'est pas un fichier ordinaire (lien ou dossier)".into());
        }
        let reel = self.dans_les_livres(chemin)?;
        inscriptible(reel.parent().unwrap_or(&reel))
    }

    fn dossier_supprimable(&self, dossier: &Path) -> bool {
        dossier.symlink_metadata().is_ok_and(|m| m.is_dir()) && self.dans_les_livres(dossier).is_ok()
    }

    fn chiffrer(&self, script: &str, cle: &str, clair: &str) -> Result<String, String> {
        let pour = self.pour(script, cle);
        self.service.secrets.chiffrer(clair, &destinataire(&pour))
    }

    fn dechiffrer(&self, script: &str, cle: &str, chiffre: &str) -> String {
        let pour = self.pour(script, cle);
        self.service.secrets.dechiffrer(chiffre, &destinataire(&pour)).unwrap_or_default()
    }

    fn attente_reponse(&self) -> Duration {
        ATTENTE_REPONSE
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (a.symlink_metadata(), b.symlink_metadata()) {
        (Ok(a), Ok(b)) => (a.dev(), a.ino()) == (b.dev(), b.ino()),
        _ => false,
    }
}

impl ReglesCompte {
    /// À quoi un secret est lié : déplacé vers un autre compte, un autre script ou un autre réglage, il ne se
    /// déchiffre pas. Le nom du dossier de profil n'est jamais réutilisé.
    fn pour(&self, script: &str, cle: &str) -> String {
        let profil = self.profil.file_name().unwrap_or_default().to_string_lossy();
        serde_json::json!([profil, script, cle]).to_string()
    }
}

/// Aucun serveur MySQL n'a le port 0 : pas de confusion possible avec le mot de passe de la base commune.
fn destinataire(pour: &str) -> Destinataire<'_> {
    Destinataire { serveur: "#scripts", port: 0, utilisateur: pour }
}

/// Environnement du script : rien du serveur, sauf le fuseau horaire.
pub fn environnement(p: &Politique, personnels: &Path) -> Vec<(OsString, OsString)> {
    let mut v: Vec<(OsString, OsString)> = vec![
        ("PATH".into(), "/usr/local/bin:/usr/bin:/bin".into()),
        ("LANG".into(), "C.UTF-8".into()),
        ("HOME".into(), p.travail.clone().into()),
        ("TMPDIR".into(), p.temporaire().into()),
        ("COMICRUST_SCRIPTS_TRAVAIL".into(), p.travail.clone().into()),
        // Lu par les scripts fournis pour adapter leurs messages.
        ("COMICRUST_SCRIPTS_LIB".into(), personnels.join("lib").into()),
    ];
    v.extend(std::env::var_os("TZ").map(|tz| ("TZ".into(), tz)));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    /// Les scripts fournis cités ici existent, et ceux qui renomment ou réécrivent des fichiers sont tous cités.
    #[test]
    fn scripts_fournis_qui_modifient_des_fichiers() {
        let dossier = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts-exemples");
        let entrees = comicrust_core::scripting::discover(&dossier);
        for id in MODIFIENT_DES_FICHIERS {
            assert!(entrees.iter().any(|e| e.id() == *id), "{id} : inconnu");
        }
        for e in &entrees {
            let texte = std::fs::read_to_string(&e.file).unwrap();
            let ecrit = texte.contains("rename_file(") || texte.contains("convertir_cbz(");
            let reglages = e.hooks.iter().all(|h| *h == comicrust_core::scripting::Hook::ConfigScript);
            assert_eq!(MODIFIENT_DES_FICHIERS.contains(&e.id().as_str()), ecrit && !reglages, "{}", e.id());
        }
    }

    struct Decor {
        d: tempfile::TempDir,
        regles: ReglesCompte,
    }

    fn decor(ecriture: bool) -> Decor {
        let d = tempfile::tempdir().unwrap();
        let r = d.path().canonicalize().unwrap();
        for x in ["bd/Serie", "extraction", "data/profils/abc", "dehors"] {
            std::fs::create_dir_all(r.join(x)).unwrap();
        }
        std::fs::write(r.join("bd/a.cbz"), "a").unwrap();
        std::fs::write(r.join("bd/Serie/Tome 1.cbz"), "b").unwrap();
        std::fs::write(r.join("dehors/x.cbz"), "x").unwrap();
        let bac = Bac::nouveau(&[r.join("bd")], &r.join("extraction"), &r.join("data")).unwrap();
        let mut service = ServiceScripts::pour_essai(&r);
        service.ecriture = ecriture;
        let regles = ReglesCompte { service: Arc::new(service), bac, profil: r.join("data/profils/abc") };
        Decor { d, regles }
    }

    impl Decor {
        fn p(&self, x: &str) -> PathBuf {
            self.d.path().canonicalize().unwrap().join(x)
        }
        fn deplacer(&self, de: &str, vers: &str) -> Result<PathBuf, String> {
            self.regles.verifier_deplacement(&self.p(de), &self.p(vers))
        }
    }

    #[test]
    fn deplacements_dans_la_bibliotheque() {
        let d = decor(true);
        assert_eq!(d.deplacer("bd/a.cbz", "bd/Neuf/sous/b.cbz").unwrap(), d.p("bd/Neuf/sous/b.cbz"));
        // Dossier déjà là sous une autre casse : réutilisé.
        assert_eq!(d.deplacer("bd/a.cbz", "bd/SERIE/b.cbz").unwrap(), d.p("bd/Serie/b.cbz"));
        // Jamais d'écrasement, même à la casse près.
        for vers in ["bd/Serie/Tome 1.cbz", "bd/Serie/TOME 1.CBZ", "bd/serie/tome 1.cbz"] {
            assert!(d.deplacer("bd/a.cbz", vers).unwrap_err().contains("existe déjà"), "{vers}");
        }
        // Changer la casse de son propre nom est permis.
        assert!(d.deplacer("bd/a.cbz", "bd/A.cbz").is_ok());
        for vers in ["dehors/b.cbz", "extraction/b.cbz", "data/b.cbz", "bd", "bd/../dehors/b.cbz"] {
            assert!(d.deplacer("bd/a.cbz", vers).is_err(), "{vers}");
        }
        assert!(d.deplacer("dehors/x.cbz", "bd/x.cbz").is_err(), "origine hors de la bibliothèque");
        // Dossiers qui ne diffèrent que par la casse : ambigu.
        std::fs::create_dir(d.p("bd/sErie")).unwrap();
        assert!(d.deplacer("bd/a.cbz", "bd/SERIE/b.cbz").unwrap_err().contains("casse"));
    }

    #[test]
    fn liens_refuses() {
        let d = decor(true);
        symlink(d.p("dehors"), d.p("bd/lien")).unwrap();
        symlink(d.p("dehors/x.cbz"), d.p("bd/x.cbz")).unwrap();
        assert!(d.deplacer("bd/a.cbz", "bd/lien/b.cbz").is_err());
        assert!(d.deplacer("bd/a.cbz", "bd/lien/neuf/b.cbz").is_err());
        assert!(d.deplacer("bd/x.cbz", "bd/y.cbz").is_err(), "un lien n'est pas un livre à déplacer");
        assert!(d.regles.verifier_fichier(&d.p("bd/x.cbz")).is_err());
        std::fs::create_dir(d.p("dehors/vide")).unwrap();
        assert!(d.regles.dossier_supprimable(&d.p("bd/Serie")));
        for non in ["bd", "bd/lien", "bd/lien/vide", "dehors/vide", "bd/absent"] {
            assert!(!d.regles.dossier_supprimable(&d.p(non)), "{non}");
        }
    }

    #[test]
    fn motif_des_fichiers() {
        assert!(decor(false).regles.motif_fichiers().unwrap().starts_with("Sur ce serveur"));
        let d = decor(true);
        assert_eq!(d.regles.motif_fichiers(), None);
        assert!(inscriptible(&d.p("absent")).is_err());
        std::fs::rename(d.p("bd"), d.p("bd-absent")).unwrap();
        assert!(d.regles.motif_fichiers().is_some(), "bibliothèque absente");
    }

    #[test]
    fn secrets_lies_au_compte_au_script_et_au_reglage() {
        let d = decor(true);
        let c = d.regles.chiffrer("a.py", "cle_api", "CleFictive").unwrap();
        assert!(!c.contains("CleFictive"));
        assert_eq!(d.regles.dechiffrer("a.py", "cle_api", &c), "CleFictive");
        assert_eq!(d.regles.dechiffrer("b.py", "cle_api", &c), "");
        assert_eq!(d.regles.dechiffrer("a.py", "autre", &c), "");
        let autre = ReglesCompte {
            service: d.regles.service.clone(),
            bac: d.regles.bac.clone(),
            profil: d.p("data/profils/def"),
        };
        assert_eq!(autre.dechiffrer("a.py", "cle_api", &c), "");
    }

    #[test]
    fn environnement_neuf() {
        let d = decor(true);
        let p = Politique {
            enfermer: true,
            lecture: vec![],
            lot: None,
            livres: vec![],
            ecrire_livres: false,
            travail: d.regles.travail(),
            module: d.p("data/serveur/scripts-python"),
            memoire: 1,
            version_max: None,
        };
        let noms: Vec<String> =
            environnement(&p, Path::new("/scripts")).into_iter().map(|(n, _)| n.into_string().unwrap()).collect();
        assert!(noms.iter().all(|n| [
            "PATH",
            "LANG",
            "HOME",
            "TMPDIR",
            "COMICRUST_SCRIPTS_TRAVAIL",
            "COMICRUST_SCRIPTS_LIB",
            "TZ"
        ]
        .contains(&n.as_str())));
    }
}
