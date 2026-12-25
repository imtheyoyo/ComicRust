//! Ancien mot de passe MySQL, saisi puis remplacé par un fichier secret (`docs/docker/API.md`, section 11.11).
//!
//! Sa forme chiffrée ne quitte `/data` qu'une fois le fichier secret **essayé avec succès** auprès de MySQL : un fichier au
//! contenu faux ne doit pas faire perdre le seul bon mot de passe. Essayé au démarrage, puis régulièrement tant que le
//! serveur MySQL ne répond pas ou refuse.

use super::*;
use std::sync::Weak;

/// Entre deux essais.
const PERIODE: Duration = Duration::from_secs(60);

/// Lance les essais dans leur fil, s'il y a quelque chose à retirer. Le fil s'arrête avec la base commune.
pub(super) fn surveiller(base: &BaseCommune) {
    if a_essayer(&base.etat, &base.migration).is_empty() {
        return;
    }
    let (secrets, chemin) = (base.secrets.clone(), base.chemin.clone());
    let (etat, migration) = (Arc::downgrade(&base.etat), Arc::downgrade(&base.migration));
    let lance = std::thread::Builder::new().name("comicrust-ancien-secret".into()).spawn(move || {
        while !essayer(&secrets, &chemin, &etat, &migration) {
            std::thread::sleep(PERIODE);
        }
    });
    if let Err(e) = lance {
        eprintln!("base commune : ancien mot de passe non vérifié : {e}");
    }
}

/// Connexions qui ont encore un mot de passe chiffré.
fn a_essayer(etat: &Mutex<Etat>, migration: &migration::Migration) -> Vec<ConnexionEnregistree> {
    let g = etat.lock().unwrap_or_else(PoisonError::into_inner);
    let mut v: Vec<ConnexionEnregistree> = g.fichier.reglage.iter().map(|r| r.connexion.clone()).collect();
    drop(g);
    migration.connexions(|c| {
        v.push(c.clone());
        false
    });
    v.retain(|c| c.chiffre.is_some());
    v
}

/// Vrai s'il n'y a plus rien à faire. Aucun verrou n'est tenu pendant que MySQL répond.
fn essayer(secrets: &Secrets, chemin: &Path, etat: &Weak<Mutex<Etat>>, migration: &Weak<migration::Migration>) -> bool {
    let connexions = {
        let (Some(e), Some(m)) = (etat.upgrade(), migration.upgrade()) else { return true };
        a_essayer(&e, &m)
    };
    let mut reste = false;
    for c in &connexions {
        let pour = c.destinataire();
        let bon = secrets
            .du_fichier(&pour)
            .ok()
            .filter(|m| !m.is_empty())
            .is_some_and(|m| db::avec_delai(commune::DELAI_COURT, || db::version_serveur(&c.avec(m))).is_ok());
        let (Some(e), Some(m)) = (etat.upgrade(), migration.upgrade()) else { return true };
        if !bon {
            reste = true;
            continue;
        }
        // Un mot de passe vaut pour un serveur et un utilisateur, quelle que soit la base.
        let oublier = |x: &mut ConnexionEnregistree| x.destinataire() == pour && x.chiffre.take().is_some();
        let mut g = e.lock().unwrap_or_else(PoisonError::into_inner);
        let mut fichier = g.fichier.clone();
        if fichier.reglage.as_mut().is_some_and(|r| oublier(&mut r.connexion)) {
            match ecrire_prive(chemin, &fichier) {
                Ok(()) => {
                    g.fichier = fichier;
                    println!("Base commune : ancien mot de passe saisi retiré, le fichier secret le remplace.");
                }
                Err(e) => {
                    reste = true;
                    eprintln!("base commune : ancien mot de passe non retiré : {e}");
                }
            }
        }
        drop(g);
        m.connexions(oublier);
    }
    !reste
}
