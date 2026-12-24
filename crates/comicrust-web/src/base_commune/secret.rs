//! Mot de passe de la base commune (`docs/docker/API.md`, section 11.2) : fichier secret Docker d'abord,
//! sinon saisi dans l'interface et chiffré (XChaCha20-Poly1305) dans `/data/serveur`.
//!
//! Aucun message ne contient un mot de passe ou une clé. Le texte chiffré est lié au serveur, au port et à
//! l'utilisateur : déplacé vers une autre connexion, il ne se déchiffre pas.

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{Key, XChaCha20Poly1305, XNonce};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

const NONCE: usize = 24;
/// Au-delà, ce n'est pas un mot de passe : mauvais fichier monté.
const FICHIER_MAX: u64 = 4096;

/// Serveur MySQL, port et utilisateur : ce à quoi un mot de passe est destiné.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destinataire<'a> {
    pub serveur: &'a str,
    pub port: u16,
    pub utilisateur: &'a str,
}

impl Destinataire<'_> {
    fn authentifie(&self) -> Vec<u8> {
        // Chaque champ est précédé de sa longueur : pas de confusion entre deux découpages.
        let serveur = self.serveur.to_lowercase();
        let mut v = b"comicrust-base-commune-1".to_vec();
        for champ in [serveur.as_bytes(), self.port.to_string().as_bytes(), self.utilisateur.as_bytes()] {
            v.extend((champ.len() as u64).to_be_bytes());
            v.extend(champ);
        }
        v
    }

    pub fn est(&self, serveur: &str, port: u16) -> bool {
        self.serveur.eq_ignore_ascii_case(serveur) && self.port == port
    }
}

/// D'où viennent le mot de passe et la clé, d'après l'environnement.
#[derive(Debug, Clone, Default)]
pub struct Secrets {
    /// `COMICRUST_MYSQL_MOT_DE_PASSE_FICHIER`.
    pub fichier: Option<PathBuf>,
    /// `COMICRUST_MYSQL_SERVEUR` : seul serveur qui reçoit ce mot de passe.
    pub serveur: Option<(String, u16)>,
    /// `COMICRUST_CLE_FICHIER`.
    pub cle: Option<PathBuf>,
    /// Clé créée par le serveur, à défaut.
    pub cle_data: PathBuf,
}

/// `hôte[:port]`, `[IPv6]:port`.
pub fn lire_serveur(texte: &str) -> Option<(String, u16)> {
    let t = texte.trim();
    let (hote, port) = if let Some(r) = t.strip_prefix('[') {
        let (h, suite) = r.split_once(']')?;
        (h, suite.strip_prefix(':'))
    } else if t.matches(':').count() == 1 {
        let (h, p) = t.split_once(':')?;
        (h, Some(p))
    } else {
        (t, None)
    };
    let port = port.map_or(Some(3306), |p| p.parse().ok().filter(|p| *p > 0))?;
    (!hote.is_empty()).then(|| (hote.to_string(), port))
}

fn hexa(octets: &[u8]) -> String {
    octets.iter().map(|o| format!("{o:02x}")).collect()
}

fn depuis_hexa(t: &str) -> Option<Vec<u8>> {
    if !t.is_ascii() || !t.len().is_multiple_of(2) {
        return None;
    }
    (0..t.len()).step_by(2).map(|i| u8::from_str_radix(&t[i..i + 2], 16).ok()).collect()
}

fn lire_petit(chemin: &Path) -> Result<String, String> {
    let m = std::fs::metadata(chemin).map_err(|e| format!("{} : {e}", chemin.display()))?;
    if !m.is_file() || m.len() > FICHIER_MAX {
        return Err(format!("{} : ce n'est pas un fichier secret", chemin.display()));
    }
    let octets = std::fs::read(chemin).map_err(|e| format!("{} : {e}", chemin.display()))?;
    String::from_utf8(octets).map_err(|_| format!("{} : texte UTF-8 attendu", chemin.display()))
}

impl Secrets {
    /// Un fichier secret est-il déclaré ? Il passe alors avant un mot de passe saisi.
    pub fn par_fichier(&self) -> bool {
        self.fichier.is_some()
    }

    /// Ce serveur est-il celui qui a droit au fichier secret ? `Err` : message pour l'administrateur.
    pub fn verifier_serveur(&self, pour: &Destinataire) -> Result<(), String> {
        match &self.serveur {
            None => Err("COMICRUST_MYSQL_SERVEUR doit nommer le serveur qui reçoit le mot de passe du fichier \
                         secret."
                .into()),
            Some((s, p)) if !pour.est(s, *p) => {
                Err(format!("Le mot de passe du fichier secret n'est envoyé qu'au serveur {s}:{p}."))
            }
            Some(_) => Ok(()),
        }
    }

    /// Mot de passe du fichier secret, relu à chaque connexion.
    pub fn du_fichier(&self, pour: &Destinataire) -> Result<String, String> {
        let fichier = self.fichier.as_deref().ok_or("aucun fichier secret déclaré")?;
        self.verifier_serveur(pour)?;
        let texte = lire_petit(fichier).map_err(|e| format!("fichier secret illisible : {e}"))?;
        let texte = texte.strip_suffix('\n').unwrap_or(&texte);
        Ok(texte.strip_suffix('\r').unwrap_or(texte).to_string())
    }

    /// Clé de chiffrement. Une clé déclarée mais illisible n'est jamais remplacée par une autre.
    fn cle(&self, creer: bool) -> Result<Key, String> {
        let chemin = self.cle.as_deref().unwrap_or(&self.cle_data);
        if self.cle.is_none() && creer && !chemin.exists() {
            let mut cle = [0u8; 32];
            getrandom::fill(&mut cle).map_err(|e| e.to_string())?;
            let texte = hexa(&cle);
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(chemin)
                .and_then(|mut f| f.write_all(texte.as_bytes()).and_then(|()| f.sync_all()))
                .map_err(|e| format!("clé de chiffrement non créée : {e}"))?;
        }
        let texte = lire_petit(chemin).map_err(|e| format!("clé de chiffrement illisible : {e}"))?;
        let octets = depuis_hexa(texte.trim()).and_then(|o| <[u8; 32]>::try_from(o).ok());
        octets.map(Key::from).ok_or_else(|| {
            format!("clé de chiffrement incorrecte ({}) : 32 octets en hexadécimal attendus", chemin.display())
        })
    }

    pub fn chiffrer(&self, mot_de_passe: &str, pour: &Destinataire) -> Result<String, String> {
        let mut nonce = [0u8; NONCE];
        getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
        let charge = Payload { msg: mot_de_passe.as_bytes(), aad: &pour.authentifie() };
        let texte = XChaCha20Poly1305::new(&self.cle(true)?)
            .encrypt(&XNonce::from(nonce), charge)
            .map_err(|_| "mot de passe non chiffré")?;
        Ok(hexa(&nonce) + &hexa(&texte))
    }

    pub fn dechiffrer(&self, chiffre: &str, pour: &Destinataire) -> Result<String, String> {
        let perdu = || "mot de passe enregistré illisible (clé changée ou perdue) : le saisir à nouveau".to_string();
        let octets = depuis_hexa(chiffre).filter(|o| o.len() > NONCE).ok_or_else(perdu)?;
        let (nonce, texte) = octets.split_at(NONCE);
        let nonce = <[u8; NONCE]>::try_from(nonce).map_err(|_| perdu())?;
        let clair = XChaCha20Poly1305::new(&self.cle(false)?)
            .decrypt(&XNonce::from(nonce), Payload { msg: texte, aad: &pour.authentifie() })
            .map_err(|_| perdu())?;
        String::from_utf8(clair).map_err(|_| perdu())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    const MDP: &str = "MotDePasseFictif42";

    fn pour<'a>(serveur: &'a str, utilisateur: &'a str) -> Destinataire<'a> {
        Destinataire { serveur, port: 3306, utilisateur }
    }

    #[test]
    fn chiffrement_lie_a_la_connexion_et_a_la_cle() {
        let t = tempfile::tempdir().unwrap();
        let s = Secrets { cle_data: t.path().join("cle"), ..Default::default() };
        let c = s.chiffrer(MDP, &pour("serveur.local", "lecteur")).unwrap();
        assert!(!c.contains(MDP) && !c.contains(&hexa(MDP.as_bytes())));
        assert_ne!(c, s.chiffrer(MDP, &pour("serveur.local", "lecteur")).unwrap(), "nonce aléatoire");
        assert_eq!(s.dechiffrer(&c, &pour("SERVEUR.local", "lecteur")).unwrap(), MDP);
        assert_eq!(std::fs::metadata(t.path().join("cle")).unwrap().permissions().mode() & 0o777, 0o600);
        // Déplacé vers une autre connexion.
        let port = Destinataire { port: 3307, ..pour("serveur.local", "lecteur") };
        for autre in [pour("ailleurs.local", "lecteur"), pour("serveur.local", "autre"), port] {
            assert!(s.dechiffrer(&c, &autre).is_err(), "{autre:?}");
        }
        for abime in ["", "zz", "é", &c[..40], &format!("{c}00")] {
            assert!(s.dechiffrer(abime, &pour("serveur.local", "lecteur")).is_err());
        }
        // Clé déclarée illisible : jamais remplacée par celle de /data.
        let declaree = Secrets { cle: Some(t.path().join("absente")), ..s.clone() };
        assert!(declaree.dechiffrer(&c, &pour("serveur.local", "lecteur")).is_err());
        assert!(declaree.chiffrer(MDP, &pour("serveur.local", "lecteur")).is_err());
        assert!(!t.path().join("absente").exists());
        std::fs::write(t.path().join("autre"), format!("{}\n", "ab".repeat(32))).unwrap();
        let autre = Secrets { cle: Some(t.path().join("autre")), ..s.clone() };
        assert!(autre.dechiffrer(&c, &pour("serveur.local", "lecteur")).is_err(), "autre clé");
        let c = autre.chiffrer(MDP, &pour("serveur.local", "lecteur")).unwrap();
        assert_eq!(autre.dechiffrer(&c, &pour("serveur.local", "lecteur")).unwrap(), MDP);
        std::fs::remove_file(t.path().join("cle")).unwrap();
        assert!(s.dechiffrer(&c, &pour("serveur.local", "lecteur")).is_err() && !t.path().join("cle").exists());
    }

    #[test]
    fn fichier_secret_pour_un_seul_serveur() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("mdp");
        std::fs::write(&f, format!(" {MDP} \r\n")).unwrap();
        let mut s = Secrets { fichier: Some(f.clone()), serveur: lire_serveur("nas.local"), ..Default::default() };
        assert_eq!(s.du_fichier(&pour("NAS.local", "u")).unwrap(), format!(" {MDP} "), "fin de ligne seule retirée");
        let e = s.du_fichier(&pour("ailleurs", "u")).unwrap_err();
        assert!(e.contains("nas.local:3306") && !e.contains(MDP));
        s.serveur = None;
        assert!(s.du_fichier(&pour("nas.local", "u")).unwrap_err().contains("COMICRUST_MYSQL_SERVEUR"));
        std::fs::remove_file(f).unwrap();
        s.serveur = lire_serveur("nas.local");
        assert!(s.du_fichier(&pour("nas.local", "u")).is_err());
    }

    #[test]
    fn serveur_et_port() {
        let l = |t| lire_serveur(t).map(|(h, p)| format!("{h} {p}"));
        assert_eq!(l("nas").as_deref(), Some("nas 3306"));
        assert_eq!(l(" nas:3307 ").as_deref(), Some("nas 3307"));
        assert_eq!(l("[fd00::1]:3307").as_deref(), Some("fd00::1 3307"));
        assert_eq!(l("fd00::1").as_deref(), Some("fd00::1 3306"));
        for non in ["", "nas:", "nas:x", "nas:0", ":3306"] {
            assert_eq!(l(non), None, "{non}");
        }
    }
}
