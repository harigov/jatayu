//! What the assistant makes files from, and reads them back into to change
//! them: a text document as Markdown (or, for a web page or a PDF, HTML), a
//! presentation as its slides, a spreadsheet as its sheets of cells.
//!
//! # One shape a family
//!
//! Every format the assistant writes belongs to a [`Family`], and every
//! family has one [`Source`] shape. A Word file, an OpenDocument text, a PDF,
//! a web page and a Markdown file are all written from a [`TextDoc`]; a
//! PowerPoint, an OpenDocument presentation and a PDF of slides from a
//! [`Deck`]; an Excel workbook, an OpenDocument spreadsheet and a CSV from a
//! [`Workbook`]. The service's `documents::formats` has one module a format,
//! and each of them reads, loads and writes it: the single place where that
//! format is understood.
//!
//! # Changing a file
//!
//! A file is changed by loading it back into its family's shape
//! ([`Loaded`]), changing that, and writing it again in its own format, in
//! place. A file this app wrote comes back exactly as it was written
//! ([`Loaded::made_here`]); one made elsewhere comes back as far as the shape
//! can hold it, and what it cannot hold -- another program's styles, charts,
//! comments -- is named in [`Loaded::left_out`], because writing it again
//! loses that. The tools ask before they do.
//!
//! # Pictures
//!
//! A source names a picture by a key: `files:<id>` for a picture in Files,
//! `picture:<n>` for one that came out of a loaded file. The bytes travel
//! beside the source in [`Pictures`], already made ready by the service
//! (upright, at most a couple of thousand pixels, PNG or JPEG, with its
//! size): a writer never decodes a picture, and never reaches for one that is
//! not in the map -- a key with no picture is left out of what is written.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::documents::DocFormat;

/// What every writer puts in a file's properties as the program that wrote
/// it -- `docProps/app.xml`'s `Application`, an OpenDocument's
/// `meta:generator`, a PDF's `Producer`, a web page's `generator` -- and what
/// a loader looks for to say a file is [`Loaded::made_here`].
pub const GENERATOR: &str = "Jatayu";

/// The key prefix of a picture in Files: `files:<id>`.
pub const FILES_PICTURE: &str = "files:";

/// The key prefix of a picture that came out of a loaded file: `picture:<n>`,
/// numbered from 1 in the order the file holds them.
pub const LOADED_PICTURE: &str = "picture:";

/// The line in a Markdown source that starts a new page. An HTML comment, so
/// any other Markdown reader shows nothing for it.
pub const PAGE_BREAK: &str = "<!-- page break -->";

/// The accent a deck has when none is asked for: a calm blue that reads on
/// white and on near-black alike.
pub const DEFAULT_ACCENT: &str = "2563EB";

/// The most slides one deck may have.
pub const MAX_SLIDES: usize = 200;

/// The most sheets, rows and columns one workbook may have when written.
pub const MAX_SHEETS: usize = 50;
pub const MAX_ROWS: usize = 100_000;
pub const MAX_COLUMNS: usize = 1_000;

/// The kinds of thing the assistant writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Family {
    /// A document of headings, paragraphs, lists, tables and pictures.
    Text,
    /// A presentation: a deck of slides.
    Slides,
    /// A spreadsheet: sheets of cells.
    Sheets,
}

impl Family {
    /// The formats a source of this family is written as. The first is what
    /// is made when the name gives no extension.
    pub fn formats(self) -> &'static [DocFormat] {
        match self {
            Family::Text => &[
                DocFormat::Docx,
                DocFormat::Odt,
                DocFormat::Pdf,
                DocFormat::Html,
                DocFormat::Markdown,
            ],
            Family::Slides => &[DocFormat::Pptx, DocFormat::Odp, DocFormat::Pdf],
            Family::Sheets => &[DocFormat::Xlsx, DocFormat::Ods, DocFormat::Csv],
        }
    }

    /// Whether `format` is one this family is written as.
    pub fn writes(self, format: DocFormat) -> bool {
        self.formats().contains(&format)
    }
}

/// The extension a file written as `format` is given, without the dot.
/// `None` for a format nothing here writes.
pub fn extension(format: DocFormat) -> Option<&'static str> {
    Some(match format {
        DocFormat::Docx => "docx",
        DocFormat::Odt => "odt",
        DocFormat::Pdf => "pdf",
        DocFormat::Html => "html",
        DocFormat::Markdown => "md",
        DocFormat::Pptx => "pptx",
        DocFormat::Odp => "odp",
        DocFormat::Xlsx => "xlsx",
        DocFormat::Ods => "ods",
        DocFormat::Csv => "csv",
        _ => return None,
    })
}

/// What a file is written from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "family")]
pub enum Source {
    Text(TextDoc),
    Slides(Deck),
    Sheets(Workbook),
}

impl Source {
    pub fn family(&self) -> Family {
        match self {
            Source::Text(_) => Family::Text,
            Source::Slides(_) => Family::Slides,
            Source::Sheets(_) => Family::Sheets,
        }
    }
}

// ---- text -----------------------------------------------------------------

/// A text document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextDoc {
    /// The document's title, for its properties (and a web page's
    /// `<title>`). Not drawn on the page: a title the reader should see is
    /// the body's first heading. Empty for none.
    #[serde(default)]
    pub title: String,
    pub body: TextBody,
    /// The paper a page is laid out on, for the formats that have pages.
    #[serde(default)]
    pub paper: Paper,
}

/// What a text document says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "text")]
pub enum TextBody {
    /// CommonMark with GitHub's tables, strikethrough and task lists; a
    /// picture as `![words](files:<id>)`; [`PAGE_BREAK`] on a line of its
    /// own for a new page. Raw HTML in it is shown as text, never run.
    Markdown(String),
    /// A whole page of HTML and CSS, for a web page or a PDF that is
    /// designed rather than written: made safe before it is kept or printed
    /// (no scripts, no frames, nothing fetched), pictures as `src="files:<id>"`.
    Html(String),
}

impl TextBody {
    pub fn text(&self) -> &str {
        match self {
            TextBody::Markdown(text) | TextBody::Html(text) => text,
        }
    }
}

/// A sheet of paper.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Paper {
    #[default]
    A4,
    Letter,
}

impl Paper {
    /// Width and height in millimetres, upright.
    pub fn size_mm(self) -> (f64, f64) {
        match self {
            Paper::A4 => (210.0, 297.0),
            Paper::Letter => (215.9, 279.4),
        }
    }

    /// The paper people print on in time zone `tz`: Letter in the Americas
    /// that use it (the United States, Canada, Mexico and a few more), A4
    /// everywhere else.
    pub fn for_zone(tz: &str) -> Paper {
        const LETTER: &[&str] = &[
            "America/New_York",
            "America/Detroit",
            "America/Chicago",
            "America/Denver",
            "America/Phoenix",
            "America/Los_Angeles",
            "America/Anchorage",
            "America/Juneau",
            "America/Boise",
            "America/Indiana/Indianapolis",
            "America/Kentucky/Louisville",
            "America/Toronto",
            "America/Vancouver",
            "America/Edmonton",
            "America/Winnipeg",
            "America/Halifax",
            "America/St_Johns",
            "America/Regina",
            "America/Mexico_City",
            "America/Tijuana",
            "America/Monterrey",
            "America/Puerto_Rico",
            "America/Santiago",
            "America/Bogota",
            "America/Caracas",
            "America/Manila",
            "Asia/Manila",
            "Pacific/Honolulu",
            "US/Eastern",
            "US/Central",
            "US/Mountain",
            "US/Pacific",
        ];
        if LETTER.contains(&tz) || tz.starts_with("America/Indiana/") {
            Paper::Letter
        } else {
            Paper::A4
        }
    }
}

// ---- slides ---------------------------------------------------------------

/// A presentation.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Deck {
    /// The deck's title, for its properties. Empty for none.
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub theme: Theme,
    pub slides: Vec<Slide>,
}

/// How a deck looks: light or dark, and one accent colour for titles, rules
/// and bullets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Theme {
    #[serde(default)]
    pub dark: bool,
    /// Six hex digits, upper case, no `#`.
    #[serde(default = "default_accent")]
    pub accent: String,
}

fn default_accent() -> String {
    DEFAULT_ACCENT.to_string()
}

impl Default for Theme {
    fn default() -> Self {
        Self { dark: false, accent: default_accent() }
    }
}

/// One slide. Which fields are drawn depends on its [`Layout`]; a field the
/// layout has no place for is left out of what is written.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Slide {
    #[serde(default)]
    pub layout: Layout,
    #[serde(default)]
    pub title: String,
    /// Under the title on a [`Layout::Title`] or [`Layout::Section`] slide.
    #[serde(default)]
    pub subtitle: String,
    /// Markdown: bullets (nested by indenting), short paragraphs, bold,
    /// italic, links, and at most one small table. The left column on a
    /// [`Layout::TwoColumns`] slide; the caption on a [`Layout::Picture`] one.
    #[serde(default)]
    pub body: String,
    /// Markdown for the right column of a [`Layout::TwoColumns`] slide.
    #[serde(default)]
    pub right: String,
    /// A picture's key (see the module doc): beside the body on a
    /// [`Layout::Content`] slide, filling a [`Layout::Picture`] one.
    #[serde(default)]
    pub picture: Option<String>,
    /// The speaker's notes, plain text.
    #[serde(default)]
    pub notes: String,
}

/// How a slide is laid out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    /// The deck's opening: a large title and a subtitle, centred.
    Title,
    /// A divider between parts: a title and a subtitle.
    Section,
    /// A title over a body, and a picture beside it when there is one.
    #[default]
    Content,
    /// A title over two columns: `body` on the left, `right` on the right.
    TwoColumns,
    /// A title over one large picture, with `body` as a short caption.
    Picture,
}

impl Layout {
    pub const ALL: [Layout; 5] =
        [Layout::Title, Layout::Section, Layout::Content, Layout::TwoColumns, Layout::Picture];

    /// The name a tool call spells it with.
    pub fn name(self) -> &'static str {
        match self {
            Layout::Title => "title",
            Layout::Section => "section",
            Layout::Content => "content",
            Layout::TwoColumns => "two_columns",
            Layout::Picture => "picture",
        }
    }

    pub fn parse(name: &str) -> Option<Layout> {
        Layout::ALL.into_iter().find(|l| l.name() == name.trim().to_ascii_lowercase())
    }
}

// ---- sheets ---------------------------------------------------------------

/// A spreadsheet.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workbook {
    pub sheets: Vec<Sheet>,
}

/// One sheet: rows of cells from `A1`, row-major.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sheet {
    pub name: String,
    /// Per column from `A`; fewer than the columns used is fine.
    #[serde(default)]
    pub columns: Vec<Column>,
    #[serde(default)]
    pub rows: Vec<Vec<Cell>>,
    /// The first row is a header: drawn bold, and frozen so it stays in
    /// view while the rest scrolls.
    #[serde(default)]
    pub header: bool,
}

/// How a column is drawn.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    /// In characters of the default font, as Excel counts a column's width.
    #[serde(default)]
    pub width: Option<f64>,
    /// A number format code, as [`Cell::format`].
    #[serde(default)]
    pub format: Option<String>,
}

/// One cell.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cell {
    pub value: CellValue,
    /// A number format code in Excel's spelling -- `#,##0.00`, `0%`,
    /// `yyyy-mm-dd`, `"$"#,##0.00` -- or `None` for the column's, else the
    /// general one (and `yyyy-mm-dd` / `yyyy-mm-dd hh:mm` for a date).
    #[serde(default)]
    pub format: Option<String>,
    #[serde(default)]
    pub bold: bool,
}

impl Cell {
    pub fn new(value: CellValue) -> Self {
        Self { value, format: None, bold: false }
    }

    pub fn is_empty(&self) -> bool {
        matches!(self.value, CellValue::Empty) && self.format.is_none() && !self.bold
    }
}

/// What a cell holds.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type", content = "value")]
pub enum CellValue {
    #[default]
    Empty,
    Text(String),
    Number(f64),
    Bool(bool),
    Date(jiff::civil::Date),
    DateTime(jiff::civil::DateTime),
    /// A formula in Excel's A1 spelling with commas between arguments,
    /// without its leading `=`: `SUM(B2:B9)`, `Sheet2!A1*2`. Written for the
    /// spreadsheet program to work out when the file is opened.
    Formula(String),
}

/// The names a tool call may give a number format, and the code each stands
/// for. Anything else is taken as a code itself.
pub const NAMED_FORMATS: &[(&str, &str)] = &[
    ("integer", "#,##0"),
    ("decimal", "#,##0.00"),
    ("percent", "0%"),
    ("percent_decimal", "0.0%"),
    ("date", "yyyy-mm-dd"),
    ("time", "hh:mm"),
    ("datetime", "yyyy-mm-dd hh:mm"),
];

/// A format as a tool call gave it, as the code to write: a name from
/// [`NAMED_FORMATS`] stands for its code, `general` (or nothing) for none,
/// and anything else is a code already.
pub fn format_code(given: &str) -> Option<String> {
    let given = given.trim();
    if given.is_empty() || given.eq_ignore_ascii_case("general") {
        return None;
    }
    let lower = given.to_ascii_lowercase();
    Some(
        NAMED_FORMATS
            .iter()
            .find(|(name, _)| *name == lower)
            .map_or_else(|| given.to_string(), |(_, code)| (*code).to_string()),
    )
}

/// The letters of the column at `index`, from 0: `A`, `Z`, `AA`.
pub fn column_name(index: usize) -> String {
    let mut n = index + 1;
    let mut out = Vec::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        out.push(b'A' + rem as u8);
        n = (n - 1) / 26;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// The column index, from 0, of letters like `AA`. `None` for anything
/// that is not one to three letters.
pub fn column_index(letters: &str) -> Option<usize> {
    if letters.is_empty() || letters.len() > 3 || !letters.bytes().all(|b| b.is_ascii_alphabetic())
    {
        return None;
    }
    let mut n = 0usize;
    for b in letters.bytes() {
        n = n * 26 + usize::from(b.to_ascii_uppercase() - b'A' + 1);
    }
    Some(n - 1)
}

/// A cell's address like `B7` (any case, `$` allowed) as its row and column,
/// each from 0. `None` for anything else.
pub fn parse_cell_ref(address: &str) -> Option<(usize, usize)> {
    let address = address.trim().replace('$', "");
    let split = address.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = address.split_at(split);
    let column = column_index(letters)?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) || digits.starts_with('0')
    {
        return None;
    }
    let row: usize = digits.parse().ok()?;
    Some((row - 1, column))
}

/// The address of the cell at `row` and `column`, each from 0: `B7`.
pub fn cell_ref(row: usize, column: usize) -> String {
    format!("{}{}", column_name(column), row + 1)
}

// ---- pictures and loading -------------------------------------------------

/// A picture made ready to be put in a file: upright, at most a couple of
/// thousand pixels on its longer side, PNG or JPEG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// `image/png` or `image/jpeg`.
    pub mime: String,
    pub bytes: Vec<u8>,
    /// In pixels.
    pub width: u32,
    pub height: u32,
}

impl Picture {
    /// The extension of a part or file holding it.
    pub fn extension(&self) -> &'static str {
        if self.mime == "image/png" { "png" } else { "jpeg" }
    }
}

/// The pictures a source names, by key.
pub type Pictures = BTreeMap<String, Picture>;

/// A file read back into what it can be changed as.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub source: Source,
    /// The pictures that came out of the file, by their `picture:<n>` keys.
    pub pictures: Pictures,
    /// Whether the file says this app wrote it, so that writing it again
    /// from [`Loaded::source`] loses nothing. Always so for a plain text
    /// format -- Markdown, a web page, CSV -- which is changed as it is.
    pub made_here: bool,
    /// What the file held that the source does not, in a few words each for
    /// a person: "charts", "comments", "its own fonts and colours". Lost if
    /// the file is written again. Empty when [`Loaded::made_here`].
    pub left_out: Vec<String>,
}

/// The keys of the pictures `source` names, each once, in the order they
/// first appear: `![..](files:..)` and `![..](picture:..)` in Markdown,
/// `src="files:.."` in HTML, a slide's `picture` and the pictures in its
/// body and right column. Links that are not pictures are not keys.
pub fn picture_keys(source: &Source) -> Vec<String> {
    // Filled in by the core's tools (see docs/plans/making-documents.md).
    let _ = source;
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_are_named_as_spreadsheets_name_them() {
        assert_eq!(column_name(0), "A");
        assert_eq!(column_name(25), "Z");
        assert_eq!(column_name(26), "AA");
        assert_eq!(column_name(701), "ZZ");
        assert_eq!(column_name(702), "AAA");
        for i in [0, 1, 25, 26, 27, 51, 52, 701, 702, 16_383] {
            assert_eq!(column_index(&column_name(i)), Some(i));
        }
        assert_eq!(column_index("xfd"), Some(16_383));
        assert_eq!(column_index(""), None);
        assert_eq!(column_index("A1"), None);
    }

    #[test]
    fn cell_addresses_read_both_ways() {
        assert_eq!(parse_cell_ref("A1"), Some((0, 0)));
        assert_eq!(parse_cell_ref("$c$12"), Some((11, 2)));
        assert_eq!(parse_cell_ref("AA100"), Some((99, 26)));
        assert_eq!(parse_cell_ref("A0"), None);
        assert_eq!(parse_cell_ref("A01"), None);
        assert_eq!(parse_cell_ref("12"), None);
        assert_eq!(parse_cell_ref("B"), None);
        assert_eq!(cell_ref(6, 1), "B7");
    }

    #[test]
    fn named_formats_stand_for_codes() {
        assert_eq!(format_code("percent").as_deref(), Some("0%"));
        assert_eq!(format_code(" General "), None);
        assert_eq!(format_code(""), None);
        assert_eq!(format_code("\"$\"#,##0.00").as_deref(), Some("\"$\"#,##0.00"));
    }

    #[test]
    fn every_family_writes_its_first_format_and_has_an_extension_for_each() {
        for family in [Family::Text, Family::Slides, Family::Sheets] {
            for format in family.formats() {
                assert!(extension(*format).is_some(), "{format:?}");
                assert!(family.writes(*format));
            }
        }
        assert!(!Family::Sheets.writes(DocFormat::Pdf));
    }

    #[test]
    fn paper_follows_the_zone() {
        assert_eq!(Paper::for_zone("America/Los_Angeles"), Paper::Letter);
        assert_eq!(Paper::for_zone("Asia/Kolkata"), Paper::A4);
        assert_eq!(Paper::for_zone("Europe/London"), Paper::A4);
    }

    #[test]
    fn a_source_round_trips_through_json() {
        let source = Source::Sheets(Workbook {
            sheets: vec![Sheet {
                name: "Budget".into(),
                columns: vec![Column { width: Some(12.0), format: Some("0%".into()) }],
                rows: vec![vec![
                    Cell::new(CellValue::Text("Rent".into())),
                    Cell::new(CellValue::Number(1200.0)),
                    Cell::new(CellValue::Formula("SUM(B1:B1)".into())),
                    Cell::new(CellValue::Date(jiff::civil::date(2026, 12, 14))),
                ]],
                header: true,
            }],
        });
        let json = serde_json::to_string(&source).unwrap();
        assert_eq!(serde_json::from_str::<Source>(&json).unwrap(), source);
        let deck = Source::Slides(Deck { slides: vec![Slide::default()], ..Deck::default() });
        let json = serde_json::to_string(&deck).unwrap();
        assert_eq!(serde_json::from_str::<Source>(&json).unwrap(), deck);
    }
}
