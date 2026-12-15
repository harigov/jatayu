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
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) || digits.starts_with('0') {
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
    /// from [`Loaded::source`] loses nothing. Always so for Markdown and
    /// plain text, which are changed as they are; a web page only when it
    /// carries this app's mark and sanitizing it changes nothing, a CSV only
    /// when it writes back exactly as it is.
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
    let mut keys: Vec<String> = Vec::new();
    let mut add = |found: Vec<String>| {
        for key in found {
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
    };
    match source {
        Source::Text(doc) => match &doc.body {
            TextBody::Markdown(text) => add(markdown_picture_keys(text)),
            TextBody::Html(page) => add(html_picture_keys(page)),
        },
        Source::Slides(deck) => {
            for slide in &deck.slides {
                if let Some(key) = slide.picture.as_deref().map(str::trim)
                    && is_picture_key(key)
                {
                    add(vec![key.to_string()]);
                }
                add(markdown_picture_keys(&slide.body));
                add(markdown_picture_keys(&slide.right));
            }
        }
        Source::Sheets(_) => {}
    }
    keys
}

/// Whether `key` is spelled as a picture key: `files:` or `picture:` and
/// something after it.
pub fn is_picture_key(key: &str) -> bool {
    [FILES_PICTURE, LOADED_PICTURE].iter().any(|p| key.len() > p.len() && key.starts_with(p))
}

/// The picture keys in Markdown images, `![words](key)`, leaving out fenced
/// code, where an example of an image is not one.
fn markdown_picture_keys(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut fence: Option<char> = None;
    for line in text.lines() {
        let trimmed = line.trim_start();
        let marker = trimmed.chars().next().filter(|c| *c == '`' || *c == '~');
        if let Some(m) = marker
            && trimmed.starts_with(&m.to_string().repeat(3))
        {
            fence = match fence {
                None => Some(m),
                Some(open) if open == m => None,
                other => other,
            };
            continue;
        }
        if fence.is_some() {
            continue;
        }
        let mut rest = line;
        while let Some(at) = rest.find("![") {
            rest = &rest[at + 2..];
            // The words end at the first `](`; they may hold `[` pairs.
            let Some(close) = rest.find("](") else { break };
            let after = &rest[close + 2..];
            let after = after.trim_start();
            let dest: &str = if let Some(inner) = after.strip_prefix('<') {
                inner.split('>').next().unwrap_or("")
            } else {
                after.split(|c: char| c.is_whitespace() || c == ')').next().unwrap_or("")
            };
            let dest = dest.trim();
            if is_picture_key(dest) {
                found.push(dest.to_string());
            }
            rest = &rest[close + 2..];
        }
    }
    found
}

/// The picture keys in a page's `src="files:<id>"` attributes.
fn html_picture_keys(page: &str) -> Vec<String> {
    let lower = page.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = lower[from..].find("src") {
        let start = from + at;
        from = start + 3;
        let before_ok =
            start == 0 || !(bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'-');
        if !before_ok {
            continue;
        }
        let rest = page[from..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else { continue };
        let rest = rest.trim_start();
        let value = match rest.chars().next() {
            Some(q @ ('"' | '\'')) => rest[1..].split(q).next().unwrap_or(""),
            _ => rest.split(|c: char| c.is_whitespace() || c == '>').next().unwrap_or(""),
        };
        let value = value.trim();
        if is_picture_key(value) {
            found.push(value.to_string());
        }
    }
    found
}

// ---- cells as a tool call spells them ----------------------------------

impl Cell {
    /// A cell as a tool call gives it: a string (text; starting with `=` a
    /// formula; `'=` for text that starts with `=`), a number, a boolean,
    /// `null` (empty), or an object `{"value": .., "format": .., "bold": ..}`,
    /// `{"date": "2026-12-14"}` or `{"datetime": "2026-12-14T09:30"}`.
    /// `Err` says in words what is wrong with it.
    pub fn from_json(value: &serde_json::Value) -> Result<Cell, String> {
        use serde_json::Value;
        match value {
            Value::Object(map) => {
                let mut cell = Cell::default();
                let mut found = false;
                for (key, v) in map {
                    match key.as_str() {
                        "value" => {
                            cell.value = scalar_value(v)?;
                            found = true;
                        }
                        "date" => {
                            let raw = v.as_str().ok_or("`date` must be text like 2026-12-14")?;
                            let date = raw.trim().parse::<jiff::civil::Date>().map_err(|_| {
                                format!("{raw:?} is not a date; write it like 2026-12-14")
                            })?;
                            cell.value = CellValue::Date(date);
                            found = true;
                        }
                        "datetime" => {
                            let raw = v.as_str().ok_or("`datetime` must be text")?.trim();
                            let at = raw
                                .parse::<jiff::civil::DateTime>()
                                .or_else(|_| format!("{raw}:00").parse::<jiff::civil::DateTime>())
                                .map_err(|_| {
                                    format!(
                                        "{raw:?} is not a date and time; write it like \
                                         2026-12-14T09:30"
                                    )
                                })?;
                            cell.value = CellValue::DateTime(at);
                            found = true;
                        }
                        "format" => {
                            if let Some(given) = v.as_str() {
                                cell.format = format_code(given);
                            } else if !v.is_null() {
                                return Err("`format` must be text".into());
                            }
                        }
                        "bold" => cell.bold = v.as_bool().ok_or("`bold` must be true or false")?,
                        other => {
                            return Err(format!(
                                "a cell has no `{other}`; it has value, date, datetime, format \
                                 and bold"
                            ));
                        }
                    }
                }
                if !found {
                    return Err("a cell object needs a `value`, `date` or `datetime`".into());
                }
                Ok(cell)
            }
            other => Ok(Cell::new(scalar_value(other)?)),
        }
    }
}

/// The longest formula a cell may hold, in characters.
const MAX_FORMULA: usize = 8192;

fn scalar_value(value: &serde_json::Value) -> Result<CellValue, String> {
    use serde_json::Value;
    Ok(match value {
        Value::Null => CellValue::Empty,
        Value::Bool(b) => CellValue::Bool(*b),
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.is_finite() => CellValue::Number(f),
            _ => return Err(format!("{n} is not a number a cell can hold")),
        },
        Value::String(s) => {
            if let Some(formula) = s.strip_prefix('=') {
                let formula = formula.trim();
                if formula.is_empty() {
                    return Err("a formula needs something after its `=`".into());
                }
                if formula.chars().count() > MAX_FORMULA {
                    return Err(format!("a formula is at most {MAX_FORMULA} characters"));
                }
                CellValue::Formula(formula.to_string())
            } else if let Some(literal) = s.strip_prefix("'=") {
                CellValue::Text(format!("={literal}"))
            } else {
                CellValue::Text(s.clone())
            }
        }
        _ => return Err("a cell is text, a number, true/false, null or an object".into()),
    })
}

/// The name a number format code goes by in a tool call, else the code.
fn format_name(code: &str) -> &str {
    NAMED_FORMATS.iter().find(|(_, c)| *c == code).map_or(code, |(name, _)| name)
}

/// One cell as `read_for_editing` shows it, so it can be given back the same
/// way: `"Rent"`, `1200`, `TRUE`, `2026-12-14`, `=SUM(B2:B4)`, then `{percent,
/// bold}` for what the cell is drawn with. `None` for an empty cell.
pub fn render_cell(cell: &Cell, shown: usize) -> Option<String> {
    let mut out = match &cell.value {
        CellValue::Empty => {
            if cell.is_empty() {
                return None;
            }
            String::from("(empty)")
        }
        CellValue::Text(t) => {
            let cut: String = t.chars().take(shown).collect();
            let mut json = serde_json::to_string(&cut).unwrap_or_default();
            if cut.len() < t.len() {
                json.push_str("...");
            }
            json
        }
        CellValue::Number(n) => n.to_string(),
        CellValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        CellValue::Date(d) => d.to_string(),
        CellValue::DateTime(d) => d.strftime("%Y-%m-%dT%H:%M:%S").to_string(),
        CellValue::Formula(f) => format!("={f}"),
    };
    let mut marks = Vec::new();
    if let Some(code) = &cell.format {
        marks.push(format_name(code).to_string());
    }
    if cell.bold {
        marks.push("bold".to_string());
    }
    if !marks.is_empty() {
        out.push_str(&format!(" {{{}}}", marks.join(", ")));
    }
    Some(out)
}

/// A row as `read_for_editing` shows it -- `5: A5="Rent" | B5=1200 |
/// C5==SUM(B2:B4)` -- or `None` when it holds nothing.
pub fn render_row(index: usize, row: &[Cell], shown: usize) -> Option<String> {
    let cells: Vec<String> = row
        .iter()
        .enumerate()
        .filter_map(|(c, cell)| {
            render_cell(cell, shown).map(|text| format!("{}={}", cell_ref(index, c), text))
        })
        .collect();
    (!cells.is_empty()).then(|| format!("{}: {}", index + 1, cells.join(" | ")))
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
    fn picture_keys_are_found_once_in_order() {
        let md = "![a](files:1)\n\n```\n![x](files:9)\n```\n![b](picture:2 \"t\") [l](files:3) ![c](files:1)";
        let doc = Source::Text(TextDoc {
            title: String::new(),
            body: TextBody::Markdown(md.into()),
            paper: Paper::A4,
        });
        assert_eq!(picture_keys(&doc), vec!["files:1", "picture:2"]);
        let page = Source::Text(TextDoc {
            title: String::new(),
            body: TextBody::Html(
                "<img SRC = 'files:7'><script src=\"x.js\"><img data-src=\"files:8\">".into(),
            ),
            paper: Paper::A4,
        });
        assert_eq!(picture_keys(&page), vec!["files:7"]);
        let deck = Source::Slides(Deck {
            slides: vec![Slide {
                picture: Some("files:4".into()),
                body: "![z](files:5)".into(),
                ..Slide::default()
            }],
            ..Deck::default()
        });
        assert_eq!(picture_keys(&deck), vec!["files:4", "files:5"]);
    }

    #[test]
    fn cells_read_from_a_call_and_show_as_they_are_given() {
        use serde_json::json;
        let c = |v| Cell::from_json(&v).unwrap();
        assert_eq!(c(json!("=SUM(B2:B4)")).value, CellValue::Formula("SUM(B2:B4)".into()));
        assert_eq!(c(json!("'=1+1")).value, CellValue::Text("=1+1".into()));
        assert_eq!(c(json!(null)).value, CellValue::Empty);
        let rent = c(json!({"value": 0.5, "format": "percent", "bold": true}));
        assert_eq!(rent.format.as_deref(), Some("0%"));
        assert_eq!(render_cell(&rent, 50).unwrap(), "0.5 {percent, bold}");
        assert_eq!(
            c(json!({"datetime": "2026-12-14T09:30"})).value,
            CellValue::DateTime(jiff::civil::date(2026, 12, 14).at(9, 30, 0, 0))
        );
        assert!(Cell::from_json(&json!("=")).is_err());
        assert!(Cell::from_json(&json!({"date": "tomorrow"})).is_err());
        assert!(Cell::from_json(&json!([1])).is_err());
        let row = vec![c(json!("Rent")), c(json!(1200)), Cell::default(), c(json!("=A1"))];
        assert_eq!(render_row(4, &row, 50).unwrap(), "5: A5=\"Rent\" | B5=1200 | D5==A1");
        assert!(render_row(0, &[Cell::default()], 50).is_none());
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
