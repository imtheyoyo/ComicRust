//! Cible d'une copie : repère d'une copie inachevée, verrou MySQL, fichier provisoire, bascule.
//!
//! Le repère est une ligne `migration` de `comicrust_meta`, écrite avant la première donnée et retirée à la
//! bascule. Tant qu'il est là, [`Store::open`](crate::store::Store::open) refuse la base. Il porte un jeton
//! renouvelé à chaque reprise et relu dans chaque transaction : un programme resté en arrière (réseau coupé
//! puis rétabli) ne peut plus écrire dans la cible.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::lignes::colonnes;
use super::source::{annexe, hexa, requete_texte};
use super::{Cible, ErreurCopie};
use crate::db::DbConfig;
use crate::store::conn::{sqlite_err, Conn, Engine, Val};
use crate::store::schema::META;
use crate::Error;

const REPERE: &str = "migration";
/// Identifiant de la dernière copie basculée : une bascule relancée après une coupure se reconnaît.
const TERMINEE: &str = "migration_terminee";

/// Copie en cours dans une base, tel que le repère la décrit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Repere {
    pub id: String,
    pub jeton: String,
    /// Empreinte de la demande (source, options) : une reprise doit être la même.
    pub demande: String,
    pub verifiee: bool,
    pub debut: String,
    /// État de la source au début de la lecture.
    pub source: String,
    /// État de la cible après vérification.
    pub cible: String,
    /// Fusion dans une copie : état de la base copiée.
    pub origine: Option<String>,
}

fn meta(conn: &mut Conn, cle: &str) -> Result<Option<String>, Error> {
    requete_texte(conn, &format!("SELECT `value` FROM {META} WHERE `key` = ?"), &[Val::Text(cle.into())])
}

impl Repere {
    /// Repère d'une base, `None` s'il n'y en a pas (ou pas de table).
    pub fn lire(conn: &mut Conn) -> Result<Option<Self>, Error> {
        if colonnes(conn, META)?.is_empty() {
            return Ok(None);
        }
        let Some(texte) = meta(conn, REPERE)? else { return Ok(None) };
        serde_json::from_str(&texte).map(Some).map_err(|_| Error::Conflict("repère de migration illisible".into()))
    }

    /// À appeler dans une transaction. `REPLACE` : une seule ligne `migration`.
    pub fn ecrire(&self, conn: &mut Conn) -> Result<(), Error> {
        let texte = serde_json::to_string(self).map_err(|e| Error::Database(e.to_string()))?;
        conn.exec(
            &format!("REPLACE INTO {META} (`key`, `value`) VALUES (?, ?)"),
            &[Val::Text(REPERE.into()), Val::Text(texte)],
        )?;
        Ok(())
    }

    /// Transaction d'écriture dans la cible, refusée si la copie a été reprise ou effacée ailleurs.
    pub fn ecriture<T>(&self, conn: &mut Conn, f: impl FnOnce(&mut Conn) -> Result<T, Error>) -> Result<T, Error> {
        conn.write_tx(|conn| {
            let verrou = if conn.engine() == Engine::MySql { " FOR UPDATE" } else { "" };
            let sql = format!("SELECT `value` FROM {META} WHERE `key` = ?{verrou}");
            let texte = requete_texte(conn, &sql, &[Val::Text(REPERE.into())])?;
            let actuel = texte.and_then(|t| serde_json::from_str::<Repere>(&t).ok());
            if actuel.is_none_or(|a| a.id != self.id || a.jeton != self.jeton) {
                return Err(Error::Conflict("Cette migration a été reprise ou effacée ailleurs.".into()));
            }
            f(conn)
        })
    }

    /// Remplace le repère par la marque « terminée ».
    pub fn retirer(&self, conn: &mut Conn) -> Result<(), Error> {
        self.ecriture(conn, |conn| {
            conn.exec(&format!("DELETE FROM {META} WHERE `key` = ?"), &[Val::Text(REPERE.into())])?;
            conn.exec(
                &format!("REPLACE INTO {META} (`key`, `value`) VALUES (?, ?)"),
                &[Val::Text(TERMINEE.into()), Val::Text(self.id.clone())],
            )?;
            Ok(())
        })
    }
}

/// La copie `id` est-elle celle qui a été basculée en dernier dans cette base ?
pub(super) fn terminee(conn: &mut Conn, id: &str) -> Result<bool, Error> {
    Ok(!colonnes(conn, META)?.is_empty() && meta(conn, TERMINEE)?.as_deref() == Some(id))
}

/// Refuse une base où une copie n'est pas terminée.
pub(crate) fn refuser_incomplete(conn: &mut Conn) -> Result<(), Error> {
    // Une seule requête à chaque ouverture ; table absente : base neuve.
    match meta(conn, REPERE) {
        Ok(Some(_)) => Err(Error::Conflict(
            "Cette base est la cible d'une migration inachevée : reprends la migration, ou efface-la.".into(),
        )),
        _ => Ok(()),
    }
}

// ---------------------------------------------------------------------------------------
// Verrou MySQL
// ---------------------------------------------------------------------------------------

/// Verrou des opérations longues (analyse, migration) sur une base MySQL, tous conteneurs confondus. Tenu par
/// une connexion dédiée : MySQL le rend de lui-même si elle tombe. L'application Windows ne le prend pas.
///
/// La connexion peut être en lecture seule. Dans le serveur, son cadre doit être explicite
/// ([`crate::db::exiger_cadre`]).
pub struct VerrouLong {
    conn: Conn,
    nom: String,
    connexion: i64,
}

impl VerrouLong {
    /// `None` : déjà tenu par une autre opération.
    pub fn prendre(cfg: &DbConfig) -> Result<Option<Self>, Error> {
        Self::essayer(cfg).map_err(|e| match e {
            Error::Database(m) => Error::Database(cfg.sans_mot_de_passe(m)),
            e => e,
        })
    }

    fn essayer(cfg: &DbConfig) -> Result<Option<Self>, Error> {
        let mut conn = Conn::open_mysql(cfg)?;
        let base = requete_texte(&mut conn, "SELECT DATABASE()", &[])?.unwrap_or_default();
        // 64 caractères au plus pour un nom de verrou.
        let nom = format!("comicrust.{}.long", hexa(&Sha256::digest(base.to_lowercase())[..16]));
        let pris = requete_texte(&mut conn, "SELECT GET_LOCK(?, 0)", &[Val::Text(nom.clone())])?;
        let connexion = requete_texte(&mut conn, "SELECT CONNECTION_ID()", &[])?.and_then(|t| t.parse().ok());
        Ok((pris.as_deref() == Some("1")).then(|| Self { conn, nom, connexion: connexion.unwrap_or(-1) }))
    }

    /// Le verrou est-il toujours tenu ? À appeler de temps en temps pendant une opération longue.
    pub fn tenu(&mut self) -> bool {
        detenteur(&mut self.conn, &self.nom).is_ok_and(|c| c == Some(self.connexion))
    }

    /// `conn` est-elle sur le même serveur et la même base ? (Le nom du serveur ne suffit pas : adresse IP, alias.)
    pub(super) fn meme_base(&mut self, conn: &mut Conn) -> Result<bool, Error> {
        let base = |c: &mut Conn| requete_texte(c, "SELECT DATABASE()", &[]);
        Ok(base(conn)? == base(&mut self.conn)? && detenteur(conn, &self.nom)? == Some(self.connexion))
    }
}

impl Drop for VerrouLong {
    /// Rendu avant de fermer : MySQL ne traite la fermeture qu'un peu plus tard, et l'opération suivante
    /// trouverait la base encore occupée.
    fn drop(&mut self) {
        let _ = self.conn.query("SELECT RELEASE_LOCK(?)", &[Val::Text(self.nom.clone())]);
    }
}

fn detenteur(conn: &mut Conn, nom: &str) -> Result<Option<i64>, Error> {
    Ok(requete_texte(conn, "SELECT IS_USED_LOCK(?)", &[Val::Text(nom.into())])?.and_then(|t| t.parse().ok()))
}

// ---------------------------------------------------------------------------------------
// Fichiers
// ---------------------------------------------------------------------------------------

/// Fichier provisoire : `comicrust.db.migration`, à côté de la base.
pub(super) fn provisoire(chemin: &Path) -> PathBuf {
    annexe(chemin, ".migration")
}

pub(super) fn effacer_fichiers(chemin: &Path) -> Result<(), Error> {
    // Les annexes d'abord : un `-wal` resté seul serait pris pour celui d'un fichier recréé.
    for f in [annexe(chemin, "-wal"), annexe(chemin, "-shm"), annexe(chemin, "-journal"), chemin.to_path_buf()] {
        match std::fs::remove_file(&f) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    Ok(())
}

fn synchroniser(chemin: &Path) -> std::io::Result<()> {
    std::fs::OpenOptions::new().read(true).write(true).open(chemin)?.sync_all()
}

fn synchroniser_dossier(fichier: &Path) {
    // Sans effet (et sans gravité) là où un dossier ne s'ouvre pas.
    if let Some(d) = fichier.parent() {
        let _ = std::fs::File::open(d).and_then(|d| d.sync_all());
    }
}

/// Ramène la base à un seul fichier. Échoue si elle est ouverte ailleurs.
pub(super) fn refermer(conn: Conn, chemin: &Path) -> Result<(), ErreurCopie> {
    let Conn::Sqlite(c) = conn else { return Ok(()) };
    c.busy_timeout(Duration::from_secs(2)).map_err(sqlite_err)?;
    let mode = c.pragma_update_and_check(None, "journal_mode", "DELETE", |r| r.get::<_, String>(0));
    if !mode.is_ok_and(|m| m.eq_ignore_ascii_case("delete")) {
        return Err(ErreurCopie::Conflit(format!("{} est encore ouverte : ferme-la d'abord.", chemin.display())));
    }
    c.close().map_err(|(_, e)| sqlite_err(e))?;
    if annexe(chemin, "-wal").exists() {
        return Err(ErreurCopie::Conflit(format!("{} est encore ouverte : ferme-la d'abord.", chemin.display())));
    }
    Ok(())
}

/// Met le fichier provisoire à la place de la base. L'ancienne devient `comicrust.avant-<date>.db` ; à aucun
/// moment la base ne manque.
pub(super) fn remplacer(chemin: &Path) -> Result<Option<PathBuf>, ErreurCopie> {
    let nouveau = provisoire(chemin);
    refermer(Conn::open_sqlite(&nouveau)?, &nouveau)?;
    synchroniser(&nouveau).map_err(Error::from)?;
    let mut ancienne = None;
    if chemin.exists() {
        refermer(Conn::open_sqlite(chemin)?, chemin)?;
        super::point()?;
        let gardee = nom_avant(chemin);
        if std::fs::hard_link(chemin, &gardee).is_err() {
            // Système de fichiers sans liens physiques.
            std::fs::copy(chemin, &gardee).map_err(Error::from)?;
            synchroniser(&gardee).map_err(Error::from)?;
        }
        ancienne = Some(gardee);
    }
    super::point()?;
    std::fs::rename(&nouveau, chemin).map_err(Error::from)?;
    synchroniser_dossier(chemin);
    Ok(ancienne)
}

fn nom_avant(chemin: &Path) -> PathBuf {
    let base = chemin.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = chemin.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let date = chrono::Local::now().format("%Y-%m-%d-%H%M%S");
    (1..)
        .map(|n| if n == 1 { String::new() } else { format!("-{n}") })
        .map(|n| chemin.with_file_name(format!("{base}.avant-{date}{n}{ext}")))
        .find(|p| !p.exists())
        .unwrap_or_default()
}

impl Cible {
    /// Description sans mot de passe.
    pub fn describe(&self) -> String {
        match self {
            Cible::Fichier(p) => format!("SQLite {}", p.display()),
            Cible::MySql(c) => format!("MySQL {}", c.describe()),
        }
    }
}
