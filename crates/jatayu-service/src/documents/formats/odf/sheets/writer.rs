//! A [`Workbook`] as the parts of an OpenDocument spreadsheet: `content.xml`
//! (the sheets and every automatic style), `styles.xml`, `settings.xml` (the
//! frozen header row) and the package around them.
//!
//! What the person sees matters as much as what is stored. A column that was
//! given no width is sized to what it holds (marked as an estimate, so
//! reading the file back does not mistake it for a choice); the header row
//! is bold and stays in view; numbers, percentages, currencies, dates and
//! times are shown in the format they were given, or the column's, or, for a
//! date, a plain `yyyy-mm-dd`. A formula is written with no value, which
//! makes a spreadsheet program work it out when the file is opened.

use jatayu_core::authoring::{
    Cell, CellValue, Column, MAX_COLUMNS, MAX_ROWS, MAX_SHEETS, Sheet, Workbook, format_code,
};

use super::codes::{self, Lit, Pattern};
use crate::documents::formats::WriteError;
use crate::documents::formats::odf::formula;
use crate::documents::formats::package::{self, esc};

const MIME: &str = "application/vnd.oasis.opendocument.spreadsheet";

const NAMESPACES: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
     xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" \
     xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
     xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" \
     xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" \
     xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\" \
     xmlns:of=\"urn:oasis:names:tc:opendocument:xmlns:of:1.2\"";

/// What a date and a date-and-time are shown as when nothing else is asked.
const DATE_CODE: &str = "yyyy-mm-dd";
const DATETIME_CODE: &str = "yyyy-mm-dd hh:mm";

/// The widest and narrowest a column is sized to its content, in characters.
const AUTO_MIN: f64 = 8.0;
const AUTO_MAX: f64 = 60.0;

pub fn write(book: &Workbook) -> Result<Vec<u8>, WriteError> {
    if book.sheets.len() > MAX_SHEETS {
        return Err(WriteError(format!("A workbook can have at most {MAX_SHEETS} sheets.")));
    }
    for sheet in &book.sheets {
        let widest = sheet.rows.iter().map(Vec::len).max().unwrap_or(0).max(sheet.columns.len());
        if sheet.rows.len() > MAX_ROWS || widest > MAX_COLUMNS {
            return Err(WriteError(format!(
                "Sheet \"{}\" is too big: at most {MAX_ROWS} rows and {MAX_COLUMNS} columns.",
                sheet.name
            )));
        }
    }
    let names = sheet_names(book);
    let mut styles = Styles::default();
    let mut tables = String::new();
    for (sheet, name) in book.sheets.iter().zip(&names) {
        table(sheet, name, &mut styles, &mut tables);
    }
    if book.sheets.is_empty() {
        tables.push_str("<table:table table:name=\"Sheet1\"><table:table-column/><table:table-row><table:table-cell/></table:table-row></table:table>");
    }
    let content = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <office:document-content {NAMESPACES} office:version=\"1.3\">\
         <office:scripts/><office:font-face-decls/>\
         <office:automatic-styles>{}</office:automatic-styles>\
         <office:body><office:spreadsheet>{tables}</office:spreadsheet></office:body>\
         </office:document-content>",
        styles.xml()
    );
    let styles_part = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <office:document-styles {NAMESPACES} office:version=\"1.3\">\
         <office:font-face-decls/>\
         <office:styles><style:style style:name=\"Default\" style:family=\"table-cell\"/>\
         </office:styles><office:automatic-styles/><office:master-styles/>\
         </office:document-styles>"
    );
    let mut zip = package::odf_package(MIME)?;
    let manifest =
        package::odf_manifest(MIME, &[("settings.xml".to_string(), "text/xml".to_string())]);
    zip.deflated("META-INF/manifest.xml", manifest.as_bytes())?;
    zip.deflated("meta.xml", package::odf_meta("").as_bytes())?;
    zip.deflated("styles.xml", styles_part.as_bytes())?;
    zip.deflated("settings.xml", settings(book, &names).as_bytes())?;
    zip.deflated("content.xml", content.as_bytes())?;
    zip.finish()
}

/// The sheets' names as a spreadsheet program accepts them: at most 31
/// characters, none of `[]:*?/\`, no apostrophe at either end, never empty,
/// and no two alike whatever their case.
fn sheet_names(book: &Workbook) -> Vec<String> {
    let mut used: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for (at, sheet) in book.sheets.iter().enumerate() {
        let cleaned: String = sheet
            .name
            .chars()
            .map(|c| if "[]:*?/\\".contains(c) || c.is_control() { ' ' } else { c })
            .collect();
        let mut base: String = cleaned.trim().trim_matches('\'').trim().chars().take(31).collect();
        if base.is_empty() {
            base = format!("Sheet{}", at + 1);
        }
        let mut name = base.clone();
        let mut n = 2;
        while used.contains(&name.to_lowercase()) {
            let tail = format!(" {n}");
            let keep: String = base.chars().take(31 - tail.chars().count()).collect();
            name = format!("{}{tail}", keep.trim_end());
            n += 1;
        }
        used.push(name.to_lowercase());
        out.push(name);
    }
    out
}

/// `settings.xml`: for each sheet with a header, its first row frozen, as
/// LibreOffice writes a frozen row (`VerticalSplitMode` 2, one row).
fn settings(book: &Workbook, names: &[String]) -> String {
    let mut tables = String::new();
    for (sheet, name) in book.sheets.iter().zip(names) {
        let freeze = sheet.header;
        let (mode, position) = if freeze { (2, 1) } else { (0, 0) };
        tables.push_str(&format!(
            "<config:config-item-map-entry config:name=\"{}\">\
             <config:config-item config:name=\"HorizontalSplitMode\" config:type=\"short\">0</config:config-item>\
             <config:config-item config:name=\"VerticalSplitMode\" config:type=\"short\">{mode}</config:config-item>\
             <config:config-item config:name=\"HorizontalSplitPosition\" config:type=\"int\">0</config:config-item>\
             <config:config-item config:name=\"VerticalSplitPosition\" config:type=\"int\">{position}</config:config-item>\
             <config:config-item config:name=\"ActiveSplitRange\" config:type=\"short\">{}</config:config-item>\
             <config:config-item config:name=\"PositionLeft\" config:type=\"int\">0</config:config-item>\
             <config:config-item config:name=\"PositionRight\" config:type=\"int\">0</config:config-item>\
             <config:config-item config:name=\"PositionTop\" config:type=\"int\">0</config:config-item>\
             <config:config-item config:name=\"PositionBottom\" config:type=\"int\">{position}</config:config-item>\
             </config:config-item-map-entry>",
            esc(name),
            if freeze { 2 } else { 0 }
        ));
    }
    let active = names.first().map(|n| esc(n)).unwrap_or_default();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <office:document-settings \
         xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
         xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\" \
         office:version=\"1.3\"><office:settings>\
         <config:config-item-set config:name=\"ooo:view-settings\">\
         <config:config-item-map-indexed config:name=\"Views\">\
         <config:config-item-map-entry>\
         <config:config-item config:name=\"ViewId\" config:type=\"string\">view1</config:config-item>\
         <config:config-item-map-named config:name=\"Tables\">{tables}</config:config-item-map-named>\
         <config:config-item config:name=\"ActiveTable\" config:type=\"string\">{active}</config:config-item>\
         </config:config-item-map-entry></config:config-item-map-indexed>\
         </config:config-item-set></office:settings></office:document-settings>"
    )
}

// ---- styles -----------------------------------------------------------------

/// The automatic styles a workbook needs, made as cells ask for them.
#[derive(Default)]
struct Styles {
    /// A number style per code: the code, its name, its XML.
    data: Vec<(String, String, String)>,
    /// A cell style per (code, bold): its name.
    cells: Vec<((Option<String>, bool), String)>,
    /// A column style per (width in characters, estimated): its name.
    columns: Vec<((u64, bool), String)>,
}

impl Styles {
    fn data_name(&mut self, code: &str, pattern: &Pattern) -> String {
        if let Some((_, name, _)) = self.data.iter().find(|(c, _, _)| c == code) {
            return name.clone();
        }
        let name = format!("N{}", self.data.len() + 1);
        self.data.push((code.to_string(), name.clone(), codes::style_xml(&name, pattern)));
        name
    }

    /// The cell style for `code` (already canonical) and boldness; `None`
    /// when neither asks for anything.
    fn cell(&mut self, code: Option<&str>, bold: bool) -> Option<String> {
        if code.is_none() && !bold {
            return None;
        }
        let key = (code.map(str::to_string), bold);
        if let Some((_, name)) = self.cells.iter().find(|(k, _)| *k == key) {
            return Some(name.clone());
        }
        let name = format!("ce{}", self.cells.len() + 1);
        if let Some(code) = code
            && let Some(pattern) = codes::parse(code)
        {
            self.data_name(code, &pattern);
        }
        self.cells.push((key, name.clone()));
        Some(name)
    }

    fn column(&mut self, width: f64, estimated: bool) -> String {
        let key = (width.to_bits(), estimated);
        if let Some((_, name)) = self.columns.iter().find(|(k, _)| *k == key) {
            return name.clone();
        }
        let name = format!("co{}", self.columns.len() + 1);
        self.columns.push((key, name.clone()));
        name
    }

    fn xml(&self) -> String {
        let mut out = String::new();
        for (_, _, xml) in &self.data {
            out.push_str(xml);
        }
        for ((width, estimated), name) in &self.columns {
            out.push_str(&format!(
                "<style:style style:name=\"{name}\" style:family=\"table-column\">\
                 <style:table-column-properties fo:break-before=\"auto\" \
                 style:column-width=\"{:.5}in\" style:use-optimal-column-width=\"{estimated}\"/>\
                 </style:style>",
                inches(f64::from_bits(*width))
            ));
        }
        for ((code, bold), name) in &self.cells {
            let data = code
                .as_deref()
                .and_then(|c| self.data.iter().find(|(d, _, _)| d == c))
                .map(|(_, n, _)| format!(" style:data-style-name=\"{n}\""))
                .unwrap_or_default();
            let weight = if *bold {
                "<style:text-properties fo:font-weight=\"bold\" \
                 style:font-weight-asian=\"bold\" style:font-weight-complex=\"bold\"/>"
            } else {
                ""
            };
            out.push_str(&format!(
                "<style:style style:name=\"{name}\" style:family=\"table-cell\" \
                 style:parent-style-name=\"Default\"{data}>{weight}</style:style>"
            ));
        }
        out
    }
}

/// A column's width in characters of the default font as inches: Excel's
/// own arithmetic, seven pixels a character and five of padding, at 96 a
/// inch.
pub fn inches(characters: f64) -> f64 {
    (characters * 7.0 + 5.0) / 96.0
}

// ---- a sheet ----------------------------------------------------------------

fn table(sheet: &Sheet, name: &str, styles: &mut Styles, out: &mut String) {
    let rows: Vec<&[Cell]> = {
        let trimmed: Vec<&[Cell]> = sheet
            .rows
            .iter()
            .map(|row| {
                let used = row.iter().rposition(|c| !c.is_empty()).map_or(0, |p| p + 1);
                &row[..used]
            })
            .collect();
        let keep = trimmed.iter().rposition(|r| !r.is_empty()).map_or(0, |p| p + 1);
        trimmed[..keep].to_vec()
    };
    let columns = rows.iter().map(|r| r.len()).max().unwrap_or(0).max(sheet.columns.len());
    out.push_str(&format!("<table:table table:name=\"{}\">", esc(name)));

    // Columns, those alike in a run.
    let none = Column::default();
    let mut runs: Vec<(Option<String>, Option<String>, usize)> = Vec::new();
    for at in 0..columns.max(1) {
        let column = sheet.columns.get(at).unwrap_or(&none);
        let width = match column.width.filter(|w| w.is_finite() && *w > 0.0) {
            Some(w) => Some(styles.column(w.min(255.0), false)),
            None => estimate(&rows, at, sheet.header).map(|w| styles.column(w, true)),
        };
        let format = column.format.as_deref().and_then(canonical);
        let default = format.and_then(|code| styles.cell(Some(&code), false));
        match runs.last_mut() {
            Some((w, d, n)) if *w == width && *d == default => *n += 1,
            _ => runs.push((width, default, 1)),
        }
    }
    for (width, default, count) in runs {
        out.push_str("<table:table-column");
        if let Some(width) = width {
            out.push_str(&format!(" table:style-name=\"{width}\""));
        }
        if count > 1 {
            out.push_str(&format!(" table:number-columns-repeated=\"{count}\""));
        }
        if let Some(default) = default {
            out.push_str(&format!(" table:default-cell-style-name=\"{default}\""));
        }
        out.push_str("/>");
    }

    // Rows, empty ones in a run.
    let mut empty_rows = 0usize;
    for (at, row) in rows.iter().enumerate() {
        if row.is_empty() {
            empty_rows += 1;
            continue;
        }
        flush_empty_rows(&mut empty_rows, out);
        out.push_str("<table:table-row>");
        let bold_row = sheet.header && at == 0;
        let mut gap = 0usize;
        for (index, cell) in row.iter().enumerate() {
            let column = sheet.columns.get(index).unwrap_or(&none);
            match cell_xml(cell, column, bold_row, styles) {
                Some(xml) => {
                    flush_empty_cells(&mut gap, out);
                    out.push_str(&xml);
                }
                None => gap += 1,
            }
        }
        flush_empty_cells(&mut gap, out);
        out.push_str("</table:table-row>");
    }
    flush_empty_rows(&mut empty_rows, out);
    if rows.is_empty() {
        out.push_str("<table:table-row><table:table-cell/></table:table-row>");
    }
    out.push_str("</table:table>");
}

fn flush_empty_rows(count: &mut usize, out: &mut String) {
    if *count > 0 {
        out.push_str(&format!(
            "<table:table-row table:number-rows-repeated=\"{count}\"><table:table-cell/></table:table-row>"
        ));
        *count = 0;
    }
}

fn flush_empty_cells(count: &mut usize, out: &mut String) {
    match *count {
        0 => {}
        1 => out.push_str("<table:table-cell/>"),
        n => out.push_str(&format!("<table:table-cell table:number-columns-repeated=\"{n}\"/>")),
    }
    *count = 0;
}

/// A code as it is written: Excel's own name for a format made into a code,
/// and `None` for general or for one that is not understood.
fn canonical(given: &str) -> Option<String> {
    let code = format_code(given)?;
    codes::parse(&code).map(|p| codes::print(&p))
}

/// The code a cell is shown in: its own, else its column's, else for a date
/// or a time the plain one.
fn code_of(cell: &Cell, column: &Column) -> Option<String> {
    let chosen = cell.format.as_deref().or(column.format.as_deref());
    match (canonical_opt(chosen), &cell.value) {
        (Some(code), _) => Some(code),
        (None, CellValue::Date(_)) => Some(DATE_CODE.to_string()),
        (None, CellValue::DateTime(_)) => Some(DATETIME_CODE.to_string()),
        (None, _) => None,
    }
}

fn canonical_opt(given: Option<&str>) -> Option<String> {
    given.and_then(canonical)
}

/// The currency code a symbol stands for, where one is known.
fn iso(symbol: &str) -> Option<&'static str> {
    Some(match symbol {
        "$" => "USD",
        "€" => "EUR",
        "£" => "GBP",
        "¥" => "JPY",
        "₹" => "INR",
        _ => return None,
    })
}

/// One cell as XML; `None` for one that is empty and needs nothing said.
fn cell_xml(cell: &Cell, column: &Column, bold_row: bool, styles: &mut Styles) -> Option<String> {
    if matches!(cell.value, CellValue::Empty) && !cell.bold && cell.format.is_none() {
        return None;
    }
    let code = code_of(cell, column);
    let bold = cell.bold || (bold_row && !matches!(cell.value, CellValue::Empty));
    let style = styles.cell(code.as_deref(), bold);
    let pattern = code.as_deref().and_then(codes::parse);
    let style_attr = style.map(|s| format!(" table:style-name=\"{s}\"")).unwrap_or_default();
    Some(match &cell.value {
        CellValue::Empty => format!("<table:table-cell{style_attr}/>"),
        CellValue::Text(text) => format!(
            "<table:table-cell{style_attr} office:value-type=\"string\">{}</table:table-cell>",
            paragraphs(text)
        ),
        CellValue::Number(n) if n.is_finite() => {
            let (kind, extra) = match &pattern {
                Some(Pattern::Number(num)) if num.percent => ("percentage", String::new()),
                Some(Pattern::Number(num)) => {
                    let symbol = num.prefix.iter().chain(&num.suffix).find_map(|l| match l {
                        Lit::Currency(s) => Some(s.as_str()),
                        Lit::Text(_) => None,
                    });
                    match symbol.and_then(iso) {
                        Some(code) => ("currency", format!(" office:currency=\"{code}\"")),
                        None => ("float", String::new()),
                    }
                }
                _ => ("float", String::new()),
            };
            format!(
                "<table:table-cell{style_attr} office:value-type=\"{kind}\" \
                 office:value=\"{n}\"{extra}><text:p>{n}</text:p></table:table-cell>"
            )
        }
        CellValue::Number(_) => format!("<table:table-cell{style_attr}/>"),
        CellValue::Bool(b) => format!(
            "<table:table-cell{style_attr} office:value-type=\"boolean\" \
             office:boolean-value=\"{b}\"><text:p>{}</text:p></table:table-cell>",
            if *b { "TRUE" } else { "FALSE" }
        ),
        CellValue::Date(date) => format!(
            "<table:table-cell{style_attr} office:value-type=\"date\" \
             office:date-value=\"{date}\"><text:p>{date}</text:p></table:table-cell>"
        ),
        CellValue::DateTime(at) => format!(
            "<table:table-cell{style_attr} office:value-type=\"date\" \
             office:date-value=\"{at}\"><text:p>{}</text:p></table:table-cell>",
            at.strftime("%Y-%m-%d %H:%M")
        ),
        CellValue::Formula(text) => format!(
            "<table:table-cell{style_attr} table:formula=\"{}\" office:value-type=\"float\"/>",
            esc(&formula::to_odf(text))
        ),
    })
}

/// Text as `text:p` paragraphs, one a line; spaces that would collapse, tabs
/// and the like written as the elements OpenDocument has for them.
fn paragraphs(text: &str) -> String {
    let normalised = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::new();
    for line in normalised.split('\n') {
        out.push_str("<text:p>");
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        let mut plain = String::new();
        while i < chars.len() {
            match chars[i] {
                ' ' => {
                    let mut run = 0;
                    while chars.get(i + run) == Some(&' ') {
                        run += 1;
                    }
                    let lead = i == 0;
                    out.push_str(&esc(&plain));
                    plain.clear();
                    let extra = if lead { run } else { run - 1 };
                    if !lead {
                        out.push(' ');
                    }
                    if extra == 1 {
                        out.push_str("<text:s/>");
                    } else if extra > 1 {
                        out.push_str(&format!("<text:s text:c=\"{extra}\"/>"));
                    }
                    i += run;
                }
                '\t' => {
                    out.push_str(&esc(&plain));
                    plain.clear();
                    out.push_str("<text:tab/>");
                    i += 1;
                }
                c => {
                    plain.push(c);
                    i += 1;
                }
            }
        }
        out.push_str(&esc(&plain));
        out.push_str("</text:p>");
    }
    out
}

/// How wide column `at` should be for what it holds, in characters; `None`
/// when it holds nothing.
fn estimate(rows: &[&[Cell]], at: usize, header: bool) -> Option<f64> {
    let mut widest: Option<usize> = None;
    for (r, row) in rows.iter().enumerate() {
        let Some(cell) = row.get(at) else { continue };
        let mut len = match &cell.value {
            CellValue::Empty => continue,
            CellValue::Text(t) => t.lines().map(|l| l.chars().count()).max().unwrap_or(0),
            CellValue::Number(n) => format!("{n}").chars().count() + 3,
            CellValue::Bool(_) => 5,
            CellValue::Date(_) => 10,
            CellValue::DateTime(_) => 16,
            CellValue::Formula(_) => 12,
        };
        if cell.bold || (header && r == 0) {
            len += 2;
        }
        widest = Some(widest.map_or(len, |w| w.max(len)));
    }
    widest.map(|w| (w as f64 + 2.0).clamp(AUTO_MIN, AUTO_MAX))
}
