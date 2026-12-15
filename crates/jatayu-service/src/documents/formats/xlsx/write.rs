//! Writing a [`Workbook`] as an Excel file (`.xlsx`).
//!
//! The file is built to open in Excel without its "repair" prompt and in
//! LibreOffice: every part is named in `[Content_Types].xml`, the style
//! sheet has the cell format 0, the two fills and the border every reader
//! expects, rows and the cells in them are in order, and every cell says its
//! own address. Text goes in as inline strings (no shared table to keep in
//! step), formulas carry no worked-out value and the workbook asks to be
//! calculated when it opens, so the person sees the answers at once.
//!
//! What a cell shows is its own number format, else its column's, else (for
//! a date or a date and time) the plain `yyyy-mm-dd` / `yyyy-mm-dd hh:mm`.
//! A column's width is written as a custom width only when the book gave one;
//! otherwise it is an estimate from the longest value, which the loader
//! knows to read as "no width given". That, and writing every cell and row
//! the book has even when empty, is what lets [`super::load`] give back
//! exactly the book that was written.

use std::collections::HashMap;

use jatayu_core::authoring::{
    CellValue, MAX_COLUMNS, MAX_ROWS, MAX_SHEETS, Sheet, Workbook, cell_ref,
};

use super::days_from_civil;
use crate::documents::formats::WriteError;
use crate::documents::formats::package::{
    Package, esc, ooxml_app_props, ooxml_core_props, ooxml_root_rels,
};

pub(super) const NS_MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const NS_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const REL_BASE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

pub(super) const DEFAULT_DATE: &str = "yyyy-mm-dd";
pub(super) const DEFAULT_DATETIME: &str = "yyyy-mm-dd hh:mm";

/// Custom number formats are numbered from here, as Excel does.
const FIRST_CUSTOM: u32 = 164;
const WIDTH_MIN: f64 = 8.0;
const WIDTH_MAX: f64 = 60.0;

/// The codes with a built-in number and the number.
const BUILT_IN: &[(u32, &str)] = &[
    (1, "0"),
    (2, "0.00"),
    (3, "#,##0"),
    (4, "#,##0.00"),
    (9, "0%"),
    (10, "0.00%"),
    (11, "0.00E+00"),
    (12, "# ?/?"),
    (13, "# ??/??"),
    (14, "m/d/yyyy"),
    (15, "d-mmm-yy"),
    (16, "d-mmm"),
    (17, "mmm-yy"),
    (18, "h:mm AM/PM"),
    (19, "h:mm:ss AM/PM"),
    (20, "h:mm"),
    (21, "h:mm:ss"),
    (22, "m/d/yyyy h:mm"),
    (37, "#,##0 ;(#,##0)"),
    (38, "#,##0 ;[Red](#,##0)"),
    (39, "#,##0.00;(#,##0.00)"),
    (40, "#,##0.00;[Red](#,##0.00)"),
    (45, "mm:ss"),
    (46, "[h]:mm:ss"),
    (47, "mmss.0"),
    (48, "##0.0E+0"),
    (49, "@"),
];

/// The code of a built-in number format id.
pub(super) fn built_in_code(id: u32) -> Option<&'static str> {
    BUILT_IN.iter().find(|(n, _)| *n == id).map(|(_, code)| *code)
}

/// What a cell's value is for deciding its format.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Date,
    DateTime,
    Other,
}

/// The number format a cell has without one of its own: its column's, or for
/// a date or date and time the plain default when the column's is no fit.
pub(super) fn inherited(kind: Kind, column: Option<&str>) -> Option<String> {
    match kind {
        Kind::Other => column.map(str::to_string),
        Kind::Date => Some(
            column
                .filter(|c| super::is_date_format(c) && !has_time(c))
                .unwrap_or(DEFAULT_DATE)
                .to_string(),
        ),
        Kind::DateTime => Some(
            column
                .filter(|c| super::is_date_format(c) && has_time(c))
                .unwrap_or(DEFAULT_DATETIME)
                .to_string(),
        ),
    }
}

/// Whether a date format code shows hours or seconds, outside quotes and
/// brackets (which hold colours and locales).
pub(super) fn has_time(code: &str) -> bool {
    let mut chars = code.chars();
    let (mut quoted, mut bracket) = (false, false);
    while let Some(ch) = chars.next() {
        if quoted {
            quoted = ch != '"';
        } else if bracket {
            bracket = ch != ']';
            if ch == 'h' || ch == 'H' {
                return true;
            }
        } else {
            match ch {
                '"' => quoted = true,
                '[' => bracket = true,
                '\\' | '_' | '*' => {
                    chars.next();
                }
                'h' | 'H' | 's' | 'S' => return true,
                _ => {}
            }
        }
    }
    false
}

/// The day number Excel gives a date (1900 system), or `None` for one before
/// 1 January 1900. Excel believes 1900 had a 29 February, so every day before
/// March is one fewer than counting from 1899-12-30 says.
pub(super) fn date_serial(year: i16, month: i8, day: i8) -> Option<f64> {
    let days = days_from_civil(i64::from(year), i64::from(month), i64::from(day))
        - days_from_civil(1899, 12, 30);
    let serial = if days < 61 { days - 1 } else { days };
    (serial >= 1).then_some(serial as f64)
}

/// `book` as an Excel workbook.
pub fn write(book: &Workbook) -> Result<Vec<u8>, WriteError> {
    if book.sheets.len() > MAX_SHEETS {
        return Err(WriteError(format!("A workbook may have at most {MAX_SHEETS} sheets.")));
    }
    let blank = [Sheet::default()];
    let sheets: &[Sheet] = if book.sheets.is_empty() { &blank } else { &book.sheets };
    let names = sheet_names(sheets);
    let mut styles = Styles::new();
    let mut parts = Vec::new();
    for (at, sheet) in sheets.iter().enumerate() {
        parts.push(sheet_xml(sheet, at == 0, &mut styles)?);
    }

    let mut package = Package::new();
    let mut types = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>",
    );
    for n in 1..=parts.len() {
        types.push_str(&format!(
            "<Override PartName=\"/xl/worksheets/sheet{n}.xml\" \
             ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
        ));
    }
    types.push_str(
        "<Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>\
         <Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
         <Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>\
         </Types>",
    );
    package.deflated("[Content_Types].xml", types.as_bytes())?;
    package.deflated("_rels/.rels", ooxml_root_rels("xl/workbook.xml").as_bytes())?;
    package.deflated("docProps/core.xml", ooxml_core_props(&names[0]).as_bytes())?;
    package.deflated("docProps/app.xml", ooxml_app_props().as_bytes())?;

    let mut workbook = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <workbook xmlns=\"{NS_MAIN}\" xmlns:r=\"{NS_REL}\"><workbookPr/>\
         <bookViews><workbookView/></bookViews><sheets>"
    );
    let mut rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );
    for (at, name) in names.iter().enumerate() {
        let n = at + 1;
        workbook
            .push_str(&format!("<sheet name=\"{}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>", esc(name)));
        rels.push_str(&format!(
            "<Relationship Id=\"rId{n}\" Type=\"{REL_BASE}/worksheet\" Target=\"worksheets/sheet{n}.xml\"/>"
        ));
    }
    workbook.push_str("</sheets><calcPr calcId=\"191029\" fullCalcOnLoad=\"1\"/></workbook>");
    rels.push_str(&format!(
        "<Relationship Id=\"rId{}\" Type=\"{REL_BASE}/styles\" Target=\"styles.xml\"/></Relationships>",
        names.len() + 1
    ));
    package.deflated("xl/workbook.xml", workbook.as_bytes())?;
    package.deflated("xl/_rels/workbook.xml.rels", rels.as_bytes())?;
    package.deflated("xl/styles.xml", styles.xml().as_bytes())?;
    for (at, part) in parts.iter().enumerate() {
        package.deflated(&format!("xl/worksheets/sheet{}.xml", at + 1), part.as_bytes())?;
    }
    package.finish()
}

/// Sheet names Excel accepts: 1 to 31 characters, none of `[]:*?/\`, no
/// apostrophe at either end, never empty, no two alike whatever the case.
fn sheet_names(sheets: &[Sheet]) -> Vec<String> {
    let mut taken: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for (at, sheet) in sheets.iter().enumerate() {
        let cleaned: String =
            sheet.name.chars().filter(|c| !"[]:*?/\\".contains(*c) && !c.is_control()).collect();
        let mut base = cleaned.trim().trim_matches('\'').trim().to_string();
        if base.is_empty() {
            base = format!("Sheet{}", at + 1);
        }
        let mut n = 1;
        let name = loop {
            let suffix = if n == 1 { String::new() } else { format!(" ({n})") };
            let room = 31 - suffix.encode_utf16().count();
            let mut kept = String::new();
            let mut units = 0;
            for c in base.chars() {
                units += c.len_utf16();
                if units > room {
                    break;
                }
                kept.push(c);
            }
            let name = format!("{kept}{suffix}");
            if !taken.contains(&name.to_lowercase()) {
                break name;
            }
            n += 1;
        };
        taken.push(name.to_lowercase());
        out.push(name);
    }
    out
}

/// The cell formats in use: each pair of font and number format gets one
/// `cellXfs` entry, number 0 being the plain one.
struct Styles {
    xfs: Vec<(bool, u32)>,
    index: HashMap<(bool, u32), usize>,
    codes: Vec<(u32, String)>,
    ids: HashMap<String, u32>,
}

impl Styles {
    fn new() -> Self {
        let mut styles =
            Self { xfs: Vec::new(), index: HashMap::new(), codes: Vec::new(), ids: HashMap::new() };
        styles.xfs.push((false, 0));
        styles.index.insert((false, 0), 0);
        styles
    }

    fn number_format(&mut self, code: Option<&str>) -> u32 {
        let Some(code) = code.map(str::trim).filter(|c| !c.is_empty()) else { return 0 };
        if code.eq_ignore_ascii_case("general") {
            return 0;
        }
        if let Some((id, _)) = BUILT_IN.iter().find(|(_, c)| *c == code) {
            return *id;
        }
        if let Some(id) = self.ids.get(code) {
            return *id;
        }
        let id = FIRST_CUSTOM + self.codes.len() as u32;
        self.codes.push((id, code.to_string()));
        self.ids.insert(code.to_string(), id);
        id
    }

    fn xf(&mut self, bold: bool, code: Option<&str>) -> usize {
        let key = (bold, self.number_format(code));
        if let Some(at) = self.index.get(&key) {
            return *at;
        }
        self.xfs.push(key);
        self.index.insert(key, self.xfs.len() - 1);
        self.xfs.len() - 1
    }

    fn xml(&self) -> String {
        let mut out = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
             <styleSheet xmlns=\"{NS_MAIN}\">"
        );
        if !self.codes.is_empty() {
            out.push_str(&format!("<numFmts count=\"{}\">", self.codes.len()));
            for (id, code) in &self.codes {
                out.push_str(&format!("<numFmt numFmtId=\"{id}\" formatCode=\"{}\"/>", esc(code)));
            }
            out.push_str("</numFmts>");
        }
        out.push_str(
            "<fonts count=\"2\">\
             <font><sz val=\"11\"/><name val=\"Calibri\"/><family val=\"2\"/></font>\
             <font><b/><sz val=\"11\"/><name val=\"Calibri\"/><family val=\"2\"/></font></fonts>\
             <fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill>\
             <fill><patternFill patternType=\"gray125\"/></fill></fills>\
             <borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders>\
             <cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>",
        );
        out.push_str(&format!("<cellXfs count=\"{}\">", self.xfs.len()));
        for (bold, id) in &self.xfs {
            out.push_str(&format!(
                "<xf numFmtId=\"{id}\" fontId=\"{}\" fillId=\"0\" borderId=\"0\" xfId=\"0\"",
                u8::from(*bold)
            ));
            if *id != 0 {
                out.push_str(" applyNumberFormat=\"1\"");
            }
            if *bold {
                out.push_str(" applyFont=\"1\"");
            }
            out.push_str("/>");
        }
        out.push_str(
            "</cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>\
             </styleSheet>",
        );
        out
    }
}

/// What goes into a cell's element.
enum Put {
    Empty,
    Text(String),
    Number(f64),
    Bool(bool),
    Formula(String),
}

/// A value as it is written, and the kind that decides its default format.
fn put(value: &CellValue) -> (Put, Kind) {
    match value {
        CellValue::Empty => (Put::Empty, Kind::Other),
        CellValue::Text(text) => (Put::Text(text.clone()), Kind::Other),
        CellValue::Number(n) if n.is_finite() => (Put::Number(*n), Kind::Other),
        CellValue::Number(_) => (Put::Empty, Kind::Other),
        CellValue::Bool(b) => (Put::Bool(*b), Kind::Other),
        CellValue::Date(d) => match date_serial(d.year(), d.month(), d.day()) {
            Some(serial) => (Put::Number(serial), Kind::Date),
            // Before 1900 a spreadsheet has no number for it: keep the words.
            None => (Put::Text(d.to_string()), Kind::Other),
        },
        CellValue::DateTime(dt) => match date_serial(dt.year(), dt.month(), dt.day()) {
            Some(serial) => {
                let seconds = i64::from(dt.hour()) * 3600
                    + i64::from(dt.minute()) * 60
                    + i64::from(dt.second());
                (Put::Number(serial + seconds as f64 / 86_400.0), Kind::DateTime)
            }
            None => (Put::Text(dt.to_string()), Kind::Other),
        },
        CellValue::Formula(f) => {
            (Put::Formula(f.strip_prefix('=').unwrap_or(f).to_string()), Kind::Other)
        }
    }
}

/// How wide a value shows, for estimating a column's width.
fn shown_width(value: &CellValue) -> usize {
    match value {
        CellValue::Empty => 0,
        CellValue::Text(t) => t.lines().map(|l| l.chars().count()).max().unwrap_or(0),
        CellValue::Number(n) => n.to_string().len(),
        CellValue::Bool(_) => 5,
        CellValue::Date(_) => 10,
        CellValue::DateTime(_) => 16,
        CellValue::Formula(_) => 10,
    }
}

fn sheet_xml(sheet: &Sheet, first: bool, styles: &mut Styles) -> Result<String, WriteError> {
    if sheet.rows.len() > MAX_ROWS || sheet.columns.len() > MAX_COLUMNS {
        return Err(WriteError(format!(
            "A sheet may have at most {MAX_ROWS} rows and {MAX_COLUMNS} columns."
        )));
    }
    let used = sheet.rows.iter().map(Vec::len).max().unwrap_or(0).max(sheet.columns.len());
    if used > MAX_COLUMNS {
        return Err(WriteError(format!("A sheet may have at most {MAX_COLUMNS} columns.")));
    }
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <worksheet xmlns=\"{NS_MAIN}\" xmlns:r=\"{NS_REL}\"><sheetViews><sheetView{} workbookViewId=\"0\"",
        if first { " tabSelected=\"1\"" } else { "" }
    );
    if sheet.header {
        out.push_str(
            "><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/>\
             <selection pane=\"bottomLeft\" activeCell=\"A2\" sqref=\"A2\"/></sheetView>",
        );
    } else {
        out.push_str("/>");
    }
    out.push_str("</sheetViews><sheetFormatPr defaultRowHeight=\"15\"/>");

    if used > 0 {
        out.push_str("<cols>");
        for at in 0..used {
            let column = sheet.columns.get(at);
            let given = column.and_then(|c| c.width).filter(|w| w.is_finite() && *w > 0.0);
            let n = at + 1;
            out.push_str(&format!("<col min=\"{n}\" max=\"{n}\""));
            match given {
                Some(w) => out.push_str(&format!(" width=\"{}\" customWidth=\"1\"", w.min(255.0))),
                None => {
                    let longest = sheet
                        .rows
                        .iter()
                        .filter_map(|row| row.get(at))
                        .map(|cell| shown_width(&cell.value) + usize::from(cell.bold))
                        .max()
                        .unwrap_or(0);
                    let w = (longest as f64 + 2.0).clamp(WIDTH_MIN, WIDTH_MAX);
                    out.push_str(&format!(" width=\"{w}\""));
                }
            }
            if let Some(code) = column.and_then(|c| c.format.as_deref()) {
                let style = styles.xf(false, Some(code));
                if style != 0 {
                    out.push_str(&format!(" style=\"{style}\""));
                }
            }
            // Past the columns the book declares, the width is only a guess.
            if at >= sheet.columns.len() {
                out.push_str(" bestFit=\"1\"");
            }
            out.push_str("/>");
        }
        out.push_str("</cols>");
    }

    out.push_str("<sheetData>");
    for (r, row) in sheet.rows.iter().enumerate() {
        if row.is_empty() {
            out.push_str(&format!("<row r=\"{}\"/>", r + 1));
            continue;
        }
        out.push_str(&format!("<row r=\"{}\">", r + 1));
        for (c, cell) in row.iter().enumerate() {
            let (content, kind) = put(&cell.value);
            let column = sheet.columns.get(c).and_then(|k| k.format.as_deref());
            let code = match &cell.format {
                Some(code) => Some(code.clone()),
                None => inherited(kind, column),
            };
            let bold = cell.bold || (sheet.header && r == 0);
            let style = styles.xf(bold, code.as_deref());
            let at = cell_ref(r, c);
            let s = if style == 0 { String::new() } else { format!(" s=\"{style}\"") };
            match content {
                Put::Empty => out.push_str(&format!("<c r=\"{at}\"{s}/>")),
                Put::Text(text) => out.push_str(&format!(
                    "<c r=\"{at}\"{s} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                    esc(&text).replace('\r', "&#13;")
                )),
                Put::Number(n) => out.push_str(&format!("<c r=\"{at}\"{s}><v>{n}</v></c>")),
                Put::Bool(b) => {
                    out.push_str(&format!("<c r=\"{at}\"{s} t=\"b\"><v>{}</v></c>", u8::from(b)))
                }
                Put::Formula(f) => out.push_str(&format!("<c r=\"{at}\"{s}><f>{}</f></c>", esc(&f))),
            }
        }
        out.push_str("</row>");
    }
    out.push_str("</sheetData></worksheet>");
    Ok(out)
}

#[cfg(test)]
pub(super) mod tests {
    use jatayu_core::authoring::{Cell, Column};
    use jiff::civil::{date, datetime};

    use super::super::super::zipped::{Archive, dom};
    use super::*;

    pub(in super::super) fn sample() -> Workbook {
        let header = |text: &str| Cell::new(CellValue::Text(text.into()));
        Workbook {
            sheets: vec![
                Sheet {
                    name: "Budget".into(),
                    columns: vec![
                        Column { width: Some(24.0), format: None },
                        Column { width: None, format: Some("#,##0.00".into()) },
                        Column::default(),
                    ],
                    rows: vec![
                        vec![header("Item"), header("Cost"), header("When")],
                        vec![
                            Cell::new(CellValue::Text("Rent & <rates>".into())),
                            Cell::new(CellValue::Number(1200.5)),
                            Cell::new(CellValue::Date(date(2026, 12, 14))),
                        ],
                        vec![
                            Cell { value: CellValue::Bool(true), format: None, bold: true },
                            Cell {
                                value: CellValue::Number(0.25),
                                format: Some("0%".into()),
                                bold: false,
                            },
                            Cell::new(CellValue::DateTime(datetime(2026, 12, 14, 9, 30, 15, 0))),
                        ],
                        vec![
                            Cell::new(CellValue::Text("Total".into())),
                            Cell::new(CellValue::Formula("SUM(B2:B3)".into())),
                            Cell::new(CellValue::Empty),
                            Cell::default(),
                        ],
                        vec![],
                        vec![Cell::new(CellValue::Text("  spaced\nlines  ".into()))],
                    ],
                    header: true,
                },
                Sheet { name: "Second".into(), ..Sheet::default() },
            ],
        }
    }

    #[test]
    fn the_file_has_every_part_and_the_reader_reads_the_words_back() {
        let bytes = write(&sample()).unwrap();
        let mut zip = Archive::open(&bytes, "x").unwrap();
        for part in [
            "[Content_Types].xml",
            "_rels/.rels",
            "docProps/core.xml",
            "docProps/app.xml",
            "xl/workbook.xml",
            "xl/_rels/workbook.xml.rels",
            "xl/styles.xml",
            "xl/worksheets/sheet1.xml",
            "xl/worksheets/sheet2.xml",
        ] {
            let text = zip.xml(part).unwrap().unwrap_or_else(|| panic!("{part} missing"));
            dom(&text).unwrap_or_else(|_| panic!("{part} is not well-formed"));
        }
        let types = zip.xml("[Content_Types].xml").unwrap().unwrap();
        assert!(types.contains("/xl/worksheets/sheet2.xml") && types.contains("/xl/styles.xml"));
        let book = zip.xml("xl/workbook.xml").unwrap().unwrap();
        assert!(book.contains("fullCalcOnLoad=\"1\""));

        let doc = super::super::parse(&bytes).unwrap();
        let shown: Vec<&str> = doc.blocks.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(shown[0], "Budget");
        assert_eq!(shown[1], "Item | Cost | When");
        assert_eq!(shown[2], "Rent & <rates> | 1200.5 | 2026-12-14");
        assert_eq!(shown[3], "TRUE | 0.25 | 2026-12-14 09:30");
        // A formula nobody has worked out yet shows as itself.
        assert_eq!(shown[4], "Total | =SUM(B2:B3)");
    }

    #[test]
    fn styles_cells_and_columns_are_what_excel_needs() {
        let bytes = write(&sample()).unwrap();
        let mut zip = Archive::open(&bytes, "x").unwrap();
        let styles = zip.xml("xl/styles.xml").unwrap().unwrap();
        let doc = dom(&styles).unwrap();
        let count = |tag: &str| {
            let node = doc.descendants().find(|n| is_named_test(n, tag)).unwrap();
            let declared: usize = node.attribute("count").unwrap().parse().unwrap();
            assert_eq!(declared, node.children().filter(|c| c.is_element()).count(), "{tag}");
            declared
        };
        assert!(count("cellXfs") >= 2);
        assert_eq!(count("fills"), 2);
        assert_eq!(count("fonts"), 2);
        assert_eq!(count("numFmts"), 2);
        let sheet = zip.xml("xl/worksheets/sheet1.xml").unwrap().unwrap();
        assert!(sheet.contains("state=\"frozen\""));
        assert!(sheet.contains("<col min=\"1\" max=\"1\" width=\"24\" customWidth=\"1\"/>"));
        assert!(sheet.contains("<c r=\"B4\" s=\""));
        assert!(sheet.contains("<f>SUM(B2:B3)</f>"));
        assert!(sheet.contains("<row r=\"5\"/>"));
        assert!(sheet.contains("xml:space=\"preserve\">  spaced\nlines  </t>"));
        // Cells within a row come in column order.
        let first = sheet.find("r=\"A2\"").unwrap();
        assert!(first < sheet.find("r=\"B2\"").unwrap());
        assert!(sheet.find("r=\"B2\"").unwrap() < sheet.find("r=\"C2\"").unwrap());
    }

    fn is_named_test(n: &roxmltree::Node<'_, '_>, name: &str) -> bool {
        n.is_element() && n.tag_name().name() == name
    }

    #[test]
    fn sheet_names_are_made_valid_and_unique() {
        let named = |name: &str| Sheet { name: name.into(), ..Sheet::default() };
        let names = sheet_names(&[
            named("A/B:C"),
            named(""),
            named("a/b:c"),
            named(&"x".repeat(40)),
            named("'quoted'"),
        ]);
        assert_eq!(names[0], "ABC");
        assert_eq!(names[1], "Sheet2");
        assert_eq!(names[2], "abc (2)");
        assert_eq!(names[3].len(), 31);
        assert_eq!(names[4], "quoted");
    }

    #[test]
    fn dates_are_serial_numbers_of_the_1900_system() {
        assert_eq!(date_serial(2024, 3, 5), Some(45356.0));
        assert_eq!(date_serial(1900, 3, 1), Some(61.0));
        assert_eq!(date_serial(1900, 2, 28), Some(59.0));
        assert_eq!(date_serial(1900, 1, 1), Some(1.0));
        assert_eq!(date_serial(1899, 12, 31), None);
    }

    #[test]
    fn an_empty_workbook_is_still_one_sheet() {
        let bytes = write(&Workbook::default()).unwrap();
        assert!(super::super::parse(&bytes).is_ok());
    }
}
