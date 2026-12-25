//! Fiche remise en accord avec un fichier réécrit **sur place** par un script (conversion en WebP…) : taille et
//! dates seulement, le chemin ne change pas.

use std::path::Path;

use super::files::moved_book;
use super::{EditTarget, READ_ONLY_MESSAGE};
use crate::db::{BookEdit, WriteReport};
use crate::library::LibraryBook;
use crate::Error;

/// Bilan de [`relire_fichier`].
#[derive(Debug, Clone)]
pub struct FichierRelu {
    /// Fiche relue après la mise à jour.
    pub book: LibraryBook,
    /// Base ComicRust : compteur de la ligne écrite.
    pub store_counter: Option<i64>,
    /// Base ComicRack : bilan brut.
    pub comicrack: Option<WriteReport>,
}

/// Relit la taille et les dates du fichier de `book` et les écrit dans sa fiche. Le fichier n'est pas modifié.
pub fn relire_fichier(target: EditTarget<'_>, book: &LibraryBook) -> Result<FichierRelu, Error> {
    let fichier = book.file.as_deref().filter(|f| !f.is_empty()).unwrap_or_default();
    let (nouvelle, etat) = moved_book(book, Path::new(fichier))?;
    match target {
        EditTarget::ReadOnly => Err(Error::Conflict(READ_ONLY_MESSAGE.into())),
        EditTarget::Store(store) => {
            let (compteur, book) = store.set_file_location(&nouvelle)?;
            Ok(FichierRelu { book, store_counter: Some(compteur), comicrack: None })
        }
        EditTarget::ComicRack(cfg) => {
            let w = crate::db::update_books(cfg, &[BookEdit::new(&book.id).file(&etat)])?;
            let book = match w.written.first() {
                Some(e) => e.book.clone(),
                None if !w.unchanged.is_empty() => nouvelle,
                None if !w.missing.is_empty() => {
                    return Err(Error::Database("livre absent de la base ComicRack".into()))
                }
                None => {
                    let motif = w.failed.first().map(|(_, m)| m.clone());
                    return Err(Error::Database(
                        motif.unwrap_or_else(|| "fiche modifiée entre-temps dans ComicRack".into()),
                    ));
                }
            };
            Ok(FichierRelu { book, store_counter: None, comicrack: Some(w) })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Store, StoreConfig};

    #[test]
    fn taille_et_dates_suivent_le_fichier() {
        let d = tempfile::tempdir().unwrap();
        let fichier = d.path().join("a.cbz");
        std::fs::write(&fichier, b"0123456789").unwrap();
        let mut st = Store::open(&StoreConfig::Sqlite(d.path().join("b.db"))).unwrap();
        let livre = LibraryBook {
            id: "l1".into(),
            file: Some(fichier.display().to_string()),
            file_size: Some(10),
            series: Some("Série".into()),
            ..Default::default()
        };
        st.upsert(std::slice::from_ref(&livre)).unwrap();
        std::fs::write(&fichier, b"0123").unwrap();
        let r = relire_fichier(EditTarget::Store(&mut st), &livre).unwrap();
        assert_eq!((r.book.file_size, r.book.series.as_deref()), (Some(4), Some("Série")));
        assert_eq!(st.get(&["l1".into()]).unwrap()[0].file_size, Some(4));
        assert!(relire_fichier(EditTarget::ReadOnly, &livre).is_err());
        std::fs::remove_file(&fichier).unwrap();
        assert!(relire_fichier(EditTarget::Store(&mut st), &livre).is_err(), "fichier absent : fiche inchangée");
    }
}
