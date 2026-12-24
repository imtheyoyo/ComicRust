//! Modifications de fiches dans la base ComicRust (voir [`crate::edit`]).

use std::collections::HashMap;

use super::conn::{Conn, Engine, Val};
use super::schema::{self, BOOKS};
use super::{update_columns, Store, MOVE_COLUMNS};
use crate::edit::restore::{copy_reading, RestoreItem, RestoreReport, RestoreScope};
use crate::edit::{self, EditReport};
use crate::library::LibraryBook;
use crate::Error;

/// Fiches de `ids` (identifiants en minuscules → fiche), verrouillées en MySQL jusqu'à
/// la fin de la transaction (`FOR UPDATE` ; SQLite : la transaction `IMMEDIATE` suffit).
fn read_for_update(conn: &mut Conn, ids: &[String]) -> Result<HashMap<String, LibraryBook>, Error> {
    let lock = if conn.engine() == Engine::MySql { " FOR UPDATE" } else { "" };
    let mut out = HashMap::new();
    for chunk in ids.chunks(200) {
        let marks = vec!["?"; chunk.len()].join(",");
        let sql = format!("SELECT {} FROM {BOOKS} WHERE `id` IN ({marks}){lock}", schema::column_list());
        let params: Vec<Val> = chunk.iter().map(|i| Val::Text(i.clone())).collect();
        conn.query_each(&sql, &params, |row| {
            let b = schema::book_from_row(row).0;
            out.insert(b.id.to_ascii_lowercase(), b);
            Ok(())
        })?;
    }
    Ok(out)
}

impl Store {
    /// Écrit des modifications de fiches ([`edit::FieldEdit`]) en **une** transaction :
    /// les fiches sont relues (verrouillées), les modifications appliquées, puis seules
    /// les colonnes qui changent sont écrites (`comic_info_is_dirty` à vrai si un champ du
    /// ComicInfo.xml change). Le compteur global n'est incrémenté que si un livre change ;
    /// sa valeur ([`EditReport::store_counter`]) est donnée aux lignes écrites. Les fiches
    /// modifiées sont rendues relues après écriture.
    pub fn apply_edits(&mut self, edits: &[edit::FieldEdit]) -> Result<EditReport, Error> {
        let (groups, errors) = edit::prepare(edits);
        let mut report = EditReport { errors, ..Default::default() };
        if groups.is_empty() {
            return Ok(report);
        }
        let ids: Vec<String> = groups.iter().map(|g| g.id.clone()).collect();
        let (changed, counter, avant) = self.ecrire(|conn| {
            let current = read_for_update(conn, &ids)?;
            let mut writes: Vec<(String, Vec<(&'static str, Val)>)> = Vec::new();
            let mut avant: Vec<LibraryBook> = Vec::new();
            for g in &groups {
                let Some(before) = current.get(&g.id) else {
                    report.missing.push(g.id.clone());
                    continue;
                };
                let mut after = before.clone();
                for v in &g.edits {
                    edit::apply_valid(&mut after, v);
                }
                let old = schema::field_values(before);
                let mut diff: Vec<(&'static str, Val)> = schema::field_values(&after)
                    .into_iter()
                    .zip(old)
                    .filter(|(n, o)| n.1 != o.1)
                    .map(|(n, _)| n)
                    .collect();
                // Liste des pages (colonne `pages`, JSON de tous les attributs).
                let pages = schema::pages_value(&after);
                if pages != schema::pages_value(before) {
                    diff.push(("pages", pages));
                }
                if diff.is_empty() {
                    report.unchanged.push(g.id.clone());
                } else {
                    writes.push((before.id.clone(), diff));
                    avant.push(before.clone());
                }
            }
            if writes.is_empty() {
                return Ok((Vec::new(), None, Vec::new()));
            }
            let counter = schema::bump(conn, "update_counter")?;
            for (id, cols) in &writes {
                let set: Vec<String> = cols.iter().map(|(n, _)| format!("`{n}` = ?")).collect();
                let mut params: Vec<Val> = cols.iter().map(|(_, v)| v.clone()).collect();
                params.push(Val::Int(counter));
                params.push(Val::Text(id.clone()));
                conn.exec(
                    &format!("UPDATE {BOOKS} SET {}, `update_counter` = ? WHERE `id` = ?", set.join(", ")),
                    &params,
                )?;
            }
            let ids: Vec<String> = writes.into_iter().map(|(id, _)| id).collect();
            let fresh = read_for_update(conn, &ids)?;
            let books = ids.iter().filter_map(|i| fresh.get(&i.to_ascii_lowercase()).cloned()).collect();
            Ok((books, Some(counter), avant))
        })?;
        let (mut changed, mut avant) = (changed, avant);
        let mut passe = self.passe();
        passe.lire_tous(&mut changed);
        passe.lire_tous(&mut avant);
        report.changed = changed;
        report.store_counter = counter;
        if let Some(c) = counter {
            report.before = avant.into_iter().map(|b| (b, c)).collect();
        }
        Ok(report)
    }

    /// Restaure des fiches (annulation, voir [`crate::edit::restore`]) en **une** transaction :
    /// chaque ligne doit être présente et avoir encore le compteur noté après l'action d'origine,
    /// sinon rien n'est écrit (`missing` / `conflicts`). Sinon tous les livres sont écrits sous un
    /// nouveau compteur (`store_counter`), selon leur [`RestoreScope`].
    pub fn restore_books(&mut self, items: &[RestoreItem]) -> Result<RestoreReport, Error> {
        let mut report = RestoreReport::default();
        if items.is_empty() {
            return Ok(report);
        }
        let ids: Vec<String> = items.iter().map(|i| i.book.id.clone()).collect();
        let mut passe = self.passe();
        passe.preparer(&mut self.conn, Some(&ids.iter().map(String::as_str).collect::<Vec<_>>()))?;
        let (mut written, counter) = self.ecrire(|conn| {
            let lock = if conn.engine() == Engine::MySql { " FOR UPDATE" } else { "" };
            let mut current: HashMap<String, (LibraryBook, i64)> = HashMap::new();
            for chunk in ids.chunks(200) {
                let marks = vec!["?"; chunk.len()].join(",");
                let sql = format!("SELECT {} FROM {BOOKS} WHERE `id` IN ({marks}){lock}", schema::column_list());
                let params: Vec<Val> = chunk.iter().map(|i| Val::Text(i.clone())).collect();
                conn.query_each(&sql, &params, |row| {
                    let (b, c) = schema::book_from_row(row);
                    current.insert(b.id.to_ascii_lowercase(), (b, c));
                    Ok(())
                })?;
            }
            for it in items {
                let id = it.book.id.to_ascii_lowercase();
                match current.get(&id) {
                    None => report.missing.push(id),
                    Some((_, c)) if *c != it.counter => report.conflicts.push(id),
                    Some(_) => {}
                }
            }
            if !report.missing.is_empty() || !report.conflicts.is_empty() {
                return Ok((Vec::new(), None));
            }
            let counter = schema::bump(conn, "update_counter")?;
            let mut rows: Vec<LibraryBook> = Vec::new();
            for it in items {
                let (cur, _) = &current[&it.book.id.to_ascii_lowercase()];
                match it.scope {
                    RestoreScope::Full => {
                        let mut b = it.book.clone();
                        if it.mark_info_dirty {
                            b.comic_info_is_dirty = Some(true);
                        }
                        rows.push(b);
                    }
                    RestoreScope::Reading => {
                        let mut b = cur.clone();
                        copy_reading(&mut b, &it.book);
                        rows.push(b);
                    }
                    RestoreScope::Location => {
                        let path =
                            it.book.file.as_deref().filter(|f| !f.is_empty()).ok_or_else(|| {
                                Error::Database(format!("livre {} sans fichier à restaurer", it.book.id))
                            })?;
                        let (moved, _) = crate::edit::files::moved_book(cur, std::path::Path::new(path))?;
                        let moved = passe.en_base_tout(conn, vec![moved])?.remove(0);
                        update_columns(conn, &moved, MOVE_COLUMNS, false, counter, "")?;
                    }
                }
            }
            let rows = passe.en_base_tout(conn, rows)?;
            let refs: Vec<&LibraryBook> = rows.iter().collect();
            super::write_rows(conn, &refs, counter, "REPLACE")?;
            let all: Vec<String> = ids.clone();
            let fresh = read_for_update(conn, &all)?;
            let books = all.iter().filter_map(|i| fresh.get(&i.to_ascii_lowercase()).cloned()).collect();
            Ok((books, Some(counter)))
        })?;
        passe.lire_tous(&mut written);
        report.written = written;
        report.store_counter = counter;
        Ok(report)
    }

    /// Nouvel emplacement du fichier d'un livre (déplacé, contenu identique) : seules les
    /// colonnes `file`, `file_size`, `file_modified_time`, `file_creation_time` sont prises
    /// dans `moved` ; `missing` à NULL. Rend le compteur et la fiche relue ; erreur si le
    /// livre est absent.
    pub(crate) fn set_file_location(&mut self, moved: &LibraryBook) -> Result<(i64, LibraryBook), Error> {
        let mut passe = self.passe();
        passe.preparer(&mut self.conn, Some(&[&moved.id]))?;
        let (counter, mut book) = self.ecrire(|conn| {
            let counter = schema::bump(conn, "update_counter")?;
            let moved = &passe.en_base_tout(conn, vec![moved.clone()])?.remove(0);
            if update_columns(conn, moved, MOVE_COLUMNS, false, counter, "")? == 0 {
                return Err(Error::Database(format!("livre {} absent de la base", moved.id)));
            }
            let mut fresh = read_for_update(conn, std::slice::from_ref(&moved.id))?;
            let book = fresh
                .remove(&moved.id.to_ascii_lowercase())
                .ok_or_else(|| Error::Database(format!("livre {} absent de la base", moved.id)))?;
            Ok((counter, book))
        })?;
        passe.lire(&mut book);
        Ok((counter, book))
    }
}

#[cfg(test)]
mod tests {
    /// Chaque champ du catalogue a sa colonne dans la base ComicRust.
    #[test]
    fn catalog_columns_exist() {
        for f in crate::edit::FIELDS {
            assert!(super::schema::FIELD_COLUMNS.iter().any(|(c, _)| *c == f.column), "colonne {} absente", f.column);
        }
    }
}
