//! Listes intelligentes de ComicRack : lecture de leurs critères (`<Matchers>` d'un
//! `ComicSmartListItem` dans `ComicDb.xml`) et calcul de leur contenu, en reprenant le
//! comportement des classes `ComicBook…Matcher` de ComicRack CE.
//!
//! Chaque critère porte un type (`xsi:type`, par ex. `ComicBookWriterMatcher`), un
//! opérateur numérique (`MatchOperator`), une ou deux valeurs (`MatchValue`,
//! `MatchValue2`) et peut être inversé (`Not`). Les critères se combinent en « tous »
//! (`MatcherMode="And"`) ou « au moins un » (`Or`), et peuvent être regroupés
//! (`ComicBookGroupMatcher`). La liste peut partir d'une autre liste (`BaseListId`,
//! `NotInBaseList`) et être limitée (`Limit`, `LimitType`, `LimitValue`, `LimitSelectionType`).
//!
//! Les critères que ComicRust ne sait pas (encore) évaluer — statistiques de série,
//! valeurs personnalisées, doublons… — sont signalés : la liste n'est alors pas calculée
//! plutôt que calculée faussement.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use chrono::{Local, NaiveDate};

use crate::library::LibraryBook;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    And,
    Or,
}

impl Mode {
    pub fn parse(s: Option<&str>) -> Self {
        if s.is_some_and(|s| s.eq_ignore_ascii_case("Or")) {
            Mode::Or
        } else {
            Mode::And
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitKind {
    Count,
    Mb,
    Gb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    Position,
    SortedBySeries,
    Random,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Limit {
    pub kind: LimitKind,
    pub value: i64,
    pub selection: Selection,
    pub seed: i64,
}

/// Critère d'une liste intelligente.
///
/// `xml` garde l'élément d'origine (lu dans `ComicDb.xml`) : il n'entre pas dans les
/// comparaisons (`==` compare le sens du critère) et sert à le réécrire sans perte (voir
/// [`MatcherXml`]).
#[derive(Debug, Clone, PartialEq)]
pub enum Matcher {
    Value { kind: String, op: i32, value: String, value2: String, not: bool, ignore_case: bool, xml: MatcherXml },
    Group { mode: Mode, not: bool, matchers: Vec<Matcher>, xml: MatcherXml },
}

impl Matcher {
    /// Critère simple, sans XML d'origine.
    pub fn value(kind: &str, op: i32, value: &str, value2: &str, not: bool, ignore_case: bool) -> Self {
        Matcher::Value {
            kind: kind.to_string(),
            op,
            value: value.to_string(),
            value2: value2.to_string(),
            not,
            ignore_case,
            xml: MatcherXml::default(),
        }
    }

    /// Groupe de critères, sans XML d'origine.
    pub fn group(mode: Mode, not: bool, matchers: Vec<Matcher>) -> Self {
        Matcher::Group { mode, not, matchers, xml: MatcherXml::default() }
    }

    /// XML d'origine du critère.
    pub fn xml(&self) -> &MatcherXml {
        match self {
            Matcher::Value { xml, .. } | Matcher::Group { xml, .. } => xml,
        }
    }

    /// Même critère, au XML d'origine près (celui-ci est gardé, voir [`MatcherXml`]).
    pub fn with_xml(mut self, source: MatcherXml) -> Self {
        match &mut self {
            Matcher::Value { xml, .. } | Matcher::Group { xml, .. } => *xml = source,
        }
        self
    }

    /// `<Option>` de « Toutes les propriétés » (`ComicBookAllPropertiesMatcher.Option`,
    /// `All` si absent).
    pub fn all_properties_option(&self) -> String {
        self.xml()
            .source()
            .and_then(|s| s.children.iter().find(|c| c.name == "Option"))
            .map(|c| c.text.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "All".into())
    }
}

/// Élément XML d'origine d'un critère, pour le réécrire sans perte.
///
/// ComicRust ne modélise pas tous les membres des critères de ComicRack : `Name`
/// (`ComicBookValueMatcher`), `Collapsed` (groupes), `PluginKey`
/// (`ComicBookPluginMatcher`), `<Option>` (`ComicBookAllPropertiesMatcher`), membres de
/// critères ajoutés par des modules… À l'écriture (`lists_edit`), un critère **non
/// modifié** (même sens que son XML d'origine relu) est recopié octet pour octet ; un
/// critère modifié est régénéré en gardant ses attributs et sous-éléments inconnus.
///
/// Ces informations n'entrent pas dans les comparaisons : deux critères de même sens sont
/// égaux, quelle que soit leur origine.
#[derive(Debug, Clone, Default)]
pub struct MatcherXml(Option<std::sync::Arc<MatcherSource>>);

impl PartialEq for MatcherXml {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl MatcherXml {
    pub fn new(source: MatcherSource) -> Self {
        MatcherXml(Some(std::sync::Arc::new(source)))
    }

    pub fn source(&self) -> Option<&MatcherSource> {
        self.0.as_deref()
    }
}

/// Élément d'origine d'un critère.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MatcherSource {
    /// `xsi:type` d'origine.
    pub kind: String,
    /// Élément complet, tel qu'il était dans le fichier.
    pub raw: String,
    /// Attributs que ComicRust ne modélise pas (nom qualifié, valeur non échappée), dans
    /// l'ordre d'origine.
    pub attrs: Vec<(String, String)>,
    /// Sous-éléments que ComicRust ne modélise pas, dans l'ordre d'origine.
    pub children: Vec<UnknownChild>,
}

/// Sous-élément inconnu d'un critère.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UnknownChild {
    /// Nom local.
    pub name: String,
    /// Élément complet d'origine.
    pub raw: String,
    /// Texte (élément simple).
    pub text: String,
}

/// Critères d'une liste intelligente.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SmartQuery {
    pub mode: Mode,
    pub matchers: Vec<Matcher>,
    /// Liste de départ (identifiant en minuscules).
    pub base_list: Option<String>,
    pub not_in_base: bool,
    pub limit: Option<Limit>,
    /// Livres retirés à la main de la liste dans ComicRack.
    pub filtered: Vec<String>,
}

// ---------------------------------------------------------------------------
// Valeurs d'un livre, comme les propriétés lues par les critères de ComicRack.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum YesNo {
    Unknown,
    No,
    Yes,
}

fn yes_no(v: &Option<String>) -> YesNo {
    match v.as_deref() {
        Some("Yes") => YesNo::Yes,
        Some("No") => YesNo::No,
        _ => YesNo::Unknown,
    }
}

fn bool_yes_no(b: bool) -> YesNo {
    if b {
        YesNo::Yes
    } else {
        YesNo::No
    }
}

enum Getter {
    /// Texte emprunté au livre quand c'est possible (aucune copie par livre et par critère).
    Str(for<'a> fn(&'a LibraryBook) -> Cow<'a, str>),
    Num(fn(&LibraryBook) -> f32),
    /// `None` : date absente (`DateTime.MinValue` dans ComicRack).
    Date(fn(&LibraryBook) -> Option<NaiveDate>),
    YesNo(fn(&LibraryBook) -> YesNo),
    Manga,
    AllProperties,
    /// « Série : toutes complètes » (statistique sur toute la série).
    SeriesAllComplete,
    /// « Doublons » (même série, numéro, volume… ou même fichier).
    Duplicate,
}

fn s(v: &Option<String>) -> Cow<'_, str> {
    Cow::Borrowed(v.as_deref().unwrap_or(""))
}

/// Nombre au format invariant (« 12 », « 1.5 ») ; -1 si illisible, comme `TryParse`.
fn parse_num(v: &str) -> f32 {
    v.trim().parse().unwrap_or(-1.0)
}

/// Valeur numérique d'un critère (`MatchValue`) : ComicRack la lit avec la culture du
/// poste (`float.TryParse`), donc « 4,5 » sur un poste français et « 4.5 » ailleurs.
/// ComicRust accepte les deux : une seule virgule sans point est un séparateur décimal.
/// -1 si illisible, comme ComicRack.
pub fn parse_match_num(v: &str) -> f32 {
    let t = v.trim();
    if !t.contains('.') && t.matches(',').count() == 1 {
        return t.replace(',', ".").parse().unwrap_or(-1.0);
    }
    t.parse().unwrap_or(-1.0)
}

fn file_stem(b: &LibraryBook) -> Cow<'_, str> {
    let f = b.file.as_deref().unwrap_or("");
    let name = f.rsplit(['/', '\\']).next().unwrap_or(f);
    Cow::Borrowed(match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    })
}

fn shadow_series(b: &LibraryBook) -> String {
    b.shadow_series()
}

fn shadow_number(b: &LibraryBook) -> String {
    b.shadow_number()
}

/// Date ComicRack sérialisée (`2019-10-01T12:58:00.123+02:00`).
fn iso_date(v: &Option<String>) -> Option<NaiveDate> {
    let t = v.as_deref()?;
    if t.starts_with("0001-01-01") {
        return None;
    }
    // `get` : une date abîmée (caractère non ASCII avant le 10e octet) ne fait pas paniquer.
    NaiveDate::parse_from_str(t.get(..10)?, "%Y-%m-%d").ok()
}

fn published(b: &LibraryBook) -> Option<NaiveDate> {
    let y = Some(b.shadow_year()).filter(|y| *y > 0)?.clamp(1, 9999);
    let m = b.month.unwrap_or(1).clamp(1, 12) as u32;
    let last = (28..=31).rev().find(|d| NaiveDate::from_ymd_opt(y, m, *d).is_some()).unwrap_or(28);
    let d = b.day.unwrap_or(1).clamp(1, last as i32) as u32;
    NaiveDate::from_ymd_opt(y, m, d)
}

fn getter(kind: &str) -> Option<Getter> {
    use Getter::*;
    let name = kind.strip_prefix("ComicBook").and_then(|k| k.strip_suffix("Matcher")).unwrap_or(kind);
    Some(match name {
        // Texte
        "AgeRating" => Str(|b| s(&b.age_rating)),
        "AlternateSeries" => Str(|b| s(&b.alternate_series)),
        "BookAge" => Str(|b| s(&b.book_age)),
        "BookCollectionStatus" => Str(|b| s(&b.book_collection_status)),
        "BookCondition" => Str(|b| s(&b.book_condition)),
        "BookLocation" => Str(|b| s(&b.book_location)),
        "BookNotes" => Str(|b| s(&b.book_notes)),
        "BookOwner" => Str(|b| s(&b.book_owner)),
        "BookStore" => Str(|b| s(&b.book_store)),
        "Characters" => Str(|b| s(&b.characters)),
        "Colorist" => Str(|b| s(&b.colorist)),
        "CoverArtist" => Str(|b| s(&b.cover_artist)),
        "Directory" => Str(|b| {
            let f = b.file.as_deref().unwrap_or("");
            Cow::Borrowed(f.rfind(['/', '\\']).map(|i| &f[..i]).unwrap_or(""))
        }),
        "Editor" => Str(|b| s(&b.editor)),
        "File" => Str(file_stem),
        "FullPath" => Str(|b| s(&b.file)),
        "Format" => Str(|b| Cow::Owned(b.shadow_format())),
        "Genre" => Str(|b| s(&b.genre)),
        "ISBN" => Str(|b| s(&b.isbn)),
        "Imprint" => Str(|b| s(&b.imprint)),
        "Inker" => Str(|b| s(&b.inker)),
        "Letterer" => Str(|b| s(&b.letterer)),
        "Locations" => Str(|b| s(&b.locations)),
        "MainCharacterOrTeam" => Str(|b| s(&b.main_character_or_team)),
        "Notes" => Str(|b| s(&b.notes)),
        "Penciller" => Str(|b| s(&b.penciller)),
        "Publisher" => Str(|b| s(&b.publisher)),
        "Review" => Str(|b| s(&b.review)),
        "ScanInformation" => Str(|b| s(&b.scan_information)),
        "SeriesGroup" => Str(|b| s(&b.series_group)),
        "Series" => Str(|b| Cow::Owned(shadow_series(b))),
        "StoryArc" => Str(|b| s(&b.story_arc)),
        "Summary" => Str(|b| s(&b.summary)),
        "Tags" => Str(|b| s(&b.tags)),
        "Teams" => Str(|b| s(&b.teams)),
        "Title" => Str(|b| s(&b.title)),
        "Translator" => Str(|b| s(&b.translator)),
        "Web" => Str(|b| s(&b.web)),
        "Writer" => Str(|b| s(&b.writer)),
        // Nombres (valeurs absentes : -1, comme les valeurs par défaut de ComicRack)
        "AlternateCount" => Num(|b| b.alternate_count.unwrap_or(-1) as f32),
        "AlternateNumber" => Num(|b| parse_num(b.alternate_number.as_deref().unwrap_or(""))),
        "BookPrice" => Num(|b| b.book_price.unwrap_or(-1.0)),
        "CommunityRating" => Num(|b| b.community_rating.unwrap_or(0.0)),
        "Count" => Num(|b| b.shadow_count() as f32),
        "Day" => Num(|b| b.day.unwrap_or(-1) as f32),
        "FileSize" => Num(|b| b.file_size.unwrap_or(0) as f32 / 1024.0 / 1024.0),
        "Month" => Num(|b| b.month.unwrap_or(-1) as f32),
        "Number" => Num(|b| parse_num(&shadow_number(b))),
        "PageCount" => Num(|b| b.page_count.unwrap_or(0) as f32),
        "Rating" => Num(|b| b.rating.unwrap_or(0.0)),
        "ReadPercentage" => Num(|b| b.read_percent().unwrap_or(0) as f32),
        "Volume" => Num(|b| b.shadow_volume() as f32),
        "Year" => Num(|b| b.shadow_year() as f32),
        // Dates
        "Added" => Date(|b| iso_date(&b.added)),
        "Opened" => Date(|b| iso_date(&b.opened)),
        "Released" => Date(|b| iso_date(&b.released)),
        "Published" => Date(published),
        // Oui / non
        "BlackAndWhite" => YesNo(|b| yes_no(&b.black_and_white)),
        "SeriesComplete" => YesNo(|b| yes_no(&b.series_complete)),
        "Checked" => YesNo(|b| bool_yes_no(b.checked.unwrap_or(true))),
        "IsLinked" => YesNo(|b| bool_yes_no(b.file.as_deref().is_some_and(|f| !f.is_empty()))),
        "IsMissing" => {
            YesNo(|b| bool_yes_no(b.file.as_deref().is_some_and(|f| !f.is_empty()) && b.missing.unwrap_or(false)))
        }
        "ModifiedInfo" => YesNo(|b| bool_yes_no(b.comic_info_is_dirty.unwrap_or(false))),
        "ModifiedLibraryInfo" => YesNo(|b| bool_yes_no(b.comic_book_is_dirty.unwrap_or(false))),
        "Manga" => Manga,
        "AllProperties" => AllProperties,
        "Duplicate" => Duplicate,
        "SmartListSeriesAllCompleteMatcher" => SeriesAllComplete,
        _ => return None,
    })
}

/// Types de critères (`xsi:type`) que ComicRust sait évaluer.
const SUPPORTED: &[&str] = &[
    "ComicBookAgeRatingMatcher",
    "ComicBookAlternateSeriesMatcher",
    "ComicBookBookAgeMatcher",
    "ComicBookBookCollectionStatusMatcher",
    "ComicBookBookConditionMatcher",
    "ComicBookBookLocationMatcher",
    "ComicBookBookNotesMatcher",
    "ComicBookBookOwnerMatcher",
    "ComicBookBookStoreMatcher",
    "ComicBookCharactersMatcher",
    "ComicBookColoristMatcher",
    "ComicBookCoverArtistMatcher",
    "ComicBookDirectoryMatcher",
    "ComicBookEditorMatcher",
    "ComicBookFileMatcher",
    "ComicBookFullPathMatcher",
    "ComicBookFormatMatcher",
    "ComicBookGenreMatcher",
    "ComicBookISBNMatcher",
    "ComicBookImprintMatcher",
    "ComicBookInkerMatcher",
    "ComicBookLettererMatcher",
    "ComicBookLocationsMatcher",
    "ComicBookMainCharacterOrTeamMatcher",
    "ComicBookNotesMatcher",
    "ComicBookPencillerMatcher",
    "ComicBookPublisherMatcher",
    "ComicBookReviewMatcher",
    "ComicBookScanInformationMatcher",
    "ComicBookSeriesGroupMatcher",
    "ComicBookSeriesMatcher",
    "ComicBookStoryArcMatcher",
    "ComicBookSummaryMatcher",
    "ComicBookTagsMatcher",
    "ComicBookTeamsMatcher",
    "ComicBookTitleMatcher",
    "ComicBookTranslatorMatcher",
    "ComicBookWebMatcher",
    "ComicBookWriterMatcher",
    "ComicBookAlternateCountMatcher",
    "ComicBookAlternateNumberMatcher",
    "ComicBookBookPriceMatcher",
    "ComicBookCommunityRatingMatcher",
    "ComicBookCountMatcher",
    "ComicBookDayMatcher",
    "ComicBookFileSizeMatcher",
    "ComicBookMonthMatcher",
    "ComicBookNumberMatcher",
    "ComicBookPageCountMatcher",
    "ComicBookRatingMatcher",
    "ComicBookReadPercentageMatcher",
    "ComicBookVolumeMatcher",
    "ComicBookYearMatcher",
    "ComicBookAddedMatcher",
    "ComicBookOpenedMatcher",
    "ComicBookReleasedMatcher",
    "ComicBookPublishedMatcher",
    "ComicBookBlackAndWhiteMatcher",
    "ComicBookSeriesCompleteMatcher",
    "ComicBookCheckedMatcher",
    "ComicBookIsLinkedMatcher",
    "ComicBookIsMissingMatcher",
    "ComicBookModifiedInfoMatcher",
    "ComicBookModifiedLibraryInfoMatcher",
    "ComicBookMangaMatcher",
    "ComicBookAllPropertiesMatcher",
    "ComicBookDuplicateMatcher",
    "SmartListSeriesAllCompleteMatcher",
];

/// ComicRust sait-il évaluer ce type de critère ?
pub fn is_supported(kind: &str) -> bool {
    getter(kind).is_some()
}

/// Types de critères (`xsi:type`) que ComicRust sait évaluer.
pub fn supported_kinds() -> Vec<String> {
    SUPPORTED.iter().map(|k| k.to_string()).collect()
}

/// Libellé français d'un type de critère (pour les messages).
pub fn describe_kind(kind: &str) -> String {
    let name = kind
        .strip_prefix("ComicBook")
        .or_else(|| kind.strip_prefix("SmartListSeries").map(|_| kind))
        .unwrap_or(kind)
        .trim_end_matches("Matcher");
    match name {
        "CustomValues" | "HasCustomValues" => "valeurs personnalisées".into(),
        "Duplicate" => "doublons".into(),
        "VirtualTag" => "étiquettes virtuelles".into(),
        "Week" => "semaine".into(),
        "NewPages" => "nouvelles pages".into(),
        "BookmarkCount" => "nombre de signets".into(),
        "Creation" | "Modified" => "date du fichier".into(),
        "ModifiedInfo" | "ModifiedLibraryInfo" => "informations modifiées".into(),
        "FileFormat" => "format de fichier".into(),
        "Language" => "langue".into(),
        _ if kind.starts_with("SmartListSeries") => {
            format!("statistique de série ({})", kind.trim_start_matches("SmartListSeries").trim_end_matches("Matcher"))
        }
        _ => name.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Évaluation
// ---------------------------------------------------------------------------

/// Découpage de « contient l'un de / tous » : sur `,` ou `;` s'il y en a, sinon sur les
/// espaces (même découpage que ComicRack).
fn split_values(v: &str) -> Vec<String> {
    let parts: Vec<&str> =
        if v.contains([',', ';']) { v.split([',', ';']).collect() } else { v.split_whitespace().collect() };
    parts.into_iter().map(str::trim).filter(|p| !p.is_empty()).map(str::to_string).collect()
}

fn num_match(op: i32, n: f32, v1: f32, v2: f32) -> bool {
    match op {
        0 => n == v1,
        1 => n > v1,
        2 => n < v1,
        3 => n >= v1 && n <= v2,
        _ => false,
    }
}

/// Date saisie dans ComicRack (culture française : jour d'abord), ou nombre de jours.
fn parse_match_date(v: &str, today: NaiveDate) -> Option<NaiveDate> {
    let t = v.trim();
    if t.is_empty() {
        return None;
    }
    let first = t.split([' ', 'T']).next().unwrap_or(t);
    for fmt in ["%d/%m/%Y", "%Y-%m-%d", "%d.%m.%Y", "%d-%m-%Y", "%m/%d/%Y"] {
        if let Ok(d) = NaiveDate::parse_from_str(first, fmt) {
            return Some(d);
        }
    }
    let days: i64 = t.parse().unwrap_or(0);
    today.checked_sub_signed(chrono::Duration::days(days))
}

/// Mots ignorés et séparateurs de `GroupInfo.CompressedName` (ComicRack).
const ARTICLES: [&str; 8] = ["the", "der", "die", "das", "le", "la", "les", "l'"];
const SEPARATORS: [char; 15] = [' ', '\t', '\n', '\r', '-', '~', ',', '.', ';', ':', '/', '\\', '\'', '\u{b4}', '`'];

fn compressed_name(s: &str) -> String {
    s.split(SEPARATORS).filter(|w| !w.is_empty() && !ARTICLES.iter().any(|a| a.eq_ignore_ascii_case(w))).collect()
}

/// Informations comparées pour trouver les doublons (`ComicBookDuplicateComparer`) :
/// série compressée, format, volume, numéro, langue, année, mois, jour, noir et blanc.
type DuplicateKey = (String, String, i32, String, String, i32, i32, i32, String);

/// Données calculées sur l'ensemble des livres, seulement si un critère en a besoin.
struct Ctx<'a> {
    books: &'a [LibraryBook],
    /// « Série complète » commune à tous les livres d'une série (série, volume).
    series_complete: Option<HashMap<(String, i32), YesNo>>,
    /// Livres en double parmi les candidats.
    duplicates: Option<HashSet<usize>>,
}

impl<'a> Ctx<'a> {
    fn new(books: &'a [LibraryBook], needs: &Needs, candidates: &[usize]) -> Self {
        let series_complete = needs.series.then(|| {
            // ComicBookSeriesStatistics : groupes (série proposée, volume) sur toute la bibliothèque.
            let mut m: HashMap<(String, i32), Option<YesNo>> = HashMap::new();
            for b in books {
                let v = yes_no(&b.series_complete);
                m.entry((shadow_series(b), b.shadow_volume()))
                    .and_modify(|e| {
                        if *e != Some(v) {
                            *e = Some(YesNo::Unknown);
                        }
                    })
                    .or_insert(Some(v));
            }
            m.into_iter().map(|(k, v)| (k, v.unwrap_or(YesNo::Unknown))).collect()
        });
        let duplicates = needs.duplicates.then(|| {
            let mut by_meta: HashMap<DuplicateKey, Vec<usize>> = HashMap::new();
            let mut by_path: HashMap<String, Vec<usize>> = HashMap::new();
            for &i in candidates {
                let b = &books[i];
                let key = (
                    // Casse respectée : ComicRack regroupe d'abord par une empreinte (hash)
                    // sensible à la casse, avant de comparer sans la casse.
                    compressed_name(&shadow_series(b)),
                    b.shadow_format(),
                    b.shadow_volume(),
                    shadow_number(b),
                    s(&b.language_iso).into_owned(),
                    Some(b.shadow_year()).filter(|y| *y >= 0).unwrap_or(-1),
                    b.month.filter(|m| *m >= 0).unwrap_or(-1),
                    b.day.filter(|d| *d >= 0).unwrap_or(-1),
                    s(&b.black_and_white).into_owned(),
                );
                by_meta.entry(key).or_default().push(i);
                if let Some(f) = b.file.as_deref().filter(|f| !f.is_empty()) {
                    by_path.entry(f.to_string()).or_default().push(i);
                }
            }
            by_meta.into_values().chain(by_path.into_values()).filter(|g| g.len() > 1).flatten().collect()
        });
        Self { books, series_complete, duplicates }
    }
}

/// Calculs d'ensemble demandés par les critères.
#[derive(Default)]
struct Needs {
    series: bool,
    duplicates: bool,
}

impl Matcher {
    fn needs(&self, n: &mut Needs) {
        match self {
            Matcher::Value { kind, .. } => match getter(kind) {
                Some(Getter::SeriesAllComplete) => n.series = true,
                Some(Getter::Duplicate) => n.duplicates = true,
                _ => {}
            },
            Matcher::Group { matchers, .. } => matchers.iter().for_each(|m| m.needs(n)),
        }
    }

    /// Types de critères non pris en charge (libellés), à ce niveau et en dessous.
    pub fn unsupported(&self, out: &mut Vec<String>) {
        match self {
            Matcher::Value { kind, op, value, value2, ignore_case, .. } => {
                let field_ref = |v: &str| v.trim_start().starts_with('{') && v.trim_end().ends_with('}');
                if getter(kind).is_none() {
                    out.push(describe_kind(kind));
                } else if *op == 7
                    && matches!(getter(kind), Some(Getter::Str(_) | Getter::AllProperties))
                    && build_regex(value, *ignore_case).is_err()
                {
                    out.push(format!("{} : expression régulière invalide « {value} »", describe_kind(kind)));
                } else if matches!(getter(kind), Some(Getter::AllProperties))
                    && AllOption::parse(&self.all_properties_option()).is_none()
                {
                    out.push(format!("toutes les propriétés (option « {} »)", self.all_properties_option()));
                } else if field_ref(value) || field_ref(value2) {
                    out.push(format!("{} comparé à un autre champ", describe_kind(kind)));
                }
            }
            Matcher::Group { matchers, .. } => matchers.iter().for_each(|m| m.unsupported(out)),
        }
    }

    pub fn is_time_dependent(&self) -> bool {
        match self {
            Matcher::Value { kind, op, .. } => op == &3 && matches!(getter(kind), Some(Getter::Date(_))),
            Matcher::Group { matchers, .. } => matchers.iter().any(Matcher::is_time_dependent),
        }
    }

    /// Un livre seul (sans statistiques de série ni doublons).
    pub fn matches(&self, b: &LibraryBook, today: NaiveDate) -> bool {
        let books = std::slice::from_ref(b);
        let ctx = Ctx::new(books, &Needs::default(), &[]);
        prepare(self, today).eval(0, &ctx)
    }
}

/// Critère préparé une fois pour tous les livres : type résolu, valeurs converties,
/// texte mis en minuscules, expression régulière compilée.
enum Prepared {
    Value {
        getter: Getter,
        op: i32,
        not: bool,
        ignore_case: bool,
        /// Valeur cherchée (en minuscules si la casse est ignorée).
        text: String,
        /// Valeurs de « contient l'un de / tous ».
        parts: Vec<String>,
        n1: f32,
        n2: f32,
        d1: Option<NaiveDate>,
        d2: Option<NaiveDate>,
        regex: Option<regex::Regex>,
        /// « Toutes les propriétés » : champs examinés.
        option: Option<AllOption>,
    },
    Group {
        mode: Mode,
        not: bool,
        items: Vec<Prepared>,
    },
    /// Critère inconnu (jamais vrai ; la liste est de toute façon signalée).
    Never {
        not: bool,
    },
}

fn prepare(m: &Matcher, today: NaiveDate) -> Prepared {
    match m {
        Matcher::Group { mode, not, matchers, .. } => {
            Prepared::Group { mode: *mode, not: *not, items: matchers.iter().map(|x| prepare(x, today)).collect() }
        }
        Matcher::Value { kind, op, value, value2, not, ignore_case, .. } => {
            let Some(getter) = getter(kind) else { return Prepared::Never { not: *not } };
            let option = match getter {
                Getter::AllProperties => match AllOption::parse(&m.all_properties_option()) {
                    Some(o) => Some(o),
                    // Option inconnue : critère signalé (`unsupported`), jamais vrai.
                    None => return Prepared::Never { not: *not },
                },
                _ => None,
            };
            let low = |v: &str| if *ignore_case { v.to_lowercase() } else { v.to_string() };
            let regex = (*op == 7 && matches!(getter, Getter::Str(_) | Getter::AllProperties))
                .then(|| build_regex(value, *ignore_case).ok())
                .flatten();
            Prepared::Value {
                op: *op,
                not: *not,
                ignore_case: *ignore_case,
                text: if *op == 6 { value.trim().to_lowercase() } else { low(value) },
                parts: split_values(value).iter().map(|p| low(p)).collect(),
                n1: parse_match_num(value),
                n2: parse_match_num(value2),
                d1: parse_match_date(value, today),
                d2: parse_match_date(value2, today),
                regex,
                option,
                getter,
            }
        }
    }
}

/// Expression régulière d'un critère : « Ignorer la casse » respecté, comme ComicRack
/// (`RegexOptions.IgnoreCase`). Erreur : syntaxe refusée (souvent une construction .NET
/// que Rust ne connaît pas, comme les assertions arrière) ; le critère est alors signalé
/// par [`Matcher::unsupported`].
fn build_regex(pattern: &str, ignore_case: bool) -> Result<regex::Regex, regex::Error> {
    regex::RegexBuilder::new(pattern).case_insensitive(ignore_case).build()
}

/// Comparaison de texte (opérateurs de `ComicBookStringMatcher`) ; `mv`/`parts` sont déjà
/// en minuscules si la casse est ignorée.
fn str_test(op: i32, value: &str, mv: &str, parts: &[String], ignore_case: bool, regex: Option<&regex::Regex>) -> bool {
    if op == 7 {
        return regex.is_some_and(|r| r.is_match(value));
    }
    if op == 6 {
        // « la liste contient » : un des éléments séparés par , ou ; vaut exactement la valeur.
        return value.split([',', ';']).any(|p| p.trim().to_lowercase() == mv);
    }
    let lowered;
    let v = if ignore_case {
        lowered = value.to_lowercase();
        lowered.as_str()
    } else {
        value
    };
    match op {
        0 => v == mv,
        1 => mv.is_empty() || v.contains(mv),
        2 => parts.is_empty() || parts.iter().any(|p| v.contains(p.as_str())),
        3 => !v.is_empty() && parts.iter().all(|p| v.contains(p.as_str())),
        4 => mv.is_empty() || v.starts_with(mv),
        5 => mv.is_empty() || v.ends_with(mv),
        _ => false,
    }
}

fn yes_no_test(op: i32, v: YesNo) -> bool {
    match op {
        1 => v == YesNo::No,
        2 => v == YesNo::Unknown,
        _ => v == YesNo::Yes,
    }
}

impl Prepared {
    fn not(&self) -> bool {
        match self {
            Prepared::Value { not, .. } | Prepared::Group { not, .. } | Prepared::Never { not } => *not,
        }
    }

    /// Le livre `i` satisfait-il le critère (en tenant compte de `Not`) ?
    fn eval(&self, i: usize, ctx: &Ctx) -> bool {
        self.test(i, ctx) != self.not()
    }

    fn test(&self, i: usize, ctx: &Ctx) -> bool {
        let b = &ctx.books[i];
        let (getter, op, ic, text, parts, n1, n2, d1, d2, regex, option) = match self {
            Prepared::Never { .. } => return false,
            Prepared::Group { mode, items, .. } => return combine(*mode, items, i, ctx),
            Prepared::Value { getter, op, ignore_case, text, parts, n1, n2, d1, d2, regex, option, .. } => {
                (getter, *op, *ignore_case, text, parts, *n1, *n2, *d1, *d2, regex.as_ref(), *option)
            }
        };
        match getter {
            Getter::Str(f) => str_test(op, &f(b), text, parts, ic, regex),
            Getter::Num(f) => num_match(op, f(b), n1, n2),
            Getter::Date(f) => {
                // Date absente = DateTime.MinValue : avant toute autre date.
                let c = f(b).cmp(&d1);
                match op {
                    0 => c.is_eq(),
                    1 => c.is_gt(),
                    2 => c.is_lt(),
                    3 => c.is_ge(),
                    4 => c.is_ge() && f(b).cmp(&d2).is_le(),
                    _ => false,
                }
            }
            Getter::YesNo(f) => yes_no_test(op, f(b)),
            Getter::Manga => {
                let m = b.manga.as_deref().unwrap_or("Unknown");
                match op {
                    1 => m == "YesAndRightToLeft",
                    2 => m == "No",
                    3 => m == "Unknown" || m.is_empty(),
                    _ => m == "Yes",
                }
            }
            Getter::SeriesAllComplete => {
                let v = ctx
                    .series_complete
                    .as_ref()
                    .and_then(|m| m.get(&(shadow_series(b), b.shadow_volume())))
                    .copied()
                    .unwrap_or(YesNo::Unknown);
                yes_no_test(op, v)
            }
            // « Activé » (0) : seulement les doublons ; « désactivé » : tous.
            Getter::Duplicate => op != 0 || ctx.duplicates.as_ref().is_some_and(|d| d.contains(&i)),
            Getter::AllProperties => {
                let option = option.unwrap_or(AllOption::All);
                all_properties_values(b, option).iter().any(|f| str_test(op, f, text, parts, ic, regex))
            }
        }
    }
}

/// Champs examinés par « Toutes les propriétés »
/// (`ComicBookAllPropertiesMatcher.MatcherOption`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AllOption {
    All,
    Series,
    Writer,
    Artists,
    Descriptive,
    File,
    Catalog,
}

impl AllOption {
    fn parse(v: &str) -> Option<Self> {
        Some(match v.trim() {
            "" | "All" => AllOption::All,
            "Series" => AllOption::Series,
            "Writer" => AllOption::Writer,
            "Artists" => AllOption::Artists,
            "Descriptive" => AllOption::Descriptive,
            "File" => AllOption::File,
            "Catalog" => AllOption::Catalog,
            _ => return None,
        })
    }
}

/// Valeurs examinées par « Toutes les propriétés » (`GetOptionValueSet` de ComicRack,
/// dans le même ordre). Pour `All`, les textes de volume, numéro et année sont
/// approchés (ComicRack les met en forme selon la langue : « V3 », « 12 (of 20) »).
fn all_properties_values(b: &LibraryBook, option: AllOption) -> Vec<Cow<'_, str>> {
    let f = s;
    let own = Cow::<str>::Owned;
    match option {
        AllOption::Series => {
            vec![
                own(shadow_series(b)),
                f(&b.alternate_series),
                own(b.shadow_format()),
                f(&b.series_group),
                f(&b.story_arc),
            ]
        }
        AllOption::Writer => vec![f(&b.writer)],
        AllOption::Artists => vec![
            f(&b.writer),
            f(&b.penciller),
            f(&b.inker),
            f(&b.colorist),
            f(&b.editor),
            f(&b.translator),
            f(&b.letterer),
            f(&b.cover_artist),
        ],
        AllOption::File => vec![f(&b.file)],
        AllOption::Descriptive => vec![
            f(&b.notes),
            f(&b.summary),
            f(&b.review),
            f(&b.tags),
            f(&b.characters),
            f(&b.teams),
            f(&b.main_character_or_team),
            f(&b.locations),
            f(&b.scan_information),
        ],
        AllOption::Catalog => vec![
            f(&b.book_age),
            f(&b.book_collection_status),
            f(&b.book_notes),
            f(&b.book_owner),
            f(&b.book_store),
            f(&b.book_location),
            f(&b.isbn),
        ],
        AllOption::All => {
            let volume = b.shadow_volume();
            let year = b.shadow_year();
            let number = shadow_number(b);
            let mut v = vec![
                own(shadow_series(b)),
                f(&b.alternate_series),
                f(&b.title),
                f(&b.series_group),
                f(&b.story_arc),
                f(&b.writer),
                f(&b.penciller),
                f(&b.inker),
                f(&b.colorist),
                f(&b.letterer),
                f(&b.editor),
                f(&b.translator),
                f(&b.cover_artist),
                f(&b.summary),
                f(&b.file),
                f(&b.genre),
                f(&b.notes),
                f(&b.review),
                f(&b.publisher),
                f(&b.imprint),
                own(if volume != -1 { format!("V{volume}") } else { String::new() }),
                own(if number == "-" { String::new() } else { number }),
                f(&b.alternate_number),
                own(if year != -1 { year.to_string() } else { String::new() }),
                own(b.shadow_format()),
                f(&b.age_rating),
                f(&b.tags),
                f(&b.characters),
                f(&b.teams),
                f(&b.main_character_or_team),
                f(&b.locations),
                f(&b.book_age),
                f(&b.book_collection_status),
                f(&b.book_notes),
                f(&b.book_owner),
                f(&b.book_store),
                f(&b.book_location),
                f(&b.isbn),
                f(&b.scan_information),
            ];
            // Valeurs personnalisées (`a=1,b=deux`) : les valeurs.
            if let Some(store) = &b.custom_values_store {
                v.extend(store.split(',').filter_map(|kv| kv.split_once('=')).map(|(_, x)| Cow::Borrowed(x)));
            }
            v
        }
    }
}

/// Combinaison de critères (`MatcherSet` de ComicRack) : « Et » = tous, « Ou » = au moins un ;
/// aucun critère = tous les livres.
fn combine(mode: Mode, items: &[Prepared], i: usize, ctx: &Ctx) -> bool {
    if items.is_empty() {
        return true;
    }
    match mode {
        Mode::And => items.iter().all(|m| m.eval(i, ctx)),
        Mode::Or => items.iter().any(|m| m.eval(i, ctx)),
    }
}

/// Mélange déterministe (xorshift) pour la sélection « au hasard ».
fn shuffle<T>(v: &mut [T], seed: i64) {
    let mut x = (seed as u64) ^ 0x9E37_79B9_7F4A_7C15;
    if x == 0 {
        x = 1;
    }
    for i in (1..v.len()).rev() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        v.swap(i, (x % (i as u64 + 1)) as usize);
    }
}

impl SmartQuery {
    /// Critères non pris en charge (vide : la liste peut être calculée).
    pub fn unsupported(&self) -> Vec<String> {
        let mut out = Vec::new();
        self.matchers.iter().for_each(|m| m.unsupported(&mut out));
        out.sort();
        out.dedup();
        out
    }

    /// La sélection « au hasard » de ComicRack ne peut pas être reproduite à l'identique.
    pub fn is_approximate(&self) -> bool {
        self.limit.as_ref().is_some_and(|l| l.selection == Selection::Random)
    }

    pub fn is_time_dependent(&self) -> bool {
        self.matchers.iter().any(Matcher::is_time_dependent)
    }

    pub fn matches(&self, b: &LibraryBook) -> bool {
        self.matches_on(b, Local::now().date_naive())
    }

    /// Un livre seul (sans statistiques de série ni doublons).
    pub fn matches_on(&self, b: &LibraryBook, today: NaiveDate) -> bool {
        let books = std::slice::from_ref(b);
        let ctx = Ctx::new(books, &Needs::default(), &[]);
        let items: Vec<Prepared> = self.matchers.iter().map(|m| prepare(m, today)).collect();
        combine(self.mode, &items, 0, &ctx)
    }

    /// Indices des livres retenus parmi `candidates` (ordre conservé), limite appliquée.
    pub fn select(&self, books: &[LibraryBook], candidates: impl IntoIterator<Item = usize>) -> Vec<usize> {
        let today = Local::now().date_naive();
        let candidates: Vec<usize> = candidates.into_iter().collect();
        let mut needs = Needs::default();
        self.matchers.iter().for_each(|m| m.needs(&mut needs));
        let ctx = Ctx::new(books, &needs, &candidates);
        let filtered: HashSet<&str> = self.filtered.iter().map(String::as_str).collect();
        let items: Vec<Prepared> = self.matchers.iter().map(|m| prepare(m, today)).collect();
        let mut out: Vec<usize> = candidates
            .into_iter()
            .filter(|&i| combine(self.mode, &items, i, &ctx))
            .filter(|&i| filtered.is_empty() || !filtered.contains(books[i].id.to_ascii_lowercase().as_str()))
            .collect();
        if let Some(limit) = &self.limit {
            match limit.selection {
                Selection::Position => {}
                Selection::SortedBySeries => {
                    // Clés calculées une fois par livre (et non à chaque comparaison) ; tri stable.
                    let mut keyed: Vec<(usize, String, String, i32, String)> = out
                        .iter()
                        .map(|&i| {
                            let x = &books[i];
                            (i, shadow_series(x).to_lowercase(), x.shadow_format(), x.shadow_volume(), shadow_number(x))
                        })
                        .collect();
                    keyed.sort_by(|x, y| {
                        x.1.cmp(&y.1)
                            .then_with(|| x.2.cmp(&y.2))
                            .then_with(|| x.3.cmp(&y.3))
                            .then_with(|| crate::providers::compare_natural(&x.4, &y.4))
                    });
                    out = keyed.into_iter().map(|k| k.0).collect();
                }
                Selection::Random => {
                    out.sort_by(|&a, &b| books[a].id.cmp(&books[b].id));
                    shuffle(&mut out, limit.seed);
                }
            }
            match limit.kind {
                LimitKind::Count => out.truncate(limit.value.max(0) as usize),
                LimitKind::Mb | LimitKind::Gb => {
                    let unit: i64 = if limit.kind == LimitKind::Gb { 1 << 30 } else { 1 << 20 };
                    let max = limit.value.saturating_mul(unit);
                    // `TakeWhile` : on s'arrête au premier dépassement.
                    let mut total = 0i64;
                    let cut = out
                        .iter()
                        .position(|&i| {
                            total += books[i].file_size.unwrap_or(0) as i64;
                            total >= max
                        })
                        .unwrap_or(out.len());
                    out.truncate(cut);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(kind: &str, op: i32, value: &str) -> Matcher {
        Matcher::value(kind, op, value, "", false, true)
    }

    fn book() -> LibraryBook {
        LibraryBook::from_xml(
            r#"<ComicBook Id="A" File="Z:\BD\COMET COLLECTION #224 2012_05 - Thalor Rising.cbz">
<Series>COMET COLLECTION</Series><Number>224</Number><Volume>3</Volume><Year>2012</Year><Month>5</Month>
<Writer>Jason Arrow, Jim Stelling</Writer><Characters>Thalor; Mort</Characters><PageCount>100</PageCount>
<LastPageRead>49</LastPageRead><Rating>4</Rating><Added>2019-10-01T12:58:00+02:00</Added>
<BlackAndWhite>No</BlackAndWhite><FileSize>52428800</FileSize></ComicBook>"#,
        )
        .unwrap()
    }

    #[test]
    fn supported_list_matches_getter() {
        for k in SUPPORTED {
            assert!(is_supported(k), "{k}");
        }
    }

    #[test]
    fn string_operators() {
        let b = book();
        let today = NaiveDate::from_ymd_opt(2026, 10, 21).unwrap();
        let t = |m: Matcher| m.matches(&b, today);
        assert!(t(v("ComicBookSeriesMatcher", 0, "comet collection")));
        assert!(t(v("ComicBookWriterMatcher", 1, "stelling")));
        assert!(t(v("ComicBookWriterMatcher", 2, "Byrnes, Stelling")));
        assert!(!t(v("ComicBookWriterMatcher", 3, "Byrnes Stelling")));
        assert!(t(v("ComicBookWriterMatcher", 3, "Arrow Stelling")));
        assert!(t(v("ComicBookWriterMatcher", 4, "jason")));
        assert!(t(v("ComicBookCharactersMatcher", 6, "mort")));
        assert!(!t(v("ComicBookCharactersMatcher", 6, "mor")));
        assert!(t(v("ComicBookFileMatcher", 7, r"#\d{3}")));
        assert!(t(v("ComicBookTitleMatcher", 1, "")), "« contient » vide : vrai, comme ComicRack");
        assert!(!t(v("ComicBookTitleMatcher", 3, "x")), "« contient tous » sur un champ vide : faux");
    }

    #[test]
    fn numbers_dates_yes_no() {
        let b = book();
        let today = NaiveDate::from_ymd_opt(2026, 10, 21).unwrap();
        let t = |m: Matcher| m.matches(&b, today);
        assert!(t(v("ComicBookNumberMatcher", 0, "224")));
        assert!(t(v("ComicBookYearMatcher", 1, "2011")));
        assert!(t(Matcher::value("ComicBookReadPercentageMatcher", 3, "1", "99", false, true)));
        assert!(t(v("ComicBookFileSizeMatcher", 1, "49.5")), "taille en Mo");
        assert!(t(v("ComicBookAddedMatcher", 2, "01/01/2020")), "date française jour/mois/année");
        assert!(t(v("ComicBookAddedMatcher", 0, "2019-10-01")));
        assert!(!t(v("ComicBookAddedMatcher", 3, "30")), "pas ajouté dans les 30 derniers jours");
        assert!(t(v("ComicBookPublishedMatcher", 1, "30/04/2012")));
        assert!(t(v("ComicBookBlackAndWhiteMatcher", 1, "")));
        assert!(t(v("ComicBookSeriesCompleteMatcher", 2, "")), "absent = inconnu");
        assert!(t(v("ComicBookCheckedMatcher", 0, "")), "coché par défaut");
    }

    /// « Ignorer la casse » s'applique aux expressions régulières (ComicRack : IgnoreCase) ;
    /// une expression invalide est signalée au lieu de ne jamais correspondre.
    #[test]
    fn regex_respects_ignore_case_and_invalid_is_reported() {
        let b = book();
        let today = NaiveDate::from_ymd_opt(2026, 10, 21).unwrap();
        assert!(v("ComicBookSeriesMatcher", 7, "comet").matches(&b, today), "casse ignorée");
        assert!(v("ComicBookAllPropertiesMatcher", 7, "^comet").matches(&b, today));
        let strict = Matcher::value("ComicBookSeriesMatcher", 7, "comet", "", false, false);
        assert!(!strict.matches(&b, today), "casse respectée si demandé");
        let q = SmartQuery { matchers: vec![v("ComicBookSeriesMatcher", 7, "(?<=x)y")], ..Default::default() };
        assert_eq!(q.unsupported(), ["Series : expression régulière invalide « (?<=x)y »"]);
        assert!(SmartQuery { matchers: vec![v("ComicBookSeriesMatcher", 7, "^C")], ..Default::default() }
            .unsupported()
            .is_empty());
    }

    /// Date abîmée (caractère non ASCII dans les 10 premiers octets) : absente, sans panique.
    #[test]
    fn damaged_date_does_not_panic() {
        let mut b = book();
        b.added = Some("2019-01-0\u{e9}1T00:00:00".into());
        let today = NaiveDate::from_ymd_opt(2026, 10, 21).unwrap();
        assert!(!v("ComicBookAddedMatcher", 1, "2000-01-01").matches(&b, today));
        assert!(v("ComicBookAddedMatcher", 2, "2000-01-01").matches(&b, today), "absente = avant tout");
    }

    #[test]
    fn decimal_comma_or_point() {
        assert_eq!(parse_match_num("4,5"), 4.5);
        assert_eq!(parse_match_num(" 4.5 "), 4.5);
        assert_eq!(parse_match_num("12"), 12.0);
        assert_eq!(parse_match_num("1,2,3"), -1.0);
        assert_eq!(parse_match_num("x"), -1.0);
        let b = book();
        let today = NaiveDate::from_ymd_opt(2026, 10, 21).unwrap();
        assert!(v("ComicBookRatingMatcher", 1, "3,5").matches(&b, today), "note 4 > 3,5");
        assert!(!v("ComicBookRatingMatcher", 1, "4,5").matches(&b, today));
        assert!(v("ComicBookFileSizeMatcher", 1, "49,5").matches(&b, today));
    }

    /// Critère « Toutes les propriétés » avec son `<Option>` (lu dans le XML d'origine).
    fn all_props(option: &str, value: &str) -> Matcher {
        let xml = format!(
            "<ComicBookMatcher xsi:type=\"ComicBookAllPropertiesMatcher\" MatchOperator=\"1\"><MatchValue>{value}</MatchValue><Option>{option}</Option></ComicBookMatcher>"
        );
        crate::comic_lists::parse_matcher(&xml).unwrap()
    }

    #[test]
    fn all_properties_option() {
        let b = book();
        let today = NaiveDate::from_ymd_opt(2026, 10, 21).unwrap();
        assert!(all_props("All", "stelling").matches(&b, today));
        assert!(all_props("Writer", "stelling").matches(&b, today));
        assert!(!all_props("Series", "stelling").matches(&b, today), "auteur hors des champs « Série »");
        assert!(all_props("Series", "comet").matches(&b, today));
        assert!(!all_props("Writer", "comet").matches(&b, today));
        assert!(all_props("Descriptive", "mort").matches(&b, today), "personnages");
        assert!(all_props("File", "thalor rising").matches(&b, today));
        assert!(!all_props("Catalog", "comet").matches(&b, today));
        assert!(v("ComicBookAllPropertiesMatcher", 1, "stelling").matches(&b, today), "sans <Option> : tout");
        let q = SmartQuery { matchers: vec![all_props("Futur", "x")], ..Default::default() };
        assert_eq!(q.unsupported(), ["toutes les propriétés (option « Futur »)"]);
        assert!(SmartQuery { matchers: vec![all_props("Writer", "x")], ..Default::default() }.unsupported().is_empty());
    }

    #[test]
    fn groups_not_and_unsupported() {
        let b = book();
        let today = NaiveDate::from_ymd_opt(2026, 10, 21).unwrap();
        let q = SmartQuery {
            mode: Mode::And,
            matchers: vec![
                v("ComicBookSeriesMatcher", 1, "comet"),
                Matcher::group(
                    Mode::Or,
                    false,
                    vec![v("ComicBookYearMatcher", 0, "1990"), v("ComicBookVolumeMatcher", 0, "3")],
                ),
                Matcher::value("ComicBookWriterMatcher", 1, "Byrnes", "", true, true),
            ],
            ..Default::default()
        };
        assert!(q.matches_on(&b, today));
        assert!(q.unsupported().is_empty());
        let q2 = SmartQuery {
            matchers: vec![v("SmartListSeriesCountMatcher", 1, "3"), v("ComicBookCustomValuesMatcher", 0, "x")],
            ..Default::default()
        };
        assert_eq!(q2.unsupported(), ["statistique de série (Count)", "valeurs personnalisées"]);
        let q3 = SmartQuery { matchers: vec![v("ComicBookSeriesMatcher", 0, "{Title}")], ..Default::default() };
        assert_eq!(q3.unsupported().len(), 1);
    }

    #[test]
    fn series_complete_and_duplicates() {
        let mk = |id: &str, series: &str, number: &str, complete: &str, file: &str| LibraryBook {
            id: id.into(),
            series: Some(series.into()),
            number: Some(number.into()),
            series_complete: Some(complete.into()),
            file: Some(file.into()),
            ..Default::default()
        };
        let books = vec![
            mk("a", "Blackmoor", "1", "Yes", "X:/Blackmoor 1.cbz"),
            mk("b", "Blackmoor", "2", "Yes", "X:/Blackmoor 2.cbz"),
            mk("c", "Thormund", "1", "Yes", "X:/Thormund 1.cbz"),
            mk("d", "Thormund", "2", "No", "X:/Thormund 2.cbz"),
            mk("e", "The Blackmoor", "2", "Yes", "X:/autre/Blackmoor 2.cbz"),
            mk("f", "Lanvoral", "1", "No", "X:/Lanvoral 1.cbz"),
            mk("g", "Lanvoral", "9", "No", "X:/Lanvoral 1.cbz"),
            // Casse différente : pas des doublons pour ComicRack (empreinte sensible à la casse).
            mk("h", "BLACKMOOR", "1", "Yes", "x:/BLACKMOOR 1.cbz"),
            mk("i", "Thormund", "3", "Yes", "x:/thormund 1.cbz"),
        ];
        let q = |kind: &str, op: i32| SmartQuery { matchers: vec![v(kind, op, "")], ..Default::default() };
        // Toute la série « Oui » : Blackmoor (a, b) ; « The Blackmoor » est une autre série.
        assert_eq!(q("SmartListSeriesAllCompleteMatcher", 0).select(&books, 0..7), [0, 1, 4]);
        let all = 0..books.len();
        assert_eq!(
            q("SmartListSeriesAllCompleteMatcher", 2).select(&books, 0..7),
            [2, 3],
            "Thormund : mélange → inconnu"
        );
        // Doublons : Blackmoor 2 (« The » ignoré) par les infos, Lanvoral par le chemin.
        assert_eq!(q("ComicBookDuplicateMatcher", 0).select(&books, all), [1, 4, 5, 6]);
        assert_eq!(q("ComicBookDuplicateMatcher", 1).select(&books, 0..7).len(), 7, "désactivé : tous");
    }

    #[test]
    fn limits() {
        let mut books = Vec::new();
        for i in 0..10 {
            let mut b = book();
            b.id = format!("id{i}");
            b.number = Some((10 - i).to_string());
            books.push(b);
        }
        let q = |limit| SmartQuery { limit: Some(limit), ..Default::default() };
        let pos = q(Limit { kind: LimitKind::Count, value: 3, selection: Selection::Position, seed: 0 });
        assert_eq!(pos.select(&books, 0..10), [0, 1, 2]);
        let series = q(Limit { kind: LimitKind::Count, value: 2, selection: Selection::SortedBySeries, seed: 0 });
        assert_eq!(series.select(&books, 0..10), [9, 8], "numéros 1 et 2");
        let mb = q(Limit { kind: LimitKind::Mb, value: 120, selection: Selection::Position, seed: 0 });
        assert_eq!(mb.select(&books, 0..10).len(), 2, "50 Mo chacun : 2 sous 120 Mo");
        let rnd = q(Limit { kind: LimitKind::Count, value: 4, selection: Selection::Random, seed: 7 });
        assert_eq!(rnd.select(&books, 0..10), rnd.select(&books, 0..10), "même graine, même tirage");
        assert!(rnd.is_approximate());
        // Limite démesurée : pas de débordement (liste vide en release avant).
        let huge = q(Limit { kind: LimitKind::Gb, value: 9_000_000_000, selection: Selection::Position, seed: 0 });
        assert_eq!(huge.select(&books, 0..10).len(), 10);
        let f = SmartQuery { filtered: vec!["id1".into()], ..Default::default() };
        assert_eq!(f.select(&books, 0..3), [0, 2]);
    }

    /// Livres synthétiques variés (ASCII, accents, sigma final, champs vides, séries communes).
    fn livres_synthetiques(n: usize) -> Vec<LibraryBook> {
        const SERIES: [&str; 8] = [
            "COMET COLLECTION",
            "Iron Mask",
            "Épée d'Ébène",
            "ΟΔΥΣΣΕΥΣ",
            "the Blackmoor",
            "",
            "Ünïcode Saga",
            "Lanvoral",
        ];
        (0..n)
            .map(|i| {
                let mut b = book();
                b.id = format!("ID-{:06}", (i * 7919) % n);
                b.series = Some(SERIES[i % SERIES.len()].to_string()).filter(|s| !s.is_empty());
                b.number = Some(format!("{}", i % 300));
                b.volume = Some((i % 5) as i32);
                b.year = Some(1950 + (i % 70) as i32);
                b.writer = (i % 9 != 0).then(|| format!("Auteur {}, Écrivain {} ; ΣΟΦΟΣ {}", i % 40, i % 13, i % 3));
                b.title = (i % 4 != 0).then(|| format!("Titre n°{i} Çà et là"));
                b.characters = Some(format!("Thalor; Mort, héros{}", i % 6));
                b.file = Some(format!("Z:\\BD\\Dossier {}\\Fichier {} (Ünï).cbz", i % 50, i));
                b.file_size = Some(1_000_000 + (i as u64 % 90) * 1_000_000);
                b
            })
            .collect()
    }

    fn requetes_synthetiques() -> Vec<SmartQuery> {
        let mut qs = Vec::new();
        let valeurs = [
            "",
            "comet",
            "COMET",
            "mort",
            "auteur 3",
            "écrivain 4",
            "σοφος",
            "ΣΟΦΟΣ 1",
            "thalor, mort",
            "ünï",
            "dossier 7",
            "(ünï).cbz",
            "x, 12",
        ];
        for kind in [
            "ComicBookSeriesMatcher",
            "ComicBookWriterMatcher",
            "ComicBookTitleMatcher",
            "ComicBookCharactersMatcher",
            "ComicBookFileMatcher",
            "ComicBookDirectoryMatcher",
            "ComicBookAllPropertiesMatcher",
        ] {
            for op in 0..=7 {
                for val in valeurs {
                    for ic in [true, false] {
                        for not in [false, true] {
                            let m = Matcher::value(kind, op, val, "", not, ic);
                            qs.push(SmartQuery { matchers: vec![m], ..Default::default() });
                        }
                    }
                }
            }
        }
        qs
    }

    /// Condensé des résultats de toutes les requêtes (pour comparer avant/après une optimisation).
    fn empreinte(books: &[LibraryBook], qs: &[SmartQuery]) -> (usize, u64) {
        let (mut total, mut h) = (0usize, 0xcbf2_9ce4_8422_2325u64);
        for q in qs {
            for i in q.select(books, 0..books.len()) {
                total += 1;
                h = (h ^ i as u64).wrapping_mul(0x0100_0000_01b3);
            }
            h = (h ^ 0xFFFF).wrapping_mul(0x0100_0000_01b3);
        }
        (total, h)
    }

    /// Tri « par série » : mêmes résultats que le comparateur d'origine (clés recalculées à chaque comparaison).
    #[test]
    fn tri_par_serie_identique_a_l_ancien() {
        let books = livres_synthetiques(400);
        let tout: Vec<usize> = (0..books.len()).collect();
        let lim = Limit { kind: LimitKind::Count, value: 1_000_000, selection: Selection::SortedBySeries, seed: 0 };
        let obtenu = SmartQuery { limit: Some(lim), ..Default::default() }.select(&books, tout.iter().copied());
        let mut attendu = tout;
        attendu.sort_by(|&a, &b| {
            let (x, y) = (&books[a], &books[b]);
            shadow_series(x)
                .to_lowercase()
                .cmp(&shadow_series(y).to_lowercase())
                .then(x.shadow_format().cmp(&y.shadow_format()))
                .then(x.shadow_volume().cmp(&y.shadow_volume()))
                .then_with(|| crate::providers::compare_natural(&shadow_number(x), &shadow_number(y)))
        });
        assert_eq!(obtenu, attendu);
    }

    #[test]
    #[ignore]
    fn mesure_listes_50000_livres() {
        let books = livres_synthetiques(50_000);
        let mut qs = requetes_synthetiques();
        qs.retain(|q| matches!(&q.matchers[0], Matcher::Value { value, op, not: false, .. } if value == "comet" || *op == 6 || *op == 7 && value == "mort" || value == "ünï"));
        let lim = Limit { kind: LimitKind::Count, value: 1000, selection: Selection::SortedBySeries, seed: 0 };
        qs.push(SmartQuery { limit: Some(lim), filtered: vec!["id-000010".into()], ..Default::default() });
        let mut best = std::time::Duration::MAX;
        let mut res = (0, 0);
        for _ in 0..3 {
            let t = std::time::Instant::now();
            res = empreinte(&books, &qs);
            best = best.min(t.elapsed());
        }
        println!("{} requêtes x 50 000 livres : {best:?} (résultats {res:?})", qs.len());
    }

    #[test]
    #[ignore]
    fn empreinte_complete() {
        let books = livres_synthetiques(2_000);
        let mut qs = requetes_synthetiques();
        let lim = Limit { kind: LimitKind::Count, value: 300, selection: Selection::SortedBySeries, seed: 0 };
        qs.push(SmartQuery { limit: Some(lim), filtered: vec!["id-000010".into()], ..Default::default() });
        println!("EMPREINTE {} requêtes {:?}", qs.len(), empreinte(&books, &qs));
    }

    #[test]
    #[ignore]
    fn mesure_tri_50000_livres() {
        let books = livres_synthetiques(50_000);
        let lim = Limit { kind: LimitKind::Count, value: 1_000_000, selection: Selection::SortedBySeries, seed: 0 };
        let q = SmartQuery { limit: Some(lim), ..Default::default() };
        let mut best = std::time::Duration::MAX;
        for _ in 0..5 {
            let t = std::time::Instant::now();
            let r = q.select(&books, 0..books.len());
            best = best.min(t.elapsed());
            assert_eq!(r.len(), 50_000);
        }
        println!("TRI 50 000 livres : {best:?}");
    }
}
