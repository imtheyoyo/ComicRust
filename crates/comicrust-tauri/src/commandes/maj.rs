//! Famille « maj » : mise à jour intégrée de ComicRust (contrat : docs/tauri/ipc-maj.md, module
//! [`crate::maj`]) et mise à jour des scripts d'exemple (docs/tauri/ipc-scripts-maj.md, module
//! [`crate::scripts_maj`]). Vérification et installation dans des fils à part ; résultat et
//! progression par les événements `maj://statut` et `maj://progression` (émis par le service `Maj`,
//! branché sur l'`Emetteur` à l'assemblage).
//!
//! `Maj` et `MajScripts` n'existent que sous `cfg(any(test, feature = "app"))` (réseau `ureq`) :
//! les commandes ont la même condition ; sans elle, la tranche est vide.
//!
//! **Restent en Tauri seul** (dans `app.rs` et `tauri_seul.txt`) :
//! - `maj_regler` : lit le JSON brut de l'appel (`tauri::ipc::Request`) pour distinguer champ absent
//!   et `null` ;
//! - `maj_redemarrer` : ferme l'application par `AppHandle::exit`, sans équivalent neutre.

use super::macros::{commande, tranche};
#[cfg(any(test, feature = "app"))]
use crate::maj::{EtatMaj, Maj};
#[cfg(any(test, feature = "app"))]
use crate::scripts::{EtatScripts, Scripts};
#[cfg(any(test, feature = "app"))]
use crate::scripts_maj::{BilanScripts, MajScripts, VerifScripts};

commande! {
    /// Version, réglages, statut courant, installation possible ou non.
    #[cfg(any(test, feature = "app"))]
    maj_etat(maj: &Maj; ) -> Result<EtatMaj, String>
    { famille: "maj", ecrit: false, local: false, mode: async, chemins: [] }
    {
        Ok(maj.etat())
    }
}

commande! {
    /// Lance la vérification en arrière-plan (`manuel` : afficher aussi « à jour » et les erreurs).
    #[cfg(any(test, feature = "app"))]
    maj_verifier(maj: &Maj; manuel: Option<bool>) -> Result<(), String>
    { famille: "maj", ecrit: false, local: false, mode: sync, chemins: [] }
    {
        maj.verifier(manuel.unwrap_or(true));
        Ok(())
    }
}

commande! {
    /// Télécharge, vérifie (SHA-256) et installe la release `tag` de la dernière vérification.
    #[cfg(any(test, feature = "app"))]
    maj_installer(maj: &Maj; tag: String) -> Result<(), String>
    { famille: "maj", ecrit: true, local: false, mode: sync, chemins: [] }
    {
        maj.installer(&tag)
    }
}

commande! {
    /// Ouvre une page de `https://github.com/imtheyoyo/ComicRust/` dans le navigateur par défaut
    /// (page de la release, liens des notes de version) ; toute autre adresse est refusée.
    maj_ouvrir_page(; url: String) -> Result<(), String>
    { famille: "maj", ecrit: false, local: true, mode: async, chemins: [] }
    {
        crate::maj::ouvrir_page(&url)
    }
}

commande! {
    /// Compare les scripts installés au lot publié sur GitHub (lecture seule).
    #[cfg(any(test, feature = "app"))]
    scripts_maj_verifier(maj_scripts: &MajScripts; ) -> Result<VerifScripts, String>
    { famille: "maj", ecrit: false, local: false, mode: async, chemins: [] }
    {
        maj_scripts.verifier()
    }
}

/// Résultat de `scripts_maj_installer` : bilan et état des scripts relus.
#[cfg(any(test, feature = "app"))]
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultatMajScripts {
    /// Bilan de l'installation.
    pub bilan: BilanScripts,
    /// État des scripts relus après l'installation.
    pub etat: EtatScripts,
}

commande! {
    /// Installe les fichiers choisis du lot publié (tout ou rien), puis relit le dossier des scripts.
    #[cfg(any(test, feature = "app"))]
    scripts_maj_installer(maj_scripts: &MajScripts, maj: &Maj, scripts: &Scripts; chemins: Vec<String>)
        -> Result<ResultatMajScripts, String>
    { famille: "maj", ecrit: true, local: false, mode: async, chemins: [] }
    {
        if maj.installation_en_cours() {
            return Err("une mise à jour de ComicRust est en cours : attendre sa fin".into());
        }
        if scripts.occupe() {
            return Err(
                "un script est en cours (ou un automatisme) : attendre sa fin avant de mettre les scripts à jour".into()
            );
        }
        let bilan = maj_scripts.installer(&chemins)?;
        Ok(ResultatMajScripts { bilan, etat: scripts.recharger() })
    }
}

#[cfg(any(test, feature = "app"))]
tranche!(maj_etat, maj_verifier, maj_installer, maj_ouvrir_page, scripts_maj_verifier, scripts_maj_installer);

// Sans réseau (ni `app` ni tests) : seule la commande qui ne dépend pas de `Maj`.
#[cfg(not(any(test, feature = "app")))]
tranche!(maj_ouvrir_page);
