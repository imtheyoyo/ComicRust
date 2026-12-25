//! Cœur du portage Rust de ComicRack (Community Edition).
//!
//! Correspondance avec l'original .NET (`ComicRack.Engine.dll`) :
//! - [`comic_info`] ↔ `cYo.Projects.ComicRack.Engine.ComicInfo`
//! - [`providers`]  ↔ fournisseurs de pages (`ComicProvider`, `ComicBookFactory`)
//! - [`chemins`]    : chemins d'une base ComicRack ↔ dossiers du serveur (version Docker)
//! - [`cbl`]        ↔ import/export des listes de lecture `.cbl`
//! - [`library`]    ↔ `ComicLibrary` / `ComicDatabase` (ComicDB.xml)
//! - [`store`]      : base propre à ComicRust (SQLite ou MySQL, une colonne par champ)
//! - [`scanner`]    ↔ `ComicScanner` (dossiers surveillés : ajout, mise à jour, manquants)
//! - [`missing`]    ↔ `ComicBook.FileIsMissing` (vérification en arrière-plan, recherche des
//!   fichiers déplacés)
//! - [`comic_lists`], [`smart`] ↔ listes (`ComicListItem…`, `ComicBook…Matcher`) ; modification :
//!   [`lists_edit`] ; critères pour l'éditeur : [`matcher_catalog`]
//! - [`edit`] : modification des fiches (champs, aperçu, écriture) et des fichiers
//!   (déplacement, modèles de nom), pour les scripts et l'interface
//! - [`scripting`]  ↔ `ScriptUtility` / `PythonCommand` (scripts Python, processus séparé)

pub mod atomic;
pub mod cbl;
pub mod chemins;
pub mod comic_info;
pub mod comic_lists;
pub mod confinement;
pub mod db;
pub mod edit;
pub mod index;
pub mod library;
pub mod lists_edit;
pub mod locale;
pub mod mass_guard;
pub mod matcher_catalog;
pub mod missing;
pub mod name_info;
pub mod pages;
pub mod planification;
pub mod providers;
pub mod scanner;
pub mod scripting;
pub mod secret;
pub mod smart;
pub mod store;
pub mod writer;

pub use cbl::ReadingList;
pub use comic_info::ComicInfo;
pub use library::Library;
pub use providers::{decode_image, open_book, open_book_patiently, BookFormat, PageImage, PageProvider};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("E/S : {0}")]
    Io(#[from] std::io::Error),
    #[error("archive ZIP : {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("XML (lecture) : {0}")]
    XmlDe(#[from] quick_xml::DeError),
    #[error("XML (écriture) : {0}")]
    XmlSe(#[from] quick_xml::SeError),
    #[error("archive : {0}")]
    Archive(String),
    #[error("image : {0}")]
    Image(#[from] image::ImageError),
    #[error("décodage : {0}")]
    Decode(String),
    #[error("PDF : {0}")]
    Pdf(String),
    #[error("DjVu : {0}")]
    Djvu(String),
    #[error("réseau : {0}")]
    Network(String),
    #[error("base de données : {0}")]
    Database(String),
    /// Écriture refusée : données modifiées ailleurs depuis leur lecture, ou ComicRack
    /// lancé (le message, en français, est destiné à l'utilisateur).
    #[error("{0}")]
    Conflict(String),
    #[error("page {0} hors limites")]
    PageOutOfRange(usize),
    #[error("format non pris en charge : .{0}")]
    Unsupported(String),
}
