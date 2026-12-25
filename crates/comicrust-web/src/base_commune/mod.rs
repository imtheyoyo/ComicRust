//! Base commune réglée par un administrateur : la base MySQL de ComicRack, en lecture seule sauf ses fiches sur choix
//! explicite, ou celle de ComicRust, écrite par les administrateurs.
//! Contrat : `docs/docker/API.md`, section 11.
//!
//! - réglage dans `<data>/serveur/base-commune.json` (`0600`), mot de passe à part ([`secret`]) ;
//! - une seule [`SourceCommune`] par réglage, partagée par les comptes ;
//! - copie d'une bibliothèque vers une autre ([`migration`]) ;
//! - bibliothèque choisie par chaque compte dans son profil ([`choix`]).
//!
//! Un changement remplace les profils concernés ([`Profils::remplacer`]) : ils ne gardent rien de l'ancien
//! réglage. Verrous, dans l'ordre : `travaux`, place d'un compte, `etat` (bref, jamais tenu pendant un accès
//! au disque des livres ou à MySQL).

mod ancien;
pub mod choix;
pub mod migration;
pub mod secret;

use crate::bac::{Bac, Mode};
use crate::comptes::{Magasin, Utilisateur};
use crate::config::Config;
use crate::http::Serveur;
use crate::profils::{Profil, Profils};
use crate::Erreur;
use choix::{Bibliotheque, Choix};
use comicrust_core::chemins::{self, Correspondance, Correspondances, ErreurCorrespondance, LimitesProposition};
use comicrust_core::db::{self, Cadre, DbConfig};
use comicrust_core::scanner::iso_time;
use comicrust_core::store::copie::{self, EtatSchema};
use comicrust_core::store::{Store, StoreConfig, SQLITE_FILE_NAME};
use comicrust_tauri::commune::{self, CibleBase, SourceCommune, COMICDB_MAX, INJOIGNABLE};
use secret::{Destinataire, Secrets};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// Commandes de session de la base commune, jamais par MCP.
pub const COMMANDES: &[&str] = &[
    "base_lire",
    "base_tester",
    "base_definir",
    "base_retirer",
    "base_apercu_chemins",
    "base_proposer_chemins",
    "base_controler_comicdb",
    "base_choisir",
];
/// Étape 2 : base MySQL de ComicRust et migration.
pub const MIGRATION: &str = "migration_";

const DELAI_APERCU: Duration = Duration::from_secs(10);
/// Attente d'une réponse de MySQL pour créer un schéma, basculer ou effacer.
const DELAI_TRAVAIL: Duration = Duration::from_secs(30);
/// Délai avant de réessayer, annoncé avec un `503`.
const REESSAYER: u64 = 30;

/// Écriture atomique, lisible du seul serveur (`0600`).
pub(crate) fn ecrire_prive(chemin: &Path, contenu: &impl Serialize) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = chemin.with_extension("json.tmp");
    let _ = std::fs::remove_file(&tmp);
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
    f.write_all(&serde_json::to_vec_pretty(contenu)?)?;
    f.sync_all()?;
    std::fs::rename(&tmp, chemin)
}

/// Commande de ce module ?
pub fn est_commande(nom: &str) -> bool {
    COMMANDES.contains(&nom) || nom.starts_with("base_") || nom.starts_with(MIGRATION)
}

/// Ce que ce compte ne peut pas faire sur la base commune (`None` : tout lui est permis).
pub fn refus_commune(source: &SourceCommune, admin: bool) -> Option<&'static str> {
    match (source.modifiable(admin), source.fiches_modifiables(admin)) {
        (true, _) => None,
        (_, true) => Some(commune::FICHES_SEULEMENT),
        _ => Some(db::LECTURE_SEULE),
    }
}

pub fn injoignable(message: impl Into<String>) -> Erreur {
    Erreur { statut: 503, message: message.into(), attendre: Some(REESSAYER) }
}

// ───────────────────────────── Réglage enregistré ─────────────────────────────

/// Connexion MySQL enregistrée.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ConnexionEnregistree {
    serveur: String,
    port: u16,
    utilisateur: String,
    base: String,
    /// Mot de passe saisi, chiffré ; absent : celui du fichier secret.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    chiffre: Option<String>,
}

fn cible_comicrack() -> CibleBase {
    CibleBase::Comicrack
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Reglage {
    #[serde(default = "cible_comicrack")]
    cible: CibleBase,
    #[serde(flatten)]
    connexion: ConnexionEnregistree,
    comicdb: Option<PathBuf>,
    /// Base de ComicRack : les administrateurs modifient les fiches. Absent (0.3.0) : lecture seule.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    ecriture: bool,
    ouverte_aux_comptes: bool,
    correspondances: Vec<Correspondance>,
}

impl ConnexionEnregistree {
    fn destinataire(&self) -> Destinataire<'_> {
        Destinataire { serveur: &self.serveur, port: self.port, utilisateur: &self.utilisateur }
    }

    fn mot_de_passe(&self, secrets: &Secrets) -> Result<String, String> {
        if secrets.par_fichier() {
            return secrets.du_fichier(&self.destinataire());
        }
        let chiffre = self.chiffre.as_deref().ok_or("mot de passe absent : le saisir à nouveau")?;
        secrets.dechiffrer(chiffre, &self.destinataire())
    }

    /// Même base, même utilisateur ; d'où vient le mot de passe ne compte pas.
    fn meme_base(&self, autre: &Self) -> bool {
        self.destinataire() == autre.destinataire() && self.base == autre.base
    }

    fn avec(&self, mot_de_passe: String) -> DbConfig {
        connexion(&self.destinataire(), &self.base, mot_de_passe)
    }

    /// Connexion en lecture seule, mot de passe relu.
    fn config(&self, secrets: &Secrets) -> Result<DbConfig, String> {
        self.mot_de_passe(secrets).map(|m| self.avec(m))
    }
}

/// Seul endroit du serveur qui compose une connexion MySQL : lecture seule d'office. [`SourceCommune::config`]
/// ajoute la table de correspondance et, s'il y a lieu, le droit d'écrire ; [`en_ecriture`] sert à créer une
/// base de ComicRust ou à y copier une bibliothèque.
fn connexion(pour: &Destinataire, base: &str, mot_de_passe: String) -> DbConfig {
    DbConfig {
        host: pour.serveur.to_string(),
        port: pour.port,
        user: pour.utilisateur.to_string(),
        password: mot_de_passe,
        database: base.to_string(),
        cadre: Cadre { lecture_seule: true, ..Cadre::default() },
    }
}

/// Base de ComicRust à créer ou à remplir. `table` : voir [`Cadre`].
fn en_ecriture(cfg: DbConfig, table: Correspondances) -> DbConfig {
    cfg.avec_cadre(Cadre { lecture_seule: false, correspondances: Some(table), ..Cadre::default() })
}

/// Table sans ligne : la base a les chemins du conteneur.
fn table_vide() -> Correspondances {
    Correspondances::enregistrees(&[]).expect("table vide")
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
struct Fichier {
    /// Augmente à chaque réglage, retrait compris.
    revision: u64,
    reglage: Option<Reglage>,
    /// Profil de l'administrateur qui a déclaré sien l'avancement de ComicRack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    suit_comicrack: Option<String>,
}

#[derive(Default)]
struct Etat {
    fichier: Fichier,
    source: Option<Arc<SourceCommune>>,
}

/// Connexion saisie. Lue champ par champ : une erreur nomme le champ, jamais sa valeur.
struct Saisie {
    serveur: String,
    port: u16,
    utilisateur: String,
    base: String,
    mot_de_passe: Option<String>,
}

impl Saisie {
    fn lire(v: &Value) -> Result<Saisie, Erreur> {
        let m = v.as_object().ok_or_else(|| Erreur::invalide("« connexion » doit être un objet"))?;
        let texte = |nom: &str| -> Result<String, Erreur> {
            let t = m.get(nom).and_then(Value::as_str).map(str::trim).unwrap_or_default();
            if t.is_empty() || t.len() > 255 || t.chars().any(char::is_control) {
                return Err(Erreur::invalide(format!("connexion : « {nom} » manquant ou incorrect")));
            }
            Ok(t.to_string())
        };
        let port = match m.get("port") {
            None | Some(Value::Null) => 3306,
            Some(p) => p
                .as_u64()
                .and_then(|p| u16::try_from(p).ok())
                .filter(|p| *p > 0)
                .ok_or_else(|| Erreur::invalide("connexion : « port » incorrect"))?,
        };
        let mot_de_passe = match m.get("motDePasse") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) if s.len() <= 1024 => Some(s.clone()),
            Some(_) => return Err(Erreur::invalide("connexion : « motDePasse » incorrect")),
        };
        Ok(Saisie {
            serveur: texte("serveur")?,
            port,
            utilisateur: texte("utilisateur")?,
            base: texte("base")?,
            mot_de_passe,
        })
    }

    fn destinataire(&self) -> Destinataire<'_> {
        Destinataire { serveur: &self.serveur, port: self.port, utilisateur: &self.utilisateur }
    }
}

/// Bibliothèque d'un compte à l'ouverture de son profil.
pub enum Source {
    Personnelle,
    Commune {
        source: Arc<SourceCommune>,
        suit_comicrack: bool,
    },
    /// Base commune choisie, mais retirée ou fermée aux comptes : rien n'est ouvert à sa place.
    Fermee(String),
    /// Base commune retirée : le compte doit choisir.
    AChoisir,
}

fn revision_depassee() -> Erreur {
    Erreur::nouvelle(409, "Le réglage de la base commune a été changé par un autre administrateur : le relire.")
}

fn deja_suivi() -> Erreur {
    Erreur::nouvelle(409, "Un autre administrateur suit déjà l'avancement de ComicRack.")
}

fn booleen(m: &Map<String, Value>, nom: &str) -> Result<bool, Erreur> {
    m.get(nom)
        .and_then(Value::as_bool)
        .ok_or_else(|| Erreur::invalide(format!("arguments invalides : « {nom} » (vrai ou faux) attendu")))
}

fn correspondances(v: &Value) -> Result<Vec<Correspondance>, Erreur> {
    let attendu = || Erreur::invalide("arguments invalides : « correspondances » (liste de base et dossier) attendu");
    let texte = |c: &Value, n: &str| c.get(n).and_then(Value::as_str).map(str::to_string).ok_or_else(attendu);
    let lignes = v.as_array().ok_or_else(attendu)?;
    if lignes.len() > chemins::LIGNES_MAX {
        return Err(Erreur::invalide(format!("{} correspondances au plus.", chemins::LIGNES_MAX)));
    }
    lignes
        .iter()
        .map(|c| Ok(Correspondance { base: texte(c, "base")?, dossier: PathBuf::from(texte(c, "dossier")?) }))
        .collect()
}

fn erreur_table(e: ErreurCorrespondance) -> Erreur {
    match e {
        ErreurCorrespondance::Invalide(m) => Erreur::invalide(m),
        ErreurCorrespondance::Interdite(m) => Erreur::refus(m),
    }
}

fn lire_cible(m: &Map<String, Value>) -> Result<CibleBase, Erreur> {
    match m.get("cible").and_then(Value::as_str) {
        Some("comicrack") => Ok(CibleBase::Comicrack),
        Some("autonome") => Ok(CibleBase::Autonome),
        _ => Err(Erreur::invalide("arguments invalides : « cible » (comicrack ou autonome) attendu")),
    }
}

// ───────────────────────────── Service ─────────────────────────────

/// Voir [`BaseCommune::pour_analyse`].
pub struct CommuneActuelle {
    pub source: Arc<SourceCommune>,
    /// Change avec le serveur, le port ou la base.
    pub identite: String,
    pub ouverte: bool,
}

impl CommuneActuelle {
    /// `None` : base de ComicRack, dont les dossiers ne s'analysent pas ici.
    pub fn modifiable(self) -> Option<Self> {
        self.source.modifiable(true).then_some(self)
    }

    /// Base ouverte avec les droits d'un administrateur, et sa connexion.
    pub fn ouvrir(&self) -> Result<(DbConfig, StoreConfig), String> {
        self.source.config(true).map(|c| (c.clone(), StoreConfig::MySql(c)))
    }
}

pub struct BaseCommune {
    chemin: PathBuf,
    secrets: Secrets,
    /// Racines de bibliothèque déclarées.
    bibliotheques: Vec<PathBuf>,
    etat: Arc<Mutex<Etat>>,
    /// Un réglage, un retrait ou un choix de compte à la fois.
    travaux: Mutex<()>,
    migration: Arc<migration::Migration>,
}

/// Ce que contient une base, sans rien y écrire.
struct Examen {
    version: String,
    schema: &'static str,
    /// Fichier de chaque livre, forme de la base.
    chemins: Vec<Option<String>>,
}

fn examiner(cible: CibleBase, cfg: &DbConfig) -> Result<Examen, String> {
    match cible {
        CibleBase::Comicrack => {
            let e = db::examiner(cfg).map_err(|e| e.to_string())?;
            Ok(Examen { version: e.version, schema: "present", chemins: e.chemins })
        }
        CibleBase::Autonome => {
            let version = db::version_serveur(cfg).map_err(|e| e.to_string())?;
            if db::est_comicrack(cfg).map_err(|e| e.to_string())? {
                return Ok(Examen { version, schema: "comicrack", chemins: Vec::new() });
            }
            let c = copie::examiner_cible(&copie::Cible::MySql(cfg.clone())).map_err(|e| e.to_string())?;
            let schema = match c.schema {
                EtatSchema::Absent => "absent",
                EtatSchema::Ancien => "ancien",
                EtatSchema::Present => "present",
                EtatSchema::Recent => "recent",
            };
            let chemins = if c.livres == 0 || c.schema == EtatSchema::Recent {
                Vec::new()
            } else {
                let source = copie::Source::Comicrust(StoreConfig::MySql(cfg.clone()));
                copie::chemins_source(&source).map_err(|e| e.to_string())?
            };
            Ok(Examen { version, schema, chemins })
        }
    }
}

impl BaseCommune {
    /// Relit le réglage. Rien n'empêche le serveur de démarrer : un problème va au journal, et la base reste
    /// hors ligne. `data` existe et est canonique.
    pub fn ouvrir(data: &Path, config: &Config) -> Result<BaseCommune, String> {
        // Toute connexion MySQL du serveur doit avoir un cadre : sinon elle est refusée par le cœur.
        db::exiger_cadre();
        let dossier = data.join("serveur");
        std::fs::create_dir_all(&dossier).map_err(|e| format!("{} : {e}", dossier.display()))?;
        let secrets = Secrets {
            fichier: config.mysql_mot_de_passe_fichier.clone(),
            serveur: config.mysql_serveur.as_deref().and_then(secret::lire_serveur),
            cle: config.cle_fichier.clone(),
            cle_data: dossier.join("cle"),
        };
        if secrets.par_fichier() && secrets.serveur.is_none() {
            eprintln!(
                "base commune : COMICRUST_MYSQL_MOT_DE_PASSE_FICHIER est sans effet sans COMICRUST_MYSQL_SERVEUR \
                 (hôte[:port])."
            );
        }
        let chemin = dossier.join("base-commune.json");
        let fichier = match std::fs::read(&chemin) {
            Ok(o) => serde_json::from_slice(&o).unwrap_or_else(|_| {
                // Gardé de côté : il ne sera pas écrasé par le prochain réglage.
                let cote = chemin.with_extension("json.illisible");
                let _ = std::fs::rename(&chemin, &cote);
                eprintln!("base commune : réglage illisible, mis de côté dans {}.", cote.display());
                Fichier::default()
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Fichier::default(),
            Err(e) => return Err(format!("{} : {e}", chemin.display())),
        };
        let base = BaseCommune {
            chemin,
            secrets,
            bibliotheques: config.bibliotheques.clone(),
            etat: Arc::default(),
            travaux: Mutex::default(),
            migration: Arc::new(migration::Migration::ouvrir(&dossier)),
        };
        if let Some(r) = &fichier.reglage {
            if let Err(e) = r.connexion.mot_de_passe(&base.secrets) {
                eprintln!("base commune hors ligne : {e}");
            }
        }
        let source = fichier.reglage.as_ref().and_then(|r| {
            let table = Correspondances::enregistrees(&r.correspondances)
                .inspect_err(|e| eprintln!("base commune hors ligne : {e}"));
            Some(base.source_de(r.clone(), table.ok()?))
        });
        *base.verrou() = Etat { fichier, source };
        if base.secrets.par_fichier() {
            ancien::surveiller(&base);
        }
        Ok(base)
    }

    fn verrou(&self) -> MutexGuard<'_, Etat> {
        self.etat.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn travailler(&self) -> MutexGuard<'_, ()> {
        self.travaux.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn source_de(&self, r: Reglage, table: Correspondances) -> Arc<SourceCommune> {
        let (secrets, comicdb) = (self.secrets.clone(), r.comicdb.clone());
        let connexion = r.connexion;
        let connexion = Box::new(move || connexion.config(&secrets));
        SourceCommune::avec_fiches(r.cible, connexion, table, comicdb, r.ecriture)
    }

    /// Change le réglage d'un seul tenant : `f` part de l'état actuel, le fichier est écrit, puis l'état change.
    /// Rien ne change si `f` ou l'écriture échoue.
    fn modifier(
        &self,
        f: impl FnOnce(&mut Fichier, &mut Option<Arc<SourceCommune>>) -> Result<(), Erreur>,
    ) -> Result<(), Erreur> {
        let mut g = self.verrou();
        let (mut fichier, mut source) = (g.fichier.clone(), g.source.clone());
        f(&mut fichier, &mut source)?;
        if fichier != g.fichier {
            ecrire_prive(&self.chemin, &fichier)
                .map_err(|e| Erreur::interne(format!("réglage de la base commune non enregistré : {e}")))?;
        }
        *g = Etat { fichier, source };
        Ok(())
    }

    // ───────────── Analyse automatique ─────────────

    /// Base commune en service, pour l'analyse automatique.
    pub fn pour_analyse(&self) -> Option<CommuneActuelle> {
        let g = self.verrou();
        let (source, r) = g.source.clone().zip(g.fichier.reglage.as_ref())?;
        let c = &r.connexion;
        let identite =
            crate::comptes::empreinte_jeton(&format!("{}\0{}\0{}", c.serveur.to_lowercase(), c.port, c.base));
        Some(CommuneActuelle { source, identite, ouverte: r.ouverte_aux_comptes })
    }

    /// Une copie est-elle en cours ?
    pub fn migration_en_cours(&self) -> bool {
        self.migration.refuser_pendant().is_err()
    }

    // ───────────── Comptes ─────────────

    /// Bibliothèque du compte `cle`, dont le profil est `dossier`.
    pub fn source_du_compte(&self, dossier: &Path, cle: &str, admin: bool) -> Source {
        match choix::lire(dossier) {
            Choix::Personnelle(_) => return Source::Personnelle,
            Choix::AFaire => return Source::AChoisir,
            Choix::Commune => {}
        }
        let g = self.verrou();
        match (&g.source, &g.fichier.reglage) {
            (Some(s), Some(r)) if admin || r.ouverte_aux_comptes => Source::Commune {
                source: s.clone(),
                suit_comicrack: admin
                    && r.cible == CibleBase::Comicrack
                    && g.fichier.suit_comicrack.as_deref() == Some(cle),
            },
            (Some(_), Some(_)) => Source::Fermee("La bibliothèque commune n'est plus ouverte aux comptes.".into()),
            _ => Source::Fermee("La bibliothèque commune n'est plus réglée sur ce serveur.".into()),
        }
    }

    /// Champ `base` de `capacites`.
    pub fn capacites(&self, profil: &Profil) -> Value {
        let source = profil.source();
        let admin = !profil.bac.perimetre().est_restreint();
        let offerte = {
            let g = self.verrou();
            g.source.is_some() && g.fichier.reglage.as_ref().is_some_and(|r| admin || r.ouverte_aux_comptes)
        };
        let mut choix = vec!["personnelle"];
        if offerte {
            choix.push("commune");
        }
        let (nom, motif) = match &*source {
            Source::Personnelle => {
                let choisie = matches!(choix::lire(profil.dossier()), Choix::Personnelle(true));
                (choisie.then_some("personnelle"), None)
            }
            Source::Commune { source, .. } => (Some("commune"), refus_commune(source, admin).map(str::to_string)),
            Source::Fermee(m) => (Some("commune"), Some(m.clone())),
            Source::AChoisir => (None, None),
        };
        let fiches = matches!(&*source, Source::Commune { source, .. } if source.fiches_modifiables(admin));
        let (libre, cible) = match &*source {
            Source::Personnelle => (nom.is_some(), None),
            Source::Commune { source, .. } => (source.modifiable(admin), Some(source.cible())),
            Source::Fermee(_) => (false, self.verrou().fichier.reglage.as_ref().map(|r| r.cible)),
            Source::AChoisir => (false, None),
        };
        let mut v = json!({
            "source": nom,
            "choix": choix,
            "cible": cible,
            "modifiable": libre || fiches,
            "fichesSeulement": fiches && !libre,
            "listesModifiables": libre,
            "analyse": libre,
            "suitComicrack": matches!(&*source, Source::Commune { suit_comicrack: true, .. }),
        });
        if let Some(m) = motif {
            v["motif"] = json!(m);
        }
        v
    }

    /// Compte supprimé : il ne suit plus ComicRack. N'attend aucun travail en cours sur la base.
    pub fn oublier_compte(&self, cle: &str) -> Result<(), Erreur> {
        self.declarer(cle, false)
    }

    /// Le compte `cle` suit l'avancement de ComicRack, ou cesse de le suivre.
    fn declarer(&self, cle: &str, suit: bool) -> Result<(), Erreur> {
        self.modifier(|fichier, _| {
            match fichier.suit_comicrack.as_deref() {
                Some(c) if c == cle && !suit => fichier.suit_comicrack = None,
                Some(c) if c != cle && suit => return Err(deja_suivi()),
                None if suit => fichier.suit_comicrack = Some(cle.to_string()),
                _ => {}
            }
            Ok(())
        })
    }

    // ───────────── Commandes ─────────────

    /// Exécute une commande `base_*` (bloquant). Les droits d'administration sont vérifiés par l'appelant,
    /// sauf pour `base_choisir`.
    pub fn executer(&self, d: &Dependances, u: &Utilisateur, nom: &str, args: &Value) -> Result<Value, Erreur> {
        let vide = Map::new();
        let m = match args {
            Value::Null => &vide,
            Value::Object(m) => m,
            _ => return Err(Erreur::invalide("arguments invalides : objet attendu")),
        };
        let delai =
            if nom.starts_with("base_") && nom != "base_definir" { commune::DELAI_COURT } else { DELAI_TRAVAIL };
        db::avec_delai(delai, || self.executer_commande(d, u, nom, m))
    }

    fn executer_commande(
        &self,
        d: &Dependances,
        u: &Utilisateur,
        nom: &str,
        m: &Map<String, Value>,
    ) -> Result<Value, Erreur> {
        match nom {
            "base_lire" => Ok(self.lire(d)),
            "base_tester" => self.tester(m),
            "base_definir" => self.definir(d, m),
            "base_retirer" => self.retirer(d, m),
            "base_apercu_chemins" => self.apercu(m),
            "base_proposer_chemins" => self.proposer(m),
            "base_controler_comicdb" => {
                let saisi = m.get("chemin").and_then(Value::as_str);
                let saisi =
                    saisi.ok_or_else(|| Erreur::invalide("arguments invalides : « chemin » (texte) attendu"))?;
                let chemin = self.verifier_comicdb(d.bac, saisi)?;
                let (listes, modifie) = commune::controler_comicdb(&chemin)
                    .map_err(|e| Erreur::invalide(format!("ComicDb.xml illisible : {e}.")))?;
                Ok(json!({ "chemin": chemin, "modifie": modifie.map(iso_time), "listes": listes }))
            }
            "base_choisir" => self.choisir(d, u, m),
            n if n.starts_with(MIGRATION) => self.migrer(d, u, n, m),
            _ => Err(Erreur::nouvelle(404, format!("Commande inconnue : {nom}"))),
        }
    }

    fn lire(&self, d: &Dependances) -> Value {
        let (f, source) = {
            let g = self.verrou();
            (g.fichier.clone(), g.source.clone())
        };
        let r = f.reglage.as_ref();
        let mot_de_passe = r.map(|r| r.connexion.mot_de_passe(&self.secrets));
        let defini = matches!(&mot_de_passe, Some(Ok(_)));
        let etat = match (&source, &mot_de_passe) {
            (None, _) => json!({ "enLigne": false }),
            (_, Some(Err(e))) => json!({ "enLigne": false, "message": e }),
            (Some(s), _) => {
                if s.etat().echec.is_none() && s.etat().nb_livres.is_none() {
                    // Aucun compte ne l'a encore ouverte depuis le démarrage.
                    match s.compter() {
                        Ok(_) => s.noter_succes(),
                        Err(e) => s.noter_echec(&e),
                    }
                }
                let e = s.etat();
                let mut v = json!({ "enLigne": e.echec.is_none(), "illisibles": e.illisibles });
                if let Some((_, m)) = e.echec {
                    v["message"] = json!(m);
                }
                if let Some(n) = e.nb_livres {
                    v["nbLivres"] = json!(n);
                }
                v
            }
        };
        let comicdb = source.as_ref().and_then(|s| s.listes()).map(|l| {
            let meta = std::fs::metadata(l.chemin()).ok().filter(|m| m.is_file());
            let mut v = json!({
                "chemin": l.chemin(),
                "present": meta.is_some(),
                // Date de la version affichée, la dernière valable.
                "modifie": l.lire().modifie.map(iso_time),
            });
            if let Some(e) = l.lire().erreur {
                v["erreur"] = json!(e);
            }
            v
        });
        let presentes = source.as_ref().map(|s| s.table().presentes()).unwrap_or_default();
        let lignes: Vec<Value> = r
            .map(|r| r.correspondances.as_slice())
            .unwrap_or_default()
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let present = presentes.get(i).copied().unwrap_or(false);
                json!({ "base": c.base, "dossier": c.dossier, "present": present })
            })
            .collect();
        let comptes: Vec<Value> = d
            .magasin
            .comptes()
            .iter()
            .map(|u| {
                let source = match choix::lire(&d.profils.dossier(&u.profil)) {
                    Choix::Personnelle(true) => Some("personnelle"),
                    Choix::Commune => Some("commune"),
                    _ => None,
                };
                let suit = f.suit_comicrack.as_deref() == Some(&u.profil);
                json!({ "identifiant": u.identifiant, "source": source, "suitComicrack": suit })
            })
            .collect();
        let origine = match (self.secrets.par_fichier(), defini) {
            (_, false) => "absent",
            (true, true) => "fichier",
            (false, true) => "saisi",
        };
        let cle = match (self.secrets.par_fichier(), &self.secrets.cle) {
            (true, _) => None,
            (false, Some(_)) => Some("fichier"),
            (false, None) => Some("data"),
        };
        json!({
            "configuree": r.is_some(),
            "revision": f.revision,
            "cible": r.map(|r| r.cible),
            "connexion": r.map(|r| &r.connexion).map(|r| json!({
                "serveur": r.serveur, "port": r.port, "utilisateur": r.utilisateur,
                "motDePasseDefini": defini, "base": r.base,
            })),
            "motDePasse": origine,
            "cle": cle,
            "ecriture": r.is_some_and(|r| r.cible == CibleBase::Autonome || r.ecriture),
            "ecriturePossible": true,
            "comicdb": comicdb,
            "ouverteAuxComptes": r.is_some_and(|r| r.ouverte_aux_comptes),
            "correspondances": lignes,
            "etat": etat,
            "comptes": comptes,
            "serveurImpose": self.secrets.serveur.as_ref().filter(|_| self.secrets.par_fichier())
                .map(|(s, p)| json!({ "serveur": s, "port": p })),
        })
    }

    /// Mot de passe d'une connexion saisie : fichier secret, saisie, ou celui déjà enregistré pour le même
    /// serveur, le même port et le même utilisateur.
    fn mot_de_passe(&self, s: &Saisie) -> Result<String, Erreur> {
        let pour = s.destinataire();
        if self.secrets.par_fichier() {
            if s.mot_de_passe.is_some() {
                return Err(Erreur::invalide("Le mot de passe vient du fichier secret : ne pas en saisir un autre."));
            }
            return self.secrets.du_fichier(&pour).map_err(Erreur::invalide);
        }
        if let Some(m) = &s.mot_de_passe {
            return Ok(m.clone());
        }
        let ancien = self
            .verrou()
            .fichier
            .reglage
            .clone()
            .map(|r| r.connexion)
            .filter(|c| pour.est(&c.serveur, c.port) && c.utilisateur == s.utilisateur);
        match ancien {
            Some(r) => r.mot_de_passe(&self.secrets).map_err(Erreur::invalide),
            None => Err(Erreur::invalide("Saisir le mot de passe de cette connexion.")),
        }
    }

    /// Connexion saisie, prête à être enregistrée (mot de passe chiffré, sauf s'il vient du fichier secret).
    fn a_enregistrer(&self, s: Saisie) -> Result<ConnexionEnregistree, Erreur> {
        let mdp = self.mot_de_passe(&s)?;
        let chiffre = if self.secrets.par_fichier() {
            None
        } else {
            Some(self.secrets.chiffrer(&mdp, &s.destinataire()).map_err(Erreur::interne)?)
        };
        Ok(ConnexionEnregistree { serveur: s.serveur, port: s.port, utilisateur: s.utilisateur, base: s.base, chiffre })
    }

    /// Base à examiner : celle de la demande, sinon celle qui est enregistrée.
    fn base_demandee(&self, m: &Map<String, Value>) -> Result<(CibleBase, DbConfig), Erreur> {
        if let Some(c) = m.get("connexion").filter(|c| !c.is_null()) {
            let cible = lire_cible(m)?;
            let s = Saisie::lire(c)?;
            let mdp = self.mot_de_passe(&s)?;
            return Ok((cible, connexion(&s.destinataire(), &s.base, mdp)));
        }
        let r = self.verrou().fichier.reglage.clone();
        let r = r.ok_or_else(|| Erreur::nouvelle(409, "Aucune base commune n'est réglée."))?;
        Ok((r.cible, r.connexion.config(&self.secrets).map_err(injoignable)?))
    }

    fn tester(&self, m: &Map<String, Value>) -> Result<Value, Erreur> {
        let cible = lire_cible(m)?;
        let s = Saisie::lire(m.get("connexion").unwrap_or(&Value::Null))?;
        let cfg = connexion(&s.destinataire(), &s.base, self.mot_de_passe(&s)?);
        let e = examiner(cible, &cfg).map_err(Erreur::invalide)?;
        let mut v = json!({
            "description": cfg.describe(),
            "version": e.version,
            "nbLivres": e.chemins.len(),
            "schema": e.schema,
            "chemins": chemins::genre_chemins(&e.chemins),
            "prefixes": chemins::prefixes(&e.chemins),
        });
        if cible == CibleBase::Comicrack {
            let motif = db::verifier_droits_fiches(&cfg).err().map(|e| e.to_string());
            v["ecriture"] = json!({ "possible": motif.is_none(), "motif": motif });
        }
        Ok(v)
    }

    fn verifier_revision(&self, m: &Map<String, Value>) -> Result<Fichier, Erreur> {
        let revision = m
            .get("revision")
            .and_then(Value::as_u64)
            .ok_or_else(|| Erreur::invalide("arguments invalides : « revision » (nombre) attendu"))?;
        let f = self.verrou().fichier.clone();
        if f.revision != revision {
            return Err(revision_depassee());
        }
        Ok(f)
    }

    /// Copie de `ComicDb.xml` choisie : fichier d'une racine, lisible.
    fn verifier_comicdb(&self, bac: &Bac, saisi: &str) -> Result<PathBuf, Erreur> {
        let chemin = bac.verifier(saisi, Mode::Lecture)?;
        let meta = std::fs::metadata(&chemin).map_err(|_| Erreur::invalide("ComicDb.xml introuvable."))?;
        if !meta.is_file() {
            return Err(Erreur::invalide("ComicDb.xml : ce n'est pas un fichier."));
        }
        if meta.len() > COMICDB_MAX {
            return Err(Erreur::invalide(format!(
                "ComicDb.xml : fichier de plus de {} Mio.",
                COMICDB_MAX / 1024 / 1024
            )));
        }
        Ok(chemin)
    }

    fn definir(&self, d: &Dependances, m: &Map<String, Value>) -> Result<Value, Erreur> {
        let cible = lire_cible(m)?;
        let ecriture = booleen(m, "ecriture")?;
        if cible == CibleBase::Autonome && !ecriture {
            return Err(Erreur::invalide("La base de ComicRust est modifiable par les administrateurs."));
        }
        // Fiches de la base de ComicRack.
        let fiches = ecriture && cible == CibleBase::Comicrack;
        let ouverte_aux_comptes = booleen(m, "ouverteAuxComptes")?;
        let saisie = Saisie::lire(m.get("connexion").unwrap_or(&Value::Null))?;
        let lignes = correspondances(m.get("correspondances").unwrap_or(&Value::Null))?;
        // Tout ce qui attend MySQL se fait sans verrou ; la révision, vérifiée de nouveau à la fin, dit si un autre
        // réglage est passé entre-temps.
        self.migration.refuser_pendant()?;
        let depart = self.verifier_revision(m)?;
        let ancien = depart.reglage;
        let confirmee = matches!(m.get("confirmerEcriture"), Some(Value::Bool(true)))
            || ancien.as_ref().is_some_and(|r| {
                let c = &r.connexion;
                // Vrai seulement pour une base de ComicRack.
                r.ecriture && saisie.destinataire().est(&c.serveur, c.port) && c.base == saisie.base
            });
        if fiches && !confirmee {
            return Err(Erreur::invalide(
                "Modifier les fiches de la base de ComicRack demande une confirmation explicite.",
            ));
        }
        let deja = ancien.as_ref().map(|r| r.correspondances.as_slice()).unwrap_or_default();
        let table = Correspondances::valider(&lignes, &self.bibliotheques, deja).map_err(erreur_table)?;
        let comicdb = match m.get("comicdb") {
            _ if cible == CibleBase::Autonome => None,
            None | Some(Value::Null) => None,
            Some(Value::String(s)) if s.trim().is_empty() => None,
            Some(Value::String(s)) => {
                let connu = ancien.as_ref().and_then(|r| r.comicdb.clone()).filter(|c| c.to_str() == Some(s));
                // Copie déjà réglée, absente un instant (remplacement en cours) : gardée.
                Some(connu.map_or_else(|| self.verifier_comicdb(d.bac, s), Ok)?)
            }
            Some(_) => return Err(Erreur::invalide("arguments invalides : « comicdb » (chemin) attendu")),
        };
        let connexion = self.a_enregistrer(saisie)?;
        let nouvelle_copie = comicdb.is_some() && comicdb != ancien.as_ref().and_then(|r| r.comicdb.clone());
        let correspondances = table.lignes().to_vec();
        let r = Reglage { cible, connexion, comicdb, ecriture: fiches, ouverte_aux_comptes, correspondances };
        let source = self.source_de(r.clone(), table);
        if cible == CibleBase::Autonome {
            // Tables créées ou mises à niveau. La base de ComicRack et une base qui reçoit une migration sont
            // refusées, sans rien y créer.
            let cfg = source.config(true).map_err(Erreur::invalide)?;
            if db::est_comicrack(&cfg).map_err(|e| Erreur::invalide(e.to_string()))? {
                return Err(Erreur::invalide(db::BASE_DE_COMICRACK));
            }
            Store::open(&StoreConfig::MySql(cfg)).map_err(|e| match e {
                comicrust_core::Error::Conflict(m) => Erreur::nouvelle(409, m),
                e => Erreur::invalide(e.to_string()),
            })?;
        }
        if fiches {
            let cfg = source.config(true).map_err(Erreur::invalide)?;
            db::verifier_droits_fiches(&cfg).map_err(|e| Erreur::invalide(e.to_string()))?;
        }
        // Ouverte et chargée d'abord : un réglage qui échoue n'est pas enregistré.
        source.charger(true, true).map_err(Erreur::invalide)?;
        if let Some(e) = source.listes().filter(|_| nouvelle_copie).and_then(|l| l.lire().erreur) {
            return Err(Erreur::invalide(format!("ComicDb.xml illisible : {e}.")));
        }
        let _travail = self.travailler();
        self.migration.refuser_pendant()?;
        self.modifier(|fichier, s| {
            if fichier.revision != depart.revision {
                return Err(revision_depassee());
            }
            fichier.revision += 1;
            if cible == CibleBase::Autonome {
                fichier.suit_comicrack = None;
            }
            fichier.reglage = Some(r);
            *s = Some(source);
            Ok(())
        })?;
        self.remplacer_profils(d, |_| Ok(()))?;
        Ok(self.lire(d))
    }

    /// Remplace le profil des comptes qui utilisent la base commune.
    fn remplacer_profils(&self, d: &Dependances, puis: impl Fn(&Path) -> Result<(), String>) -> Result<(), Erreur> {
        let mut echec = None;
        for u in d.magasin.comptes() {
            let dossier = d.profils.dossier(&u.profil);
            if choix::lire(&dossier) == Choix::Commune {
                let r = d.profils.remplacer(&u.profil, || puis(&dossier).map_err(Erreur::interne));
                echec = echec.or(r.err());
            }
        }
        echec.map_or(Ok(()), Err)
    }

    fn retirer(&self, d: &Dependances, m: &Map<String, Value>) -> Result<Value, Erreur> {
        let _travail = self.travailler();
        self.migration.refuser_pendant()?;
        self.verifier_revision(m)?;
        self.modifier(|fichier, source| {
            *fichier = Fichier { revision: fichier.revision + 1, ..Default::default() };
            *source = None;
            Ok(())
        })?;
        self.remplacer_profils(d, |dossier| choix::ecrire(dossier, None))?;
        Ok(Value::Null)
    }

    fn apercu(&self, m: &Map<String, Value>) -> Result<Value, Erreur> {
        let deja = self.verrou().fichier.reglage.clone().map(|r| r.correspondances).unwrap_or_default();
        let table = match m.get("correspondances") {
            None | Some(Value::Null) => Correspondances::enregistrees(&deja),
            Some(v) => Correspondances::valider(&correspondances(v)?, &self.bibliotheques, &deja),
        }
        .map_err(erreur_table)?;
        let (cible, cfg) = self.base_demandee(m)?;
        let e = examiner(cible, &cfg).map_err(injoignable)?;
        serde_json::to_value(chemins::apercu(&table, &e.chemins, DELAI_APERCU))
            .map_err(|e| Erreur::interne(e.to_string()))
    }

    fn proposer(&self, m: &Map<String, Value>) -> Result<Value, Erreur> {
        let (cible, cfg) = self.base_demandee(m)?;
        let e = examiner(cible, &cfg).map_err(injoignable)?;
        serde_json::to_value(chemins::proposer(&e.chemins, &self.bibliotheques, LimitesProposition::default()))
            .map_err(|e| Erreur::interne(e.to_string()))
    }

    fn choisir(&self, d: &Dependances, u: &Utilisateur, m: &Map<String, Value>) -> Result<Value, Erreur> {
        let source = match m.get("source").and_then(Value::as_str) {
            Some("personnelle") => Bibliotheque::Personnelle,
            Some("commune") => Bibliotheque::Commune,
            _ => return Err(Erreur::invalide("arguments invalides : « source » (personnelle ou commune) attendu")),
        };
        let (suivre, copier) = match m.get("avancement").and_then(Value::as_str) {
            None | Some("aucun") => (false, false),
            Some("personnelle") => (false, true),
            Some("comicrack") if !u.admin => {
                return Err(Erreur::refus("L'avancement de ComicRack est réservé à un administrateur."));
            }
            Some("comicrack") if source == Bibliotheque::Commune => (true, false),
            _ => return Err(Erreur::invalide("arguments invalides : « avancement » ne convient pas à ce choix")),
        };
        let vers_commune = source == Bibliotheque::Commune;
        let (commune, suivi) = {
            let g = self.verrou();
            let ouverte = g.fichier.reglage.as_ref().is_some_and(|r| u.admin || r.ouverte_aux_comptes);
            (g.source.clone().map(|s| (s, ouverte)), g.fichier.suit_comicrack.clone())
        };
        let dossier = d.profils.dossier(&u.profil);
        if copier && !dossier.join(SQLITE_FILE_NAME).is_file() {
            return Err(Erreur::invalide("Ce compte n'a pas de bibliothèque personnelle."));
        }
        let commune = match commune {
            Some((_, false)) if vers_commune || copier => {
                return Err(Erreur::refus("La bibliothèque commune n'est pas ouverte aux comptes."));
            }
            None if vers_commune || copier => {
                return Err(Erreur::nouvelle(409, "Aucune base commune n'est réglée."));
            }
            c => c.map(|(s, _)| s),
        };
        if suivre && commune.as_ref().is_some_and(|s| s.cible() != CibleBase::Comicrack) {
            return Err(Erreur::invalide("La bibliothèque commune ne vient pas de ComicRack."));
        }
        if suivre && suivi.as_ref().is_some_and(|s| *s != u.profil) {
            return Err(deja_suivi());
        }
        let montrer = |detail: String| injoignable(if u.admin { detail } else { INJOIGNABLE.into() });
        // MySQL est interrogé avant de prendre le moindre verrou : muet, il ne retarde que cette demande.
        let mut chargee = None;
        if let Some(s) = commune.as_ref().filter(|_| vers_commune || copier) {
            s.compter().map_err(montrer)?;
            s.noter_succes();
            if copier {
                let _tour = s.tour(DELAI_TRAVAIL).ok_or_else(|| injoignable(commune::CHARGEMENTS_EN_COURS))?;
                chargee = Some(s.charger(false, true).map_err(montrer)?.1);
            }
        }
        let _travail = self.travailler();
        d.profils.remplacer(&u.profil, || {
            // Vérifié la place du compte tenue : ni suppression ni changement de réglage ne peut plus s'intercaler.
            let compte = d.magasin.utilisateur(&u.identifiant);
            if !compte.is_some_and(|c| c.profil == u.profil && c.admin == u.admin) {
                return Err(Erreur::nouvelle(401, "Session expirée."));
            }
            if let Some(s) = &commune {
                let g = self.verrou();
                let meme = g.source.as_ref().is_some_and(|a| Arc::ptr_eq(a, s));
                if !meme && (vers_commune || copier) {
                    return Err(Erreur::nouvelle(409, "La bibliothèque commune vient de changer : recommencer."));
                }
            }
            if let Some(base) = chargee {
                let suit = suivi.as_ref() == Some(&u.profil);
                commune::copier_avancement(base, &dossier, suit, vers_commune)
                    .map_err(|e| Erreur::interne(format!("avancement non repris : {e}")))?;
            }
            self.declarer(&u.profil, suivre)?;
            choix::ecrire(&dossier, Some(source)).map_err(Erreur::interne)
        })?;
        Ok(Value::Null)
    }

    /// Le compte a configuré sa bibliothèque personnelle : c'est son choix.
    pub fn noter_personnelle(&self, dossier: &Path) -> Result<(), Erreur> {
        choix::ecrire(dossier, Some(Bibliotheque::Personnelle)).map_err(Erreur::interne)
    }
}

/// Ce dont les commandes ont besoin dans le serveur.
pub struct Dependances<'a> {
    pub serveur: &'a Arc<Serveur>,
    pub magasin: &'a Magasin,
    pub profils: &'a Profils,
    /// Bac d'un administrateur.
    pub bac: &'a Bac,
}

impl<'a> Dependances<'a> {
    pub fn de(serveur: &'a Arc<Serveur>) -> Self {
        Dependances { serveur, magasin: &serveur.magasin, profils: &serveur.profils, bac: &serveur.bac }
    }
}
