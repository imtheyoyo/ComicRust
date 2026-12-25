//! Restauration de fiches (annulation d'une modification) : remet des fiches telles qu'elles
//! étaient, **à condition** que la ligne de chaque livre n'ait pas changé depuis (même compteur
//! que celui noté après l'action d'origine).
//!
//! - Base ComicRust : une seule transaction ; si un livre a changé ou disparu, **rien** n'est écrit.
//! - Base MySQL de ComicRack : les compteurs sont contrôlés pour tous les livres avant d'écrire ;
//!   chaque livre est ensuite écrit sous condition de son compteur ([`BookEdit::if_counter`]), donc
//!   une fiche modifiée entre le contrôle et l'écriture n'est jamais écrasée (`conflicts`).

use super::{diff_edit, EditTarget};
use crate::db::{BookEdit, DbConfig, Value, WriteReport};
use crate::library::LibraryBook;
use crate::Error;
use std::path::Path;

/// Ce qui est remis dans la fiche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreScope {
    /// Toute la fiche (champs, pages, état d'écriture dans le fichier, fichier).
    Full,
    /// Le seul emplacement du fichier (chemin, taille, dates), relu **sur le disque** : le fichier
    /// vient d'être remis à `book.file`. Le reste de la fiche garde sa valeur actuelle.
    Location,
    /// La seule lecture : page courante, dernière page lue, nombre de pages.
    Reading,
}

/// Une fiche à restaurer.
#[derive(Debug, Clone)]
pub struct RestoreItem {
    /// Fiche d'avant.
    pub book: LibraryBook,
    /// Compteur que la ligne doit avoir encore (celui d'après l'action d'origine).
    pub counter: i64,
    pub scope: RestoreScope,
    /// Fiche restaurée marquée « ComicInfo.xml à écrire » (le fichier a reçu les valeurs d'après :
    /// il ne correspond plus à la fiche restaurée). Pour [`RestoreScope::Full`].
    pub mark_info_dirty: bool,
}

/// Bilan de [`restore_books`].
#[derive(Debug, Clone, Default)]
pub struct RestoreReport {
    /// Fiches écrites, relues après écriture.
    pub written: Vec<LibraryBook>,
    /// Livres déjà dans l'état demandé : rien d'écrit (identifiants en minuscules).
    pub unchanged: Vec<String>,
    /// Livres absents de la base.
    pub missing: Vec<String>,
    /// Livres dont la ligne a changé depuis l'action d'origine (ou pendant la restauration).
    pub conflicts: Vec<String>,
    /// Erreurs d'écriture : identifiant, message.
    pub failed: Vec<(String, String)>,
    /// Base ComicRust : compteur des lignes écrites.
    pub store_counter: Option<i64>,
    /// Base ComicRack : bilan brut.
    pub comicrack: Option<WriteReport>,
}

impl RestoreReport {
    /// Tout est restauré (ou l'était déjà).
    pub fn is_complete(&self) -> bool {
        self.missing.is_empty() && self.conflicts.is_empty() && self.failed.is_empty()
    }
}

/// Restaure `items` dans la base de `target` (voir le module). `Err` seulement si la base est
/// inaccessible ou refuse l'écriture ; le détail par livre est dans le bilan.
pub fn restore_books(target: EditTarget<'_>, items: &[RestoreItem]) -> Result<RestoreReport, Error> {
    match target {
        EditTarget::Store(s) => s.restore_books(items),
        EditTarget::ComicRack(cfg) => restore_comicrack(cfg, items),
        EditTarget::ReadOnly => Err(Error::Conflict(super::READ_ONLY_MESSAGE.into())),
    }
}

/// Copie d'une valeur de lecture (page courante…) vers une fiche.
pub(crate) fn copy_reading(to: &mut LibraryBook, from: &LibraryBook) {
    to.current_page = from.current_page;
    to.last_page_read = from.last_page_read;
    to.page_count = from.page_count;
}

fn int(v: Option<u32>) -> Option<Value> {
    v.map(|n| Value::Int(n.into()))
}

/// Éléments de lecture de `before` pour une fiche ComicRack (absent = élément retiré).
fn reading_edit(mut be: BookEdit, current: &LibraryBook, before: &LibraryBook) -> BookEdit {
    for (name, cur, old) in [
        ("CurrentPage", current.current_page, before.current_page),
        ("LastPageRead", current.last_page_read, before.last_page_read),
        ("PageCount", current.page_count, before.page_count),
    ] {
        if cur == old {
            continue;
        }
        be = match int(old) {
            Some(v) => be.set(name, v),
            None => be.remove(name),
        };
    }
    be
}

/// Base MySQL de ComicRack (voir le module).
pub fn restore_comicrack(cfg: &DbConfig, items: &[RestoreItem]) -> Result<RestoreReport, Error> {
    let mut report = RestoreReport::default();
    if items.is_empty() {
        return Ok(report);
    }
    let ids: Vec<String> = items.iter().map(|i| i.book.id.trim().to_ascii_lowercase()).collect();
    let records = crate::db::fetch_records(cfg, &ids)?;
    // Contrôle complet d'abord : rien n'est écrit si un seul livre a changé.
    for (it, id) in items.iter().zip(&ids) {
        match records.get(id) {
            None => report.missing.push(id.clone()),
            Some(r) if r.counter != it.counter => report.conflicts.push(id.clone()),
            Some(_) => {}
        }
    }
    if !report.missing.is_empty() || !report.conflicts.is_empty() {
        return Ok(report);
    }
    let mut edits = Vec::new();
    for (it, id) in items.iter().zip(&ids) {
        let rec = &records[id];
        let mut current = match LibraryBook::from_xml(&rec.data) {
            Ok(b) => b,
            Err(e) => {
                report.failed.push((id.clone(), format!("fiche ComicRack illisible : {e}")));
                continue;
            }
        };
        if current.id.is_empty() {
            current.id = id.clone();
        }
        let be = BookEdit::new(id).if_counter(rec.counter);
        let be = match it.scope {
            RestoreScope::Reading => reading_edit(be, &current, &it.book),
            RestoreScope::Location => match location(cfg, be, &it.book) {
                Ok(b) => b,
                Err(m) => {
                    report.failed.push((id.clone(), m));
                    continue;
                }
            },
            RestoreScope::Full => {
                let (mut be, dirty, failed) = diff_edit(be, &current, &it.book);
                if let Some((field, message)) = failed {
                    report.failed.push((id.clone(), format!("{field} : {message}")));
                    continue;
                }
                // Fichier déplacé depuis : l'emplacement d'avant est relu sur le disque.
                if current.file != it.book.file && it.book.file.is_some() {
                    be = match location(cfg, be, &it.book) {
                        Ok(b) => b,
                        Err(m) => {
                            report.failed.push((id.clone(), m));
                            continue;
                        }
                    };
                }
                if dirty || it.mark_info_dirty {
                    be = be.comic_info_dirty(true);
                }
                be
            }
        };
        if be.changes.is_empty() {
            report.unchanged.push(id.clone());
        } else {
            edits.push(be);
        }
    }
    let w = crate::db::update_books(cfg, &edits)?;
    report.written = w.written.iter().map(|x| x.book.clone()).collect();
    report.unchanged.extend(w.unchanged.iter().cloned());
    report.missing.extend(w.missing.iter().cloned());
    report.conflicts.extend(w.conflicts.iter().chain(&w.stale).cloned());
    report.failed.extend(w.failed.iter().cloned());
    report.comicrack = Some(w);
    Ok(report)
}

/// Éléments « fichier » de `book.file` (taille et dates relues sur le disque).
fn location(cfg: &DbConfig, be: BookEdit, book: &LibraryBook) -> Result<BookEdit, String> {
    let path = book.file.as_deref().filter(|f| !f.is_empty()).ok_or("fiche sans fichier")?;
    if cfg.cadre.fiches.is_some() {
        // Chemin d'avant, tel qu'il était dans la base : c'est l'écriture qui le compare au disque.
        return Ok(be.set("File", Value::Text(path.to_string())));
    }
    let (_, state) = super::files::moved_book(book, Path::new(path)).map_err(|e| format!("{path} : {e}"))?;
    let mut f = BookEdit::new(&book.id).file(&state);
    // Comme `rename_or_move` : jamais de nombre de pages ni de liste des pages.
    f.changes.retain(|c| !matches!(c.element.as_str(), "PageCount" | "Pages"));
    let mut be = be;
    be.changes.extend(f.changes);
    Ok(be)
}
