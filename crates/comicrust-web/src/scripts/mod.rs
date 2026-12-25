//! Scripts Python de la version Docker (`docs/docker/API.md`, section 12) : administrateurs seulement, sur
//! activation explicite, chaque script enfermé.
//!
//! - [`ServiceScripts`] : ce qui est commun au serveur (activation, Python, dossiers, limites) ;
//! - [`regles`] : règles d'un compte, données au service de scripts de `comicrust-tauri` ;
//! - [`maj`] : scripts fournis, ceux de l'image ou un lot mis à jour ;
//! - [`lanceur`] et [`noyau`] : processus qui enferme le script ;
//! - [`suivi`] : état rejouable d'une exécution.

pub mod lanceur;
pub mod maj;
pub mod noyau;
pub mod regles;
pub mod suivi;

use crate::bac::Bac;
use crate::base_commune::secret::Secrets;
use crate::base_commune::Source;
use crate::commandes;
use crate::comptes::Utilisateur;
use crate::config::ConfigServeurScripts;
use crate::http::Serveur;
use crate::profils::Profil;
use crate::Erreur;
use comicrust_tauri::commandes::registre;
use comicrust_tauri::scripts::{ConfigScripts, CLE_INVALIDE, REFUS_FICHIERS};
use maj::ScriptsFournis;
use regles::{travail, ReglesCompte};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;
use std::time::Duration;

/// Scripts en cours pour tout le serveur.
pub const SCRIPTS_SIMULTANES: usize = 3;
pub const SERVEUR_OCCUPE: &str =
    "Trois scripts tournent déjà sur le serveur, pour d'autres comptes : réessayer quand l'un d'eux aura fini.";
/// La liste du compte cite un lot qui n'est plus en service.
pub const SCRIPTS_CHANGES: &str = "Les scripts fournis viennent de changer : relancer le script.";
const DESACTIVES: &str = "Les scripts ne sont pas activés dans cette version Docker (COMICRUST_SCRIPTS_ACTIFS).";

/// Commandes ouvertes, session web d'un administrateur seulement.
pub const COMMANDES: &[&str] = &[
    "scripts_lister",
    "scripts_recharger",
    "scripts_activer",
    "script_lancer",
    "script_repondre",
    "script_vignettes_voulues",
    "script_arreter",
    "script_apercu",
    "script_appliquer",
    "script_dossiers_vides",
    "script_hook_editeur",
    "script_reglages_lire",
    "script_reglages_ecrire",
    "lire_reglages_traduction",
    "enregistrer_reglages_traduction",
    TEST_TRADUCTION,
    ETAT,
    MAJ_ETAT,
    MAJ_VERIFIER,
    MAJ_INSTALLER,
    MAJ_IMAGE,
];
const TRADUCTION: &[&str] = &["lire_reglages_traduction", "enregistrer_reglages_traduction", TEST_TRADUCTION];
const TEST_TRADUCTION: &str = "tester_traduction";
/// Mise à jour des scripts fournis (section 12.9) : pas dans le registre, le serveur a la sienne.
const MAJ_ETAT: &str = "scripts_maj_etat";
const MAJ_VERIFIER: &str = "scripts_maj_verifier";
const MAJ_INSTALLER: &str = "scripts_maj_installer";
const MAJ_IMAGE: &str = "scripts_maj_image";
/// Propre au serveur.
const ETAT: &str = "script_etat";
/// Modifient la bibliothèque : prennent une place ordinaire du compte.
const MODIFIENT: &[&str] = &["script_appliquer", "script_dossiers_vides"];

/// Commande de scripts, ouverte ou non ?
pub fn est_commande(nom: &str) -> bool {
    nom.starts_with("script_") || nom.starts_with("scripts_") || TRADUCTION.contains(&nom)
}

/// `lister_repertoire` demandé par le formulaire d'un script ?
pub fn est_choix_de_chemin(nom: &str, args: &Value) -> bool {
    nom == "lister_repertoire" && args.get("pourScript").and_then(Value::as_bool) == Some(true)
}

/// Longue écriture ?
pub fn modifie(nom: &str) -> bool {
    MODIFIENT.contains(&nom)
}

/// Prend une place ordinaire du compte : longue écriture, ou attente d'un service sur Internet.
pub fn longue(nom: &str) -> bool {
    modifie(nom) || [TEST_TRADUCTION, MAJ_VERIFIER, MAJ_INSTALLER].contains(&nom)
}

/// Réglages communs à tous les comptes, fixés au démarrage.
pub struct ServiceScripts {
    pub actifs: bool,
    /// Activés, mais inutilisables : pourquoi.
    pub motif: Option<String>,
    pub sans_protection: bool,
    pub ecriture: bool,
    pub python: PathBuf,
    /// Dossier qui ne contient que `comicrust.py`, écrit par le serveur et seulement lu par les scripts : il passe avant la
    /// bibliothèque standard de Python.
    pub module: PathBuf,
    pub fournis: ScriptsFournis,
    pub personnels: PathBuf,
    /// Racines de bibliothèque, telles que déclarées.
    pub bibliotheques: Vec<PathBuf>,
    pub delai: Duration,
    pub memoire: u64,
    /// Ce programme, qui sert aussi de lanceur.
    pub programme: PathBuf,
    pub secrets: Secrets,
    pub en_cours: AtomicUsize,
    /// Faux service de traduction (essais).
    pub traduction: Option<String>,
}

impl ServiceScripts {
    /// `data` : canonique. Vérifie le noyau et Python par un vrai lancement ; un problème n'empêche pas le serveur de
    /// démarrer.
    pub fn nouveau(c: &ConfigServeurScripts, bibliotheques: &[PathBuf], data: &Path, cle: Option<&Path>) -> Self {
        let mut s = ServiceScripts {
            actifs: c.actifs,
            motif: None,
            sans_protection: false,
            ecriture: c.ecriture,
            python: PathBuf::from("python3"),
            module: data.join("serveur").join("scripts-python"),
            fournis: if c.actifs {
                ScriptsFournis::ouvrir(&c.fournis, &data.join("serveur"), c.depot.as_deref())
            } else {
                ScriptsFournis::de_l_image(&c.fournis, &data.join("serveur"), c.depot.as_deref())
            },
            personnels: c.personnels.clone(),
            bibliotheques: bibliotheques.to_vec(),
            delai: c.delai,
            memoire: c.memoire,
            programme: c.lanceur.clone().or_else(|| std::env::current_exe().ok()).unwrap_or_default(),
            secrets: Secrets {
                cle: cle.map(Path::to_path_buf),
                cle_data: data.join("serveur").join("cle"),
                ..Default::default()
            },
            en_cours: AtomicUsize::new(0),
            traduction: c.traduction.clone(),
        };
        if !s.actifs {
            if s.ecriture {
                eprintln!("COMICRUST_ECRITURE_BIBLIOTHEQUE sans effet : elle ne sert qu'aux scripts, qui ne sont pas activés.");
            }
            return s;
        }
        s.motif = s.preparer(c, data).err();
        match &s.motif {
            Some(m) => eprintln!("Scripts Python indisponibles : {m}"),
            None => println!(
                "Scripts Python activés pour les administrateurs{}.",
                if s.ecriture {
                    ", écriture dans les fichiers des livres permise"
                } else {
                    ", fichiers des livres en lecture seule (COMICRUST_ECRITURE_BIBLIOTHEQUE)"
                }
            ),
        }
        s
    }

    fn preparer(&mut self, c: &ConfigServeurScripts, data: &Path) -> Result<(), String> {
        self.python = trouver_python(&c.python)?;
        // Rien d'autre que ce module, même si une version précédente ou une panne y a laissé un fichier.
        let _ = std::fs::remove_dir_all(&self.module);
        comicrust_core::scripting::write_module(&self.module)
            .map_err(|e| format!("module comicrust non écrit ({}) : {e}", self.module.display()))?;
        let landlock =
            if c.sans_landlock { Err("protection Landlock absente".into()) } else { noyau::version_landlock() };
        if let Err(m) = landlock {
            if !c.sans_protection {
                return Err(format!(
                    "{m}. Sans elle, un script pourrait lire les comptes et les mots de passe du serveur"
                ));
            }
            self.sans_protection = true;
            eprintln!(
                "ATTENTION : COMICRUST_SCRIPTS_SANS_PROTECTION=1, {m}. Tout script peut lire et modifier /data, les mots \
                 de passe compris."
            );
        }
        // Essai réel : Python, enfermé comme le sera un script.
        let essai = data.join("serveur").join("essai-scripts");
        let r = self.essayer(&essai);
        let _ = std::fs::remove_dir_all(&essai);
        r
    }

    fn essayer(&self, travail: &Path) -> Result<(), String> {
        std::fs::create_dir_all(travail).map_err(|e| format!("{} : {e}", travail.display()))?;
        let p = lanceur::Politique {
            enfermer: !self.sans_protection,
            lecture: vec![self.personnels.clone()],
            lot: None,
            livres: Vec::new(),
            ecrire_livres: false,
            travail: travail.to_path_buf(),
            module: self.module.clone(),
            memoire: self.memoire,
            version_max: None,
        };
        let sortie = std::process::Command::new(&self.programme)
            .args(p.arguments()?)
            .arg(&self.python)
            .args(["-I", "-c", "import json, ssl, sys, threading; sys.path.insert(0, sys.argv[1]); import comicrust; print('pret', sys.version_info[0])"])
            .arg(&self.module)
            .env_clear()
            .envs(regles::environnement(&p, &self.personnels))
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|e| format!("lanceur impossible à démarrer : {e}"))?;
        if String::from_utf8_lossy(&sortie.stdout).trim() == "pret 3" {
            return Ok(());
        }
        let erreurs = String::from_utf8_lossy(&sortie.stderr);
        Err(format!("essai de Python : {}", erreurs.trim().lines().last().unwrap_or("aucune réponse")))
    }

    /// Scripts d'un compte : aucun s'il n'y a pas droit.
    pub fn config_du_compte(self: &Arc<Self>, data: PathBuf, bac: &Bac, admin: bool) -> ConfigScripts {
        if !self.actifs || !admin {
            return ConfigScripts::desactives(data);
        }
        let regles = ReglesCompte { service: self.clone(), bac: bac.clone(), profil: data.clone() };
        ConfigScripts::encadres(data, self.python.clone(), Arc::new(regles))
    }

    /// Service d'essai, sans Python ni noyau.
    #[cfg(test)]
    pub(crate) fn pour_essai(racine: &Path) -> ServiceScripts {
        std::fs::create_dir_all(racine.join("data/serveur")).unwrap();
        let c = ConfigServeurScripts::default();
        let mut s = Self::nouveau(&c, &[racine.join("bd")], &racine.join("data"), None);
        s.actifs = true;
        s
    }
}

/// `COMICRUST_PYTHON` : nom cherché dans le système, ou chemin. Le script n'a accès qu'à `/usr` et `/opt`.
fn trouver_python(voulu: &Path) -> Result<PathBuf, String> {
    let candidats: Vec<PathBuf> = if voulu.components().count() == 1 {
        ["/usr/local/bin", "/usr/bin", "/bin"].iter().map(|d| Path::new(d).join(voulu)).collect()
    } else {
        vec![voulu.to_path_buf()]
    };
    let trouve = candidats.into_iter().find(|p| p.is_file());
    let p = trouve.ok_or_else(|| format!("Python introuvable ({})", voulu.display()))?;
    let reel = p.canonicalize().map_err(|e| format!("{} : {e}", p.display()))?;
    if ["/usr", "/opt", "/bin"].iter().any(|d| reel.starts_with(d)) {
        Ok(p)
    } else {
        Err(format!("COMICRUST_PYTHON doit être sous /usr ou /opt ({})", p.display()))
    }
}

/// Droit d'employer les scripts, vérifié à chaque commande.
pub fn verifier_acces(s: &ServiceScripts, u: &Utilisateur) -> Result<(), Erreur> {
    if !s.actifs {
        return Err(Erreur::nouvelle(501, DESACTIVES));
    }
    if !u.admin {
        return Err(Erreur::refus("Les scripts sont réservés aux administrateurs."));
    }
    match &s.motif {
        Some(m) => Err(Erreur::nouvelle(501, format!("Scripts Python indisponibles : {m}"))),
        None => Ok(()),
    }
}

/// `capacites` : `scriptsActifs` et `scripts`.
pub fn capacites(s: &ServiceScripts, u: &Utilisateur, profil: &Profil) -> (bool, Value) {
    if !s.actifs || !u.admin {
        return (false, Value::Null);
    }
    let motif_fichiers = profil.services.scripts.motif_fichiers();
    let mut v = json!({ "ecritureFichiers": motif_fichiers.is_none(), "sansProtection": s.sans_protection });
    if let Some(m) = &s.motif {
        v["motif"] = json!(m);
    }
    if let Some(m) = motif_fichiers {
        v["motifFichiers"] = json!(m);
    }
    (s.motif.is_none(), v)
}

/// Exécute une commande de scripts ou `lister_repertoire` avec `pourScript` (bloquant). L'accès est déjà vérifié.
pub fn executer(profil: &Profil, serveur: &Serveur, nom: &str, args: Value) -> Result<Value, Erreur> {
    let scripts = &profil.services.scripts;
    if est_choix_de_chemin(nom, &args) {
        let travail = travail(profil.dossier());
        std::fs::create_dir_all(&travail).map_err(|e| Erreur::interne(format!("dossier de travail : {e}")))?;
        let bac = profil.bac.pour_scripts(&travail, scripts.motif_fichiers().is_none());
        return commandes::lister_repertoire(&bac, &args);
    }
    if !COMMANDES.contains(&nom) {
        return Err(Erreur::indisponible());
    }
    if nom == ETAT {
        let voulu = args.get("runId").and_then(Value::as_str).map(str::to_string);
        let run = voulu.or_else(|| scripts.lister().execution_en_cours);
        return Ok(run.map_or(Value::Null, |r| profil.suivi.etat(&r)));
    }
    match nom {
        MAJ_ETAT => return Ok(serveur.scripts.fournis.etat()),
        MAJ_VERIFIER => return serveur.scripts.fournis.verifier(),
        MAJ_INSTALLER => {
            let voulue = args.get("versionLot").and_then(Value::as_str);
            let voulue = voulue.ok_or_else(|| Erreur::invalide("arguments invalides : « versionLot » manquant"))?;
            let bilan = serveur.scripts.fournis.installer(voulue)?;
            return apres_maj(profil, serveur, Some(bilan));
        }
        MAJ_IMAGE => {
            serveur.scripts.fournis.revenir_a_l_image()?;
            return apres_maj(profil, serveur, None);
        }
        _ => {}
    }
    let d = registre::chercher(nom).ok_or_else(Erreur::indisponible)?;
    commandes::refuser_masques(profil, &args)?;
    if modifie(nom) {
        if let Some(m) = scripts.motif_lecture_seule() {
            return Err(Erreur::refus(m));
        }
        if matches!(*profil.source(), Source::Personnelle) && serveur.base.copie_personnelle(profil.dossier()) {
            return Err(Erreur::nouvelle(
                409,
                "Migration en cours : la bibliothèque personnelle ne se modifie pas pendant la copie.",
            ));
        }
    }
    let question = args.get("runId").and_then(Value::as_str).zip(args.get("reqId").and_then(Value::as_u64));
    let question = question.map(|(run, req)| (run.to_string(), req));
    let r = commandes::appeler(d, profil, args).map_err(|e| {
        if nom == TEST_TRADUCTION {
            Erreur::nouvelle(502, e.message)
        } else {
            statut(e)
        }
    });
    if let (Ok(_), "script_repondre", Some((run, req))) = (&r, nom, question) {
        profil.suivi.repondue(&run, req);
    }
    if modifie(nom) {
        if let Source::Commune { source, .. } = &*profil.source() {
            source.noter_ecriture();
        }
    }
    r
}

/// Réponse d'une commande qui a changé les scripts fournis.
fn apres_maj(profil: &Profil, serveur: &Serveur, bilan: Option<Value>) -> Result<Value, Erreur> {
    let etat = serde_json::to_value(profil.services.scripts.recharger()).map_err(|e| Erreur::interne(e.to_string()))?;
    let mut r = json!({ "etat": etat, "maj": serveur.scripts.fournis.etat() });
    if let Some(b) = bilan {
        r["bilan"] = b;
    }
    Ok(r)
}

/// Statut d'un refus du service de scripts, d'après son texte.
fn statut(e: Erreur) -> Erreur {
    let m = &e.message;
    let occupe = [
        SERVEUR_OCCUPE,
        SCRIPTS_CHANGES,
        "Un script est déjà en cours",
        "Un autre script est en cours",
        "application déjà",
    ];
    let statut = if occupe.iter().any(|o| m.starts_with(o)) {
        409
    } else if m.starts_with(CLE_INVALIDE) {
        400
    } else if m.starts_with(REFUS_FICHIERS) {
        403
    } else if m.starts_with("script inconnu") || m.starts_with("exécution inconnue") {
        404
    } else {
        return e;
    };
    Erreur::nouvelle(statut, e.message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commandes_classees() {
        for d in registre::registre().iter().filter(|d| ["scripts", "traduction"].contains(&d.famille)) {
            assert!(COMMANDES.contains(&d.nom) || d.nom == "scripts_auto", "{} : à classer", d.nom);
            assert!(est_commande(d.nom));
        }
        for n in COMMANDES {
            let au_serveur = *n == ETAT || n.starts_with("scripts_maj_");
            assert_ne!(registre::chercher(n).is_some(), au_serveur, "{n} : inconnue, ou en double");
            assert!(est_commande(n), "{n} : non reconnue, donc ouverte à MCP");
            assert!(!commandes::AUTORISEES.contains(n), "{n} : ouverte à MCP");
        }
    }

    #[test]
    fn python_seulement_dans_le_systeme() {
        assert!(trouver_python(Path::new("absent-xyz")).is_err());
        let d = tempfile::tempdir().unwrap();
        let faux = d.path().join("python3");
        std::fs::write(&faux, "").unwrap();
        assert!(trouver_python(&faux).unwrap_err().contains("/usr"));
    }
}
