//! Comptes et jetons MCP, enregistrés dans `<data>/comptes.json` (écriture atomique, droits 0600).
//! Les mots de passe sont gardés en empreinte argon2id, les jetons en empreinte SHA-256.

pub mod limite;
pub mod sessions;

use crate::Erreur;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Longueur minimale d'un mot de passe (caractères).
pub const MOT_DE_PASSE_MIN: usize = 10;
const MOT_DE_PASSE_MAX: usize = 1024;
const JETONS_MAX: usize = 20;

/// Compte connecté ou propriétaire d'un jeton.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Utilisateur {
    pub identifiant: String,
    pub admin: bool,
    /// Nom du dossier de profil : aléatoire, jamais réutilisé (même par un homonyme).
    #[serde(skip)]
    pub profil: String,
    /// Change à chaque changement de mot de passe : une session d'une autre génération est refusée.
    #[serde(skip)]
    pub generation: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Compte {
    identifiant: String,
    admin: bool,
    cree: String,
    empreinte: String,
    profil: String,
    generation: u64,
}

impl Compte {
    fn nouveau(identifiant: String, admin: bool, empreinte: String) -> Compte {
        let cree = comicrust_core::scanner::now_iso();
        Compte { identifiant, admin, cree, empreinte, profil: aleatoire_hexa(16), generation: 0 }
    }

    fn utilisateur(&self) -> Utilisateur {
        Utilisateur {
            identifiant: self.identifiant.clone(),
            admin: self.admin,
            profil: self.profil.clone(),
            generation: self.generation,
        }
    }

    /// Le compte est-il toujours celui de `u` (pas supprimé puis recréé, même mot de passe) ?
    fn est(&self, u: &Utilisateur) -> bool {
        self.identifiant == u.identifiant && self.profil == u.profil && self.generation == u.generation
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Jeton {
    id: String,
    compte: String,
    libelle: String,
    cree: String,
    empreinte: String,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Fichier {
    #[serde(default)]
    comptes: Vec<Compte>,
    #[serde(default)]
    jetons: Vec<Jeton>,
}

/// Octets aléatoires du système, en hexadécimal.
pub fn aleatoire_hexa(octets: usize) -> String {
    let mut t = vec![0u8; octets];
    getrandom::fill(&mut t).expect("aléa du système indisponible");
    hexa(&t)
}

fn hexa(t: &[u8]) -> String {
    t.iter().map(|o| format!("{o:02x}")).collect()
}

/// Empreinte SHA-256 d'un jeton (session ou MCP).
pub fn empreinte_jeton(jeton: &str) -> String {
    hexa(&Sha256::digest(jeton.as_bytes()))
}

fn hacher(mot_de_passe: &str) -> Result<String, Erreur> {
    if mot_de_passe.chars().count() < MOT_DE_PASSE_MIN {
        return Err(Erreur::invalide(format!("Le mot de passe doit compter au moins {MOT_DE_PASSE_MIN} caractères.")));
    }
    if mot_de_passe.len() > MOT_DE_PASSE_MAX {
        return Err(Erreur::invalide("Mot de passe trop long."));
    }
    let mut sel = [0u8; 16];
    getrandom::fill(&mut sel).map_err(|e| Erreur::interne(e.to_string()))?;
    let sel = SaltString::encode_b64(&sel).map_err(|e| Erreur::interne(e.to_string()))?;
    Argon2::default()
        .hash_password(mot_de_passe.as_bytes(), &sel)
        .map(|h| h.to_string())
        .map_err(|e| Erreur::interne(e.to_string()))
}

fn verifier_empreinte(mot_de_passe: &str, empreinte: &str) -> bool {
    mot_de_passe.len() <= MOT_DE_PASSE_MAX
        && PasswordHash::new(empreinte)
            .is_ok_and(|h| Argon2::default().verify_password(mot_de_passe.as_bytes(), &h).is_ok())
}

/// Identifiant normalisé (minuscules) : il sert de nom de dossier de profil.
pub fn normaliser_identifiant(saisie: &str) -> Result<String, Erreur> {
    let s = saisie.trim().to_ascii_lowercase();
    let correct = (1..=32).contains(&s.len())
        && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        && s.starts_with(|c: char| c.is_ascii_alphanumeric())
        && !s.ends_with('.');
    if correct {
        Ok(s)
    } else {
        Err(Erreur::invalide(
            "Identifiant refusé : 1 à 32 lettres sans accent, chiffres, « . », « _ » ou « - », \
             commençant par une lettre ou un chiffre.",
        ))
    }
}

/// Magasin des comptes. Les méthodes qui hachent sont lentes : à appeler hors du fil asynchrone.
pub struct Magasin {
    chemin: PathBuf,
    fichier: Mutex<Fichier>,
}

impl Magasin {
    pub fn ouvrir(chemin: PathBuf) -> Result<Magasin, String> {
        let fichier = match std::fs::read(&chemin) {
            Ok(o) => serde_json::from_slice(&o).map_err(|e| format!("{} illisible : {e}", chemin.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Fichier::default(),
            Err(e) => return Err(format!("{} : {e}", chemin.display())),
        };
        Ok(Magasin { chemin, fichier: Mutex::new(fichier) })
    }

    fn verrou(&self) -> MutexGuard<'_, Fichier> {
        self.fichier.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Applique `f` sur une copie, l'écrit, puis la garde : rien ne change si l'écriture échoue.
    fn modifier<T>(&self, f: impl FnOnce(&mut Fichier) -> Result<T, Erreur>) -> Result<T, Erreur> {
        self.modifier_puis(f, |_| {})
    }

    /// Comme [`Magasin::modifier`] ; `apres` est appelé une fois le changement fait, avant que
    /// quiconque puisse le lire.
    fn modifier_puis<T>(
        &self,
        f: impl FnOnce(&mut Fichier) -> Result<T, Erreur>,
        apres: impl FnOnce(&T),
    ) -> Result<T, Erreur> {
        let mut garde = self.verrou();
        let mut copie = garde.clone();
        let r = f(&mut copie)?;
        self.ecrire(&copie).map_err(|e| Erreur::interne(format!("comptes non enregistrés : {e}")))?;
        *garde = copie;
        apres(&r);
        Ok(r)
    }

    fn ecrire(&self, f: &Fichier) -> std::io::Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        let tmp = self.chemin.with_extension("json.tmp");
        let _ = std::fs::remove_file(&tmp);
        let mut sortie = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
        sortie.write_all(&serde_json::to_vec_pretty(f)?)?;
        sortie.sync_all()?;
        std::fs::rename(&tmp, &self.chemin)
    }

    pub fn configure(&self) -> bool {
        !self.verrou().comptes.is_empty()
    }

    pub fn utilisateur(&self, identifiant: &str) -> Option<Utilisateur> {
        self.verrou().comptes.iter().find(|c| c.identifiant == identifiant).map(Compte::utilisateur)
    }

    /// Un compte utilise-t-il encore ce dossier de profil ?
    pub fn profil_utilise(&self, profil: &str) -> bool {
        self.verrou().comptes.iter().any(|c| c.profil == profil)
    }

    /// Premier compte (administrateur) ; 409 s'il en existe un.
    pub fn premier_compte(&self, identifiant: &str, mot_de_passe: &str) -> Result<Utilisateur, Erreur> {
        let deja = || Erreur::nouvelle(409, "Un compte existe déjà.");
        if self.configure() {
            return Err(deja());
        }
        let id = normaliser_identifiant(identifiant)?;
        let empreinte = hacher(mot_de_passe)?;
        self.modifier(|f| {
            if !f.comptes.is_empty() {
                return Err(deja());
            }
            let compte = Compte::nouveau(id, true, empreinte);
            let u = compte.utilisateur();
            f.comptes.push(compte);
            Ok(u)
        })
    }

    /// Vérifie un couple identifiant / mot de passe. Un identifiant inconnu coûte le même temps.
    pub fn authentifier(&self, identifiant: &str, mot_de_passe: &str) -> Option<Utilisateur> {
        static FACTICE: OnceLock<String> = OnceLock::new();
        let id = identifiant.trim().to_ascii_lowercase();
        let compte = self.verrou().comptes.iter().find(|c| c.identifiant == id).cloned();
        match compte {
            // Génération lue avec l'empreinte vérifiée : si le mot de passe change entre-temps, la
            // session ouverte ensuite est déjà périmée.
            Some(c) => verifier_empreinte(mot_de_passe, &c.empreinte).then(|| c.utilisateur()),
            None => {
                let f = FACTICE.get_or_init(|| hacher(&aleatoire_hexa(16)).unwrap_or_default());
                let _ = verifier_empreinte(mot_de_passe, f);
                None
            }
        }
    }

    pub fn lister(&self) -> Vec<serde_json::Value> {
        self.verrou()
            .comptes
            .iter()
            .map(|c| serde_json::json!({ "identifiant": c.identifiant, "admin": c.admin, "cree": c.cree }))
            .collect()
    }

    pub fn creer(&self, identifiant: &str, mot_de_passe: &str, admin: bool) -> Result<(), Erreur> {
        let id = normaliser_identifiant(identifiant)?;
        let empreinte = hacher(mot_de_passe)?;
        self.modifier(|f| {
            if f.comptes.iter().any(|c| c.identifiant == id) {
                return Err(Erreur::invalide("Ce compte existe déjà."));
            }
            f.comptes.push(Compte::nouveau(id, admin, empreinte));
            Ok(())
        })
    }

    /// Supprime le compte et ses jetons ; rend le compte supprimé. Le dernier administrateur est gardé.
    pub fn supprimer(&self, identifiant: &str) -> Result<Utilisateur, Erreur> {
        self.modifier(|f| {
            let pos = f
                .comptes
                .iter()
                .position(|c| c.identifiant == identifiant)
                .ok_or_else(|| Erreur::invalide("Compte introuvable."))?;
            if f.comptes[pos].admin && f.comptes.iter().filter(|c| c.admin).count() == 1 {
                return Err(Erreur::invalide("Le dernier administrateur ne peut pas être supprimé."));
            }
            let supprime = f.comptes.remove(pos).utilisateur();
            f.jetons.retain(|j| j.compte != identifiant);
            Ok(supprime)
        })
    }

    /// Change le mot de passe, périme toutes les sessions du compte (nouvelle génération) et
    /// révoque ses jetons MCP. `verifie` : compte dont l'ancien mot de passe vient d'être vérifié ;
    /// refus s'il a changé depuis. `apres` reçoit le compte à
    /// jour avant que le changement soit visible (session à garder).
    pub fn changer_mot_de_passe(
        &self,
        identifiant: &str,
        mot_de_passe: &str,
        verifie: Option<&Utilisateur>,
        apres: impl FnOnce(&Utilisateur),
    ) -> Result<(), Erreur> {
        let empreinte = hacher(mot_de_passe)?;
        let changer = |f: &mut Fichier| {
            let c = f
                .comptes
                .iter_mut()
                .find(|c| c.identifiant == identifiant)
                .ok_or_else(|| Erreur::invalide("Compte introuvable."))?;
            if verifie.is_some_and(|u| !c.est(u)) {
                return Err(Erreur::nouvelle(401, "Le mot de passe vient d'être changé ailleurs."));
            }
            c.empreinte = empreinte;
            c.generation += 1;
            let u = c.utilisateur();
            f.jetons.retain(|j| j.compte != identifiant);
            Ok(u)
        };
        self.modifier_puis(changer, apres).map(drop)
    }

    pub fn jetons(&self, compte: &str) -> Vec<serde_json::Value> {
        self.verrou()
            .jetons
            .iter()
            .filter(|j| j.compte == compte)
            .map(|j| serde_json::json!({ "id": j.id, "libelle": j.libelle, "cree": j.cree }))
            .collect()
    }

    /// Crée un jeton ; la valeur n'est rendue qu'ici.
    pub fn creer_jeton(&self, u: &Utilisateur, libelle: &str) -> Result<(String, String), Erreur> {
        let libelle = libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 100 {
            return Err(Erreur::invalide("Libellé du jeton : 1 à 100 caractères."));
        }
        let valeur = aleatoire_hexa(32);
        let id = aleatoire_hexa(8);
        self.modifier(|f| {
            if !f.comptes.iter().any(|c| c.est(u)) {
                return Err(Erreur::nouvelle(401, "Session expirée."));
            }
            if f.jetons.iter().filter(|j| j.compte == u.identifiant).count() >= JETONS_MAX {
                return Err(Erreur::invalide("Trop de jetons : en supprimer un d'abord."));
            }
            f.jetons.push(Jeton {
                id: id.clone(),
                compte: u.identifiant.clone(),
                libelle: libelle.to_string(),
                cree: comicrust_core::scanner::now_iso(),
                empreinte: empreinte_jeton(&valeur),
            });
            Ok((id, valeur))
        })
    }

    pub fn supprimer_jeton(&self, compte: &str, id: &str) -> Result<(), Erreur> {
        self.modifier(|f| {
            let avant = f.jetons.len();
            f.jetons.retain(|j| !(j.compte == compte && j.id == id));
            if f.jetons.len() == avant {
                return Err(Erreur::invalide("Jeton introuvable."));
            }
            Ok(())
        })
    }

    /// Compte propriétaire du jeton MCP.
    pub fn compte_du_jeton(&self, jeton: &str) -> Option<Utilisateur> {
        let empreinte = empreinte_jeton(jeton);
        let f = self.verrou();
        let jeton = f.jetons.iter().find(|j| j.empreinte == empreinte)?;
        f.comptes.iter().find(|c| c.identifiant == jeton.compte).map(Compte::utilisateur)
    }
}
