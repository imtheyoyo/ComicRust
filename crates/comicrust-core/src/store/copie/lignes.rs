//! Lignes brutes des tables `comicrust_*` : lecture par pages à mémoire bornée, forme commune aux deux
//! moteurs, empreinte, limites de MySQL et écriture.

use sha2::{Digest, Sha256};

use crate::store::conn::{Conn, Engine, Val};
use crate::store::schema::{Kind, BOOKS, FIELD_COLUMNS, LISTS};
use crate::store::{statement_batches, MYSQL_BYTES_PER_STATEMENT, MYSQL_ROWS_PER_STATEMENT};
use crate::Error;

/// Livres par transaction (contrat, 11.7).
pub(super) const LOT: usize = 200;
/// Texte lu au plus en une fois (une ligne seule peut dépasser).
const OCTETS_PAR_PAGE: i64 = 8 * 1024 * 1024;

pub(super) type Ligne = Vec<Val>;
pub(super) type Empreinte = [u8; 32];

/// Colonne : nom, nature, longueur maximale en caractères dans MySQL (0 : celle du type).
struct Colonne {
    nom: &'static str,
    nature: Kind,
    caracteres: usize,
}

/// Table copiée ligne à ligne ; la première colonne est toujours `id`.
pub(super) struct Table {
    pub nom: &'static str,
    colonnes: Vec<Colonne>,
}

/// Rang de `update_counter` dans les lignes de livres : hors empreinte.
pub(super) const COMPTEUR: usize = 1;

const fn col(nom: &'static str, nature: Kind, caracteres: usize) -> Colonne {
    Colonne { nom, nature, caracteres }
}

impl Table {
    /// Même ordre que [`crate::store::schema::all_columns`].
    pub fn livres() -> Self {
        let mut colonnes =
            vec![col("id", Kind::Text, 64), col("update_counter", Kind::Int, 0), col("pages", Kind::Long, 0)];
        colonnes.extend(FIELD_COLUMNS.iter().map(|(n, k)| col(n, *k, 0)));
        Self { nom: BOOKS, colonnes }
    }

    pub fn listes() -> Self {
        let colonnes = vec![
            col("id", Kind::Text, 64),
            col("parent", Kind::Text, 64),
            col("position", Kind::Int, 0),
            col("name", Kind::Text, 0),
            col("kind", Kind::Text, 64),
            col("xml", Kind::Long, 0),
        ];
        Self { nom: LISTS, colonnes }
    }

    pub fn rang(&self, nom: &str) -> usize {
        self.colonnes.iter().position(|c| c.nom == nom).expect("colonne du schéma")
    }

    fn noms(&self) -> String {
        self.colonnes.iter().map(|c| format!("`{}`", c.nom)).collect::<Vec<_>>().join(", ")
    }

    /// Lecteur de la table telle qu'elle est (base plus ancienne : une colonne absente est lue `NULL`).
    /// `None` : table absente. Rend aussi les colonnes inconnues de cette version.
    pub fn lecteur(&self, conn: &mut Conn) -> Result<Option<(Lecteur, Vec<String>)>, Error> {
        let presentes = colonnes(conn, self.nom)?;
        if presentes.is_empty() {
            return Ok(None);
        }
        let la = |nom: &str| presentes.iter().any(|p| p.eq_ignore_ascii_case(nom));
        let choix = self.colonnes.iter().map(|c| if la(c.nom) { format!("`{}`", c.nom) } else { "NULL".into() });
        let poids = self
            .colonnes
            .iter()
            .filter(|c| matches!(c.nature, Kind::Text | Kind::Long) && la(c.nom))
            .map(|c| format!("COALESCE(LENGTH(`{}`), 0)", c.nom));
        let lecteur = Lecteur {
            table: self.nom.into(),
            choix: choix.collect::<Vec<_>>().join(", "),
            poids: poids.collect::<Vec<_>>().join(" + "),
        };
        let connue = |p: &String| self.colonnes.iter().any(|c| c.nom.eq_ignore_ascii_case(p));
        Ok(Some((lecteur, presentes.into_iter().filter(|p| !connue(p)).collect())))
    }

    /// Donne à chaque valeur la forme qu'elle aura dans les deux moteurs (SQLite accepte n'importe quel type
    /// dans n'importe quelle colonne). Renvoie le nombre de valeurs illisibles, vidées comme le fait
    /// l'application à la lecture.
    pub fn canoniser(&self, ligne: &mut Ligne) -> usize {
        let mut perdues = 0;
        for (c, v) in self.colonnes.iter().zip(ligne.iter_mut()) {
            let avant = std::mem::replace(v, Val::Null);
            if avant == Val::Null {
                continue;
            }
            *v = match c.nature {
                Kind::Text | Kind::Long => avant.into_text().map_or(Val::Null, Val::Text),
                Kind::Int => match avant {
                    Val::Real(r) if r.fract() != 0.0 => Val::Null,
                    a => a.as_i64().map_or(Val::Null, Val::Int),
                },
                Kind::Real => match avant {
                    Val::Int(i) => Some(i as f64),
                    Val::Real(r) => Some(r),
                    Val::Text(t) => t.trim().parse().ok(),
                    Val::Null => None,
                }
                .filter(|r| r.is_finite())
                .map_or(Val::Null, |r| Val::Real(if r == 0.0 { 0.0 } else { r })),
                Kind::Bool => match avant {
                    Val::Text(t) if t.trim().eq_ignore_ascii_case("true") => Val::Int(1),
                    Val::Text(t) if t.trim().eq_ignore_ascii_case("false") => Val::Int(0),
                    a => a.as_i64().map_or(Val::Null, |i| Val::Int((i != 0).into())),
                },
            };
            perdues += usize::from(*v == Val::Null);
        }
        perdues
    }

    /// SHA-256 des colonnes retenues par `garder` (rang), types et longueurs compris.
    pub fn empreinte_de(&self, ligne: &Ligne, garder: impl Fn(usize) -> bool) -> Empreinte {
        let mut h = Sha256::new();
        for (_, v) in ligne.iter().enumerate().filter(|(i, _)| garder(*i)) {
            match v {
                Val::Null => h.update([0]),
                Val::Int(i) => {
                    h.update([1]);
                    h.update(i.to_le_bytes());
                }
                Val::Real(r) => {
                    h.update([2]);
                    h.update(r.to_bits().to_le_bytes());
                }
                Val::Text(t) => {
                    h.update([3]);
                    h.update((t.len() as u64).to_le_bytes());
                    h.update(t.as_bytes());
                }
            }
        }
        h.finalize().into()
    }

    /// Empreinte de la ligne entière, sauf le compteur d'un livre.
    pub fn empreinte(&self, ligne: &Ligne) -> Empreinte {
        let compteur = if self.nom == BOOKS { COMPTEUR } else { usize::MAX };
        self.empreinte_de(ligne, |i| i != compteur)
    }

    /// Colonne dont la valeur n'entre pas dans MySQL, avec le motif.
    fn trop_long(&self, ligne: &Ligne, paquet: usize) -> Option<String> {
        for (c, v) in self.colonnes.iter().zip(ligne) {
            let Val::Text(t) = v else { continue };
            let octets = if c.nature == Kind::Long { 16_777_215 } else { 65_535 };
            if t.len() > octets {
                return Some(format!("« {} » trop long pour MySQL ({} octets, {octets} au plus)", c.nom, t.len()));
            }
            if c.caracteres > 0 && t.chars().count() > c.caracteres {
                return Some(format!("« {} » trop long ({} caractères au plus)", c.nom, c.caracteres));
            }
        }
        (crate::store::row_bytes(ligne) + 4096 > paquet)
            .then(|| format!("fiche plus grande que max_allowed_packet du serveur MySQL ({paquet} octets)"))
    }

    /// Insère des lignes (dans la transaction de l'appelant). Une ligne refusée (trop longue, ou identifiant que
    /// le serveur confond avec un autre) est rendue avec son motif, les autres sont écrites.
    pub fn inserer(&self, conn: &mut Conn, lignes: &[Ligne], paquet: usize) -> Result<Vec<(String, String)>, Error> {
        let mysql = conn.engine() == Engine::MySql;
        let mut refus = Vec::new();
        let mut bonnes = Vec::with_capacity(lignes.len());
        for l in lignes {
            match if mysql { self.trop_long(l, paquet) } else { None } {
                Some(motif) => refus.push((identifiant(l), motif)),
                None => bonnes.push(l.clone()),
            }
        }
        let une = format!("({})", vec!["?"; self.colonnes.len()].join(","));
        let tete = format!("INSERT INTO {} ({}) VALUES ", self.nom, self.noms());
        let (max, octets) =
            if mysql { (MYSQL_ROWS_PER_STATEMENT, MYSQL_BYTES_PER_STATEMENT.min(paquet / 2)) } else { (1, usize::MAX) };
        for plage in statement_batches(&bonnes, max, octets) {
            let lot = &bonnes[plage];
            let valeurs: Vec<Val> = lot.iter().flatten().cloned().collect();
            match conn.exec(&format!("{tete}{}", vec![une.as_str(); lot.len()].join(",")), &valeurs) {
                Ok(_) => {}
                Err(e) if doublon(&e) => {
                    // L'instruction entière est annulée, pas la transaction : une ligne à la fois.
                    for l in lot {
                        match conn.exec(&format!("{tete}{une}"), l) {
                            Ok(_) => {}
                            Err(e) if doublon(&e) => refus
                                .push((identifiant(l), "identifiant confondu avec un autre par la base cible".into())),
                            Err(e) => return Err(e),
                        }
                    }
                }
                Err(e) => return Err(e),
            }
        }
        Ok(refus)
    }

    /// Lignes de la cible que ses règles de comparaison associent à ces identifiants.
    pub fn par_identifiants(&self, conn: &mut Conn, ids: &[String]) -> Result<Vec<Ligne>, Error> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let marques = vec!["?"; ids.len()].join(",");
        let valeurs: Vec<Val> = ids.iter().cloned().map(Val::Text).collect();
        conn.query(&format!("SELECT {} FROM {} WHERE `id` IN ({marques})", self.noms(), self.nom), &valeurs)
    }

    pub fn supprimer(&self, conn: &mut Conn, ids: &[String]) -> Result<(), Error> {
        for lot in ids.chunks(LOT) {
            let marques = vec!["?"; lot.len()].join(",");
            let valeurs: Vec<Val> = lot.iter().cloned().map(Val::Text).collect();
            conn.exec(&format!("DELETE FROM {} WHERE `id` IN ({marques})", self.nom), &valeurs)?;
        }
        Ok(())
    }
}

fn doublon(e: &Error) -> bool {
    let m = e.to_string();
    m.contains("Duplicate entry") || m.contains("ERROR 1062") || m.contains("UNIQUE constraint failed")
}

pub(super) fn identifiant(l: &Ligne) -> String {
    l.first().cloned().and_then(Val::into_text).unwrap_or_default()
}

pub(super) fn colonnes(conn: &mut Conn, table: &str) -> Result<Vec<String>, Error> {
    let lignes = match conn.engine() {
        Engine::Sqlite => conn.query(&format!("SELECT name FROM pragma_table_info('{table}')"), &[])?,
        Engine::MySql => conn.query(
            "SELECT column_name FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = ?",
            &[Val::Text(table.into())],
        )?,
    };
    Ok(lignes.into_iter().filter_map(|l| l.into_iter().next()?.into_text()).collect())
}

/// Première valeur entière d'une requête.
pub(super) fn entier(conn: &mut Conn, sql: &str) -> Result<i64, Error> {
    Ok(conn.query(sql, &[])?.first().and_then(|l| l.first()).and_then(Val::as_i64).unwrap_or(0))
}

/// Lecture d'une table dans l'ordre de `id`, page par page.
pub(super) struct Lecteur {
    pub table: String,
    pub choix: String,
    /// Expression SQL de la taille d'une ligne.
    pub poids: String,
}

impl Lecteur {
    /// Appelle `f` pour chaque page d'au plus [`LOT`] lignes. À exécuter dans une transaction de lecture.
    pub fn pages<E: From<Error>>(
        &self,
        conn: &mut Conn,
        mut f: impl FnMut(Vec<Ligne>) -> Result<(), E>,
    ) -> Result<(), E> {
        let Lecteur { table, choix, poids } = self;
        let mut dernier: Option<Val> = None;
        loop {
            let (cond, valeurs) = match &dernier {
                Some(d) => ("WHERE `id` > ?", vec![d.clone()]),
                None => ("", Vec::new()),
            };
            let tailles =
                conn.query(&format!("SELECT `id`, {poids} FROM {table} {cond} ORDER BY `id` LIMIT {LOT}"), &valeurs)?;
            let Some(premiere) = tailles.first() else { return Ok(()) };
            let mut total = premiere[1].as_i64().unwrap_or(0);
            let mut n = 1;
            for t in &tailles[1..] {
                total += t[1].as_i64().unwrap_or(0);
                if total > OCTETS_PAR_PAGE {
                    break;
                }
                n += 1;
            }
            let lignes =
                conn.query(&format!("SELECT {choix} FROM {table} {cond} ORDER BY `id` LIMIT {n}"), &valeurs)?;
            // Hors transaction cohérente, la table a pu changer entre les deux requêtes.
            let Some(fin) = lignes.last() else { return Ok(()) };
            dernier = Some(fin[0].clone());
            f(lignes)?;
        }
    }
}
