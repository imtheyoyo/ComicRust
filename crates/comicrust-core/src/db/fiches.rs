//! Écriture des fiches dans la base de ComicRack par le serveur (version Docker), sur choix explicite d'un
//! administrateur. Contrat : `docs/docker/API.md`, section 11.11.
//!
//! C'est la vraie base de l'utilisateur : ce module est plus strict que [`super::write`], dont il partage le
//! format des fiches et le protocole des compteurs.
//!
//! - La session reste `READ ONLY` : seule la transaction d'une fiche est ouverte `READ WRITE`. Tout le reste du
//!   serveur, suppression comprise, n'a pas ce droit.
//! - Deux `UPDATE` et rien d'autre : `comics` (`data`, `update_counter`) et `changes` (`update_counter`). La ligne
//!   de `changes` n'est jamais créée : sans elle, l'écriture est refusée.
//! - Une fiche n'est écrite que si elle a encore le compteur que le compte voyait ([`EcritureFiches`]) et si son
//!   texte n'a pas bougé depuis sa relecture : la condition est dans l'`UPDATE` lui-même.
//! - L'avancement de lecture n'est jamais écrit ([`element_admis`]).
//! - Le nouveau texte est comparé à l'ancien ([`verifier_intact`]) avant l'écriture, puis relu avant validation.

use std::borrow::Cow;
use std::sync::Arc;

use mysql::prelude::Queryable;
use mysql::{AccessMode, Conn, TxOpts};

use super::write::{
    canonical, chemins_en_base, pages_brutes, parse_doc, patch_comic_book_xml, tag_attrs, Outcome, PageBrute,
    STORAGE_GUID,
};
use super::{connect, db_err, fichier_de, nettoyer, Cadre, Change, DbConfig, Record};
use crate::chemins::Conversion;
use crate::Error;

/// Attente d'une ligne tenue par une autre connexion (ComicRack), en secondes.
const ATTENTE_VERROU: u32 = 10;

type Version = dyn Fn(&str) -> Option<i64> + Send + Sync;

/// Droit d'écrire les fiches d'une base de ComicRack, porté par le [`Cadre`] d'une connexion qui reste par
/// ailleurs en lecture seule.
#[derive(Clone)]
pub struct EcritureFiches(Arc<Version>);

impl EcritureFiches {
    /// `version` : compteur de la fiche (identifiant) telle que le compte la voit. `None` : fiche inconnue de lui,
    /// donc jamais écrite.
    pub fn nouvelle(version: impl Fn(&str) -> Option<i64> + Send + Sync + 'static) -> Self {
        Self(Arc::new(version))
    }

    pub(super) fn version(&self, id: &str) -> Option<i64> {
        (self.0)(id)
    }
}

// Simple lecture d'un compteur : une panique pendant l'appel ne laisse rien à moitié fait.
impl std::panic::UnwindSafe for EcritureFiches {}
impl std::panic::RefUnwindSafe for EcritureFiches {}

impl PartialEq for EcritureFiches {
    fn eq(&self, autre: &Self) -> bool {
        Arc::ptr_eq(&self.0, &autre.0)
    }
}

impl Eq for EcritureFiches {}

impl std::fmt::Debug for EcritureFiches {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EcritureFiches")
    }
}

/// Élément que le serveur peut écrire : champs du catalogue, pages, et ce qui décrit le fichier. La lecture (page,
/// date, nombre d'ouvertures), la marque « manquant » et le reste n'en sont pas.
fn element_admis(nom: &str) -> bool {
    const FICHIER: &[&str] = &["Pages", "PageCount", "ComicInfoIsDirty", "File", "FileSize", "FileModifiedTime"];
    FICHIER.contains(&nom) || crate::edit::field(nom).is_some_and(|d| d.name == nom)
}

/// Modifications admises. La date de création, vue du serveur, n'est pas celle que voit ComicRack : laissée telle
/// quelle.
fn admises(changes: &[Change]) -> Result<Vec<Change>, Error> {
    let mut out = Vec::with_capacity(changes.len());
    for c in changes {
        let nom = canonical(c.element.trim());
        // Date de modification illisible sur le disque : celle de la fiche reste.
        if nom == "FileCreationTime" || (nom == "FileModifiedTime" && c.value.is_none()) {
            continue;
        }
        if !element_admis(nom) {
            return Err(Error::Database(format!("« {nom} » ne s'écrit jamais dans la base de ComicRack")));
        }
        out.push(c.clone());
    }
    Ok(out)
}

/// Le chemin (forme du conteneur) peut-il être écrit dans la base ? À appeler avant de déplacer un fichier.
fn chemin_en_base(cfg: &DbConfig, nouveau: &str) -> Result<(), Error> {
    let refus = |m: String| Error::Database(format!("chemin refusé : {m}"));
    let Some(table) = &cfg.cadre.correspondances else { return Ok(()) };
    let texte = table.vers_base(std::path::Path::new(nouveau)).map_err(refus)?;
    verifier_longueur(&texte)
}

fn verifier_longueur(texte: &str) -> Result<(), Error> {
    let (n, max) = (texte.encode_utf16().count(), crate::edit::files::MAX_PATH_LEN);
    if n > max {
        return Err(Error::Database(format!(
            "chemin refusé : trop long pour ComicRack ({n} caractères, {max} au plus)"
        )));
    }
    Ok(())
}

/// Contrôles à faire **avant** de déplacer le fichier d'un livre : le nouveau chemin a une forme dans la base, et la
/// fiche est encore celle que le compte voit. Rend le texte actuel du chemin, pour pouvoir le remettre tel quel.
pub fn preparer_deplacement(cfg: &DbConfig, id: &str, nouveau: &str) -> Result<Option<String>, Error> {
    let Some(droit) = &cfg.cadre.fiches else { return Ok(None) };
    chemin_en_base(cfg, nouveau)?;
    let id = id.trim().to_ascii_lowercase();
    let fiches = super::fetch_records(cfg, std::slice::from_ref(&id))?;
    let r = fiches.get(&id).ok_or_else(|| Error::Database("livre absent de la base ComicRack".into()))?;
    if droit.version(&id) != Some(r.counter) {
        return Err(Error::Conflict("fiche modifiée entre-temps dans ComicRack : fichier laissé à sa place".into()));
    }
    Ok(fichier_de(&r.data))
}

/// Vérifie que seuls les éléments demandés diffèrent, tout le reste étant identique à l'octet près et dans le même
/// ordre.
fn verifier_intact(avant: &str, apres: &str, changes: &[Change]) -> Result<(), Error> {
    let vises: Vec<&str> = changes.iter().map(|c| canonical(c.element.trim())).collect();
    fn garde<'a>(xml: &'a str, vises: &[&str]) -> Result<Vec<&'a str>, Error> {
        let doc = parse_doc(xml)?;
        let (_, attributs) = tag_attrs(xml, doc.root_tag)?;
        let mut v = vec![&xml[..doc.root_tag.0]];
        v.extend(attributs.iter().filter(|a| !vises.contains(&a.name.as_str())).map(|a| &xml[a.start..a.end]));
        v.extend(doc.children.iter().filter(|c| !vises.contains(&c.name.as_str())).map(|c| &xml[c.start..c.end]));
        let fin = if doc.self_closing { Some(0) } else { xml[doc.root_close..].find('>').map(|i| i + 1) };
        v.push(&xml[doc.root_close + fin.unwrap_or(0)..]);
        Ok(v)
    }
    /// Ce que les pages ont d'inconnu, si la fiche a une liste de pages.
    fn pages(xml: &str) -> Result<(Vec<PageBrute>, bool), Error> {
        let doc = parse_doc(xml)?;
        let c = doc.children.iter().find(|c| c.name == "Pages");
        c.map_or(Ok(Default::default()), |c| pages_brutes(&xml[c.start..c.end]))
    }
    let pages_gardees = !vises.contains(&"Pages") || {
        let ((anciennes, autre), (nouvelles, _)) = (pages(avant)?, pages(apres)?);
        // Une page retirée de la liste emporte ce qu'elle avait ; pour les autres, tout doit y être.
        let mut perdues = anciennes.iter().filter(|a| {
            let meme = |b: &&PageBrute| b.image == a.image;
            nouvelles.iter().any(|b| meme(&b)) && !nouvelles.contains(a)
        });
        !autre && perdues.next().is_none()
    };
    if !pages_gardees || garde(avant, &vises)? != garde(apres, &vises)? {
        return Err(Error::Database("la fiche préparée change plus que les champs demandés : rien n'est écrit".into()));
    }
    Ok(())
}

/// Message lisible pour une écriture refusée par MySQL.
fn erreur_ecriture(e: mysql::Error) -> Error {
    let code = match &e {
        mysql::Error::MySqlError(m) => m.code,
        _ => 0,
    };
    Error::Database(match code {
        1044 | 1142 | 1143 | 1227 => format!("{SANS_DROIT} ({e})"),
        // MySQL 8 refuse de lui-même un caractère que la table ne sait pas garder ; en mode strict, MariaDB aussi.
        1366 | 3988 => format!("{TEXTE_PERDU} ({e})"),
        1290 | 1836 => format!("Le serveur MySQL est en lecture seule ({e})"),
        1205 | 1213 => format!("fiche occupée par une autre connexion (ComicRack ?) : réessayer ({e})"),
        _ => e.to_string(),
    })
}

/// Début du message quand l'utilisateur MySQL ne peut pas modifier les fiches.
pub const SANS_DROIT: &str = "L'utilisateur MySQL n'a pas le droit de modifier les fiches : il lui faut UPDATE sur \
                              les tables « comics » et « changes »";

fn en_ecriture() -> TxOpts {
    TxOpts::default().set_access_mode(Some(AccessMode::ReadWrite))
}

/// Connexion en lecture seule, prête à écrire des fiches une à une ([`ecrire`]).
pub(super) fn ouvrir(cfg: &DbConfig) -> Result<Conn, Error> {
    let mut conn = connect(cfg)?;
    conn.query_drop(format!("SET SESSION innodb_lock_wait_timeout = {ATTENTE_VERROU}")).map_err(db_err)?;
    Ok(conn)
}

/// Écrit une fiche, dans sa transaction. `version` : compteur de la fiche telle que l'appelant la connaît.
/// `avant_ecriture` : point d'arrêt des tests, entre la relecture et l'écriture.
pub(super) fn ecrire(
    cfg: &DbConfig,
    conn: &mut Conn,
    id: &str,
    changes: &[Change],
    version: Option<i64>,
    conv: Option<&mut Conversion>,
    avant_ecriture: &mut dyn FnMut(&str, usize),
) -> Result<Outcome, Error> {
    let changes = admises(changes)?;
    let ligne: Option<(Option<i64>, Option<String>)> =
        conn.exec_first("SELECT update_counter, data FROM comics WHERE id = ?", (id,)).map_err(db_err)?;
    let Some((compteur, data)) = ligne else { return Ok(Outcome::Missing) };
    let data = data.ok_or_else(|| Error::Database("fiche vide en base".into()))?;
    if version != Some(compteur.unwrap_or(0)) {
        return Ok(Outcome::Stale);
    }
    let changes = match conv {
        Some(conv) => chemins_en_base(&data, &changes, conv)?,
        None => Cow::Borrowed(changes.as_slice()),
    };
    let neuve = patch_comic_book_xml(&data, &changes)?;
    if neuve == data {
        return Ok(Outcome::Unchanged);
    }
    if let Some(f) = fichier_de(&neuve).filter(|f| fichier_de(&data).as_ref() != Some(f)) {
        verifier_longueur(&f)?;
    }
    verifier_intact(&data, &neuve, &changes)?;
    avant_ecriture(id, 0);
    let mut tx = conn.start_transaction(en_ecriture()).map_err(erreur_ecriture)?;
    // Une transaction abandonnée (`?`) est annulée, compteur compris.
    tx.exec_drop("UPDATE changes SET update_counter = COALESCE(update_counter, 0) + 1 WHERE id = ?", (STORAGE_GUID,))
        .map_err(erreur_ecriture)?;
    let numero: Option<Option<i64>> =
        tx.exec_first("SELECT update_counter FROM changes WHERE id = ?", (STORAGE_GUID,)).map_err(db_err)?;
    let numero = numero.flatten().ok_or_else(|| Error::Database(SANS_COMPTEUR.into()))?;
    tx.exec_drop(
        "UPDATE comics SET data = ?, update_counter = ? WHERE id = ? AND update_counter <=> ? \
         AND CAST(CONVERT(data USING utf8mb4) AS BINARY) = CAST(? AS BINARY)",
        (&neuve, numero, id, compteur, &data),
    )
    .map_err(erreur_ecriture)?;
    if tx.affected_rows() != 1 {
        tx.rollback().map_err(db_err)?;
        return Ok(Outcome::Stale);
    }
    let relue: Option<(Option<i64>, Option<String>)> =
        tx.exec_first("SELECT update_counter, data FROM comics WHERE id = ?", (id,)).map_err(db_err)?;
    let attendue = Some((Some(numero), Some(neuve)));
    if relue != attendue {
        return Err(Error::Database(TEXTE_PERDU.into()));
    }
    if let Err(e) = tx.commit() {
        // Coupure pendant la validation : la base dit ce qu'il en est.
        let faite = connect(cfg).and_then(|mut c| {
            c.exec_first::<(Option<i64>, Option<String>), _, _>(
                "SELECT update_counter, data FROM comics WHERE id = ?",
                (id,),
            )
            .map_err(db_err)
        });
        if faite.ok() != Some(attendue.clone()) {
            return Err(Error::Database(format!("écriture interrompue, fiche à vérifier : {e}")));
        }
    }
    let data = attendue.and_then(|(_, d)| d).unwrap_or_default();
    Ok(Outcome::Written(Record { data, counter: numero }, 0))
}

const TEXTE_PERDU: &str =
    "la base ne garde pas ce texte à l'identique (jeu de caractères de la table « comics ») : rien n'est écrit";
const SANS_COMPTEUR: &str = "La table « changes » n'a pas la ligne attendue de ComicRack : rien n'est écrit";

/// Les fiches de cette base peuvent-elles être modifiées avec cette connexion ? `Err` : le motif, à montrer à
/// l'administrateur, ou l'échec de la connexion. N'écrit rien : les `UPDATE` ne visent aucune ligne, dans une
/// transaction annulée.
pub fn verifier_droits_fiches(cfg: &DbConfig) -> Result<(), Error> {
    let cfg = cfg.clone().avec_cadre(Cadre { lecture_seule: true, ..Cadre::default() });
    controler_droits(&cfg).map_err(|e| nettoyer(&cfg, e))
}

fn controler_droits(cfg: &DbConfig) -> Result<(), Error> {
    let mut conn = ouvrir(cfg)?;
    // Sans transactions, une écriture interrompue ne s'annulerait pas.
    let tables: Vec<(String, Option<String>)> = conn
        .query(
            "SELECT LOWER(table_name), engine FROM information_schema.tables \
             WHERE table_schema = DATABASE() AND LOWER(table_name) IN ('comics', 'changes')",
        )
        .map_err(db_err)?;
    for nom in ["comics", "changes"] {
        let Some((_, moteur)) = tables.iter().find(|(t, _)| t == nom) else {
            return Err(Error::Database(format!("Table « {nom} » de ComicRack absente ou invisible")));
        };
        if !moteur.as_deref().is_some_and(|m| m.eq_ignore_ascii_case("InnoDB")) {
            return Err(Error::Database(format!(
                "La table « {nom} » n'est pas en InnoDB : une écriture interrompue ne pourrait pas être annulée"
            )));
        }
    }
    let lignes: Option<(u64, u64)> = conn
        .exec_first("SELECT COUNT(*), COUNT(CASE WHEN id = ? THEN 1 END) FROM changes", (STORAGE_GUID,))
        .map_err(db_err)?;
    if lignes != Some((1, 1)) {
        return Err(Error::Database(SANS_COMPTEUR.into()));
    }
    let mut tx = conn.start_transaction(en_ecriture()).map_err(erreur_ecriture)?;
    for sql in [
        "UPDATE comics SET data = data, update_counter = update_counter WHERE 1 = 0",
        "UPDATE changes SET update_counter = update_counter WHERE 1 = 0",
    ] {
        tx.query_drop(sql).map_err(erreur_ecriture)?;
    }
    tx.rollback().map_err(db_err)
}

#[cfg(test)]
#[path = "fiches_tests.rs"]
mod tests;
