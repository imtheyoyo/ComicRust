//! Fichiers retirés volontairement de la bibliothèque, mais laissés sur le disque (serveur) : une analyse que personne n'a
//! demandée ne les ajoute pas de nouveau.
//!
//! Table à part, `comicrust_removed`, créée au premier retrait. Le numéro de schéma ne change pas : une version antérieure,
//! ou l'application Windows sur la même base, l'ignore. Ses lignes peuvent donc être en retard sur les livres, et ne
//! valent que pour un fichier qui n'a **aucune** fiche ([`Store::retraits_valables`]).
//!
//! Chemins : comme ceux des livres, en forme de la base dans la table, en forme du conteneur ici.

use super::conn::{Conn, Engine, Val};
use super::schema::{self, BOOKS};
use super::Store;
use crate::library::LibraryBook;
use crate::scanner::{path_key, ScanReport};
use crate::Error;
use std::collections::HashSet;

pub(super) const RETRAITS: &str = "comicrust_removed";

/// Un fichier retiré, introuvable depuis ce temps, est oublié. Assez long pour un disque absent quelques semaines.
pub const OUBLI_SECONDES: i64 = 30 * 24 * 3600;

/// Fichier retiré de la bibliothèque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Retrait {
    /// Texte de la base.
    pub(super) texte: String,
    /// Forme du conteneur.
    pub fichier: String,
    pub taille: Option<u64>,
    /// Introuvable depuis (secondes depuis 1970).
    pub absent: Option<i64>,
}

pub(super) fn existe(conn: &mut Conn) -> Result<bool, Error> {
    let nom = Val::Text(RETRAITS.into());
    let lignes = match conn.engine() {
        Engine::Sqlite => conn.query("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?", &[nom])?,
        Engine::MySql => conn.query(
            "SELECT 1 FROM information_schema.tables WHERE table_schema = DATABASE() AND table_name = ?",
            &[nom],
        )?,
    };
    Ok(!lignes.is_empty())
}

/// Hors transaction : en MySQL, une création de table valide celle en cours.
pub(super) fn creer(conn: &mut Conn) -> Result<(), Error> {
    if existe(conn)? {
        return Ok(());
    }
    conn.batch(&match conn.engine() {
        Engine::Sqlite => format!(
            "CREATE TABLE IF NOT EXISTS {RETRAITS} (`path` TEXT NOT NULL PRIMARY KEY, `file_size` INTEGER, `absent` INTEGER)"
        ),
        // Clé : voir `comicrust_folders`.
        Engine::MySql => format!(
            "CREATE TABLE IF NOT EXISTS {RETRAITS} (`path_hash` CHAR(64) CHARACTER SET ascii NOT NULL PRIMARY KEY, \
             `path` TEXT CHARACTER SET utf8mb4 COLLATE utf8mb4_bin NOT NULL, `file_size` BIGINT, `absent` BIGINT) \
             ENGINE=InnoDB DEFAULT CHARSET=utf8mb4"
        ),
    })
}

/// Lignes de la table (`fichier` : texte de la base) ; vide si elle n'existe pas.
pub(super) fn lire(conn: &mut Conn) -> Result<Vec<Retrait>, Error> {
    if !existe(conn)? {
        return Ok(Vec::new());
    }
    let lignes = conn.query(&format!("SELECT `path`, `file_size`, `absent` FROM {RETRAITS} ORDER BY `path`"), &[])?;
    Ok(lignes
        .into_iter()
        .filter_map(|l| {
            let mut l = l.into_iter();
            let texte = l.next()?.into_text()?;
            let taille = l.next().and_then(|v| v.as_i64()).and_then(|t| u64::try_from(t).ok());
            Some(Retrait { fichier: texte.clone(), texte, taille, absent: l.next().and_then(|v| v.as_i64()) })
        })
        .collect())
}

/// Écrit ou remplace une ligne. La table existe.
pub(super) fn poser(conn: &mut Conn, r: &Retrait) -> Result<(), Error> {
    let entier = |n: Option<i64>| n.map_or(Val::Null, Val::Int);
    let texte = Val::Text(r.texte.clone());
    let taille = entier(r.taille.and_then(|t| i64::try_from(t).ok()));
    match conn.engine() {
        Engine::Sqlite => conn.exec(
            &format!("REPLACE INTO {RETRAITS} (`path`, `file_size`, `absent`) VALUES (?, ?, ?)"),
            &[texte, taille, entier(r.absent)],
        ),
        Engine::MySql => conn.exec(
            &format!(
                "REPLACE INTO {RETRAITS} (`path_hash`, `path`, `file_size`, `absent`) VALUES (SHA2(?, 256), ?, ?, ?)"
            ),
            &[texte.clone(), texte, taille, entier(r.absent)],
        ),
    }
    .map(drop)
}

fn effacer(conn: &mut Conn, textes: &[&str]) -> Result<(), Error> {
    let cle = match conn.engine() {
        Engine::Sqlite => "`path` = ?",
        Engine::MySql => "`path_hash` = SHA2(?, 256)",
    };
    for t in textes {
        conn.exec(&format!("DELETE FROM {RETRAITS} WHERE {cle}"), &[Val::Text(t.to_string())])?;
    }
    Ok(())
}

impl Store {
    /// Supprime des livres ([`Store::delete`]) en retenant le fichier de ceux de `retenus` : il est resté sur le disque.
    pub fn retirer(&mut self, ids: &[String], retenus: &[String]) -> Result<usize, Error> {
        if !retenus.is_empty() {
            self.exiger_ecriture()?;
            creer(&mut self.conn)?;
            self.ecrire(|conn| {
                for lot in retenus.chunks(200) {
                    let marques = vec!["?"; lot.len()].join(",");
                    let valeurs: Vec<Val> = lot.iter().map(|i| Val::Text(i.clone())).collect();
                    let sql = format!("SELECT {} FROM {BOOKS} WHERE `id` IN ({marques})", schema::column_list());
                    let mut livres = Vec::new();
                    conn.query_each(&sql, &valeurs, |l| {
                        livres.push(schema::book_from_row(l).0);
                        Ok(())
                    })?;
                    for b in livres {
                        if let Some(texte) = b.file.filter(|f| !f.trim().is_empty()) {
                            poser(conn, &Retrait { fichier: texte.clone(), texte, taille: b.file_size, absent: None })?;
                        }
                    }
                }
                Ok(())
            })?;
        }
        // Une coupure ici laisse des lignes dont la fiche existe encore : sans effet.
        self.delete(ids)
    }

    /// Fichiers retirés, en forme du conteneur.
    pub fn retraits(&mut self) -> Result<Vec<Retrait>, Error> {
        let mut tous = lire(&mut self.conn)?;
        if !tous.is_empty() {
            let mut passe = self.passe();
            tous.iter_mut().for_each(|r| r.fichier = passe.lire_texte(&r.texte));
        }
        Ok(tous)
    }

    /// Fichiers retirés qui n'ont pas de fiche parmi `livres` (toute la base) ; les autres sont revenus par un autre chemin
    /// (annulation, analyse manuelle, autre application) : ils sont effacés de la liste.
    pub fn retraits_valables<'a>(
        &mut self,
        livres: impl IntoIterator<Item = &'a LibraryBook>,
    ) -> Result<Vec<Retrait>, Error> {
        let tous = self.retraits()?;
        if tous.is_empty() {
            return Ok(tous);
        }
        let connus: HashSet<String> = livres.into_iter().filter_map(|b| b.file.as_deref().map(path_key)).collect();
        let (revenus, valables): (Vec<_>, Vec<_>) =
            tous.into_iter().partition(|r| connus.contains(&path_key(&r.fichier)));
        self.effacer_retraits(&revenus)?;
        Ok(valables)
    }

    /// Ces fichiers (forme du conteneur) ont de nouveau une fiche.
    pub fn oublier_retraits<'a>(&mut self, fichiers: impl IntoIterator<Item = &'a str>) -> Result<(), Error> {
        let cles: HashSet<String> = fichiers.into_iter().map(path_key).collect();
        if cles.is_empty() {
            return Ok(());
        }
        let mut revenus = self.retraits()?;
        revenus.retain(|r| cles.contains(&path_key(&r.fichier)));
        self.effacer_retraits(&revenus)
    }

    fn effacer_retraits(&mut self, lignes: &[Retrait]) -> Result<(), Error> {
        if lignes.is_empty() {
            return Ok(());
        }
        self.ecrire(|conn| effacer(conn, &lignes.iter().map(|r| r.texte.as_str()).collect::<Vec<_>>()))
    }

    /// Met la liste à jour après une analyse automatique qui a tenu compte de `retraits` : fichier déplacé suivi à sa
    /// nouvelle place, fichier introuvable depuis [`OUBLI_SECONDES`] oublié.
    pub fn suivre_retraits(&mut self, retraits: &[Retrait], r: &ScanReport, maintenant: i64) -> Result<(), Error> {
        if r.cancelled || retraits.is_empty() {
            return Ok(());
        }
        let (mut poses, mut oublies) = (Vec::new(), Vec::new());
        for x in retraits {
            if r.removed_absent.contains(&x.fichier) {
                match x.absent.filter(|t| *t <= maintenant) {
                    None => poses.push(Retrait { absent: Some(maintenant), ..x.clone() }),
                    Some(t) if maintenant - t >= OUBLI_SECONDES => oublies.push(x.clone()),
                    Some(_) => {}
                }
            } else if x.absent.is_some() && r.ignored.contains(&x.fichier) {
                poses.push(Retrait { absent: None, ..x.clone() });
            }
        }
        // L'ancienne place reste dans la liste : son disque peut n'être qu'absent.
        for (ancien, nouveau) in &r.removed_moved {
            let taille = retraits.iter().find(|x| x.fichier == *ancien).and_then(|x| x.taille);
            let mut passe = self.passe();
            // Sans forme dans la base commune : le fichier n'y serait pas ajouté non plus.
            if let Ok(texte) = passe.texte(None, nouveau) {
                poses.push(Retrait { texte, fichier: nouveau.clone(), taille, absent: None });
            }
        }
        if poses.is_empty() && oublies.is_empty() {
            return Ok(());
        }
        self.ecrire(|conn| {
            effacer(conn, &oublies.iter().map(|r| r.texte.as_str()).collect::<Vec<_>>())?;
            poses.iter().try_for_each(|r| poser(conn, r))
        })
    }
}

#[cfg(test)]
#[path = "retraits_tests.rs"]
mod tests;
