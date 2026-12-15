//! An OpenDocument spreadsheet read back into a [`Workbook`], to be changed.
//!
//! This reads what [`super::writer`] writes exactly, and what LibreOffice
//! writes as far as a workbook can hold it: the rows and columns it repeats
//! (kept to the same limits as everything that reads a file from elsewhere),
//! values by their type, formulas in OpenFormula or in Excel's own spelling,
//! number formats from the cell's style (and its parents'), bold, column
//! widths, and a frozen first row as `header`.
//!
//! Three rules keep a file this app wrote the same workbook when read: a
//! column whose width is only an estimate (`use-optimal-column-width`) has
//! no width; a cell shown in its column's format, or a date in the plain
//! date format, has no format of its own; and the first row of a sheet with
//! a header is bold because it is the header, not because anyone asked.

use std::collections::{HashMap, HashSet};

use jatayu_core::authoring::{
    Cell, CellValue, Column, Loaded, MAX_COLUMNS, MAX_ROWS, MAX_SHEETS, Sheet, Source, Workbook,
};
use roxmltree::{Document, Node};

use super::codes;
use crate::documents::formats::ParseError;
use crate::documents::formats::odf::formula;
use crate::documents::formats::package;
use crate::documents::formats::zipped::{Archive, MAX_DEPTH, attr, dom, is_named};

const WHAT: &str = "an OpenDocument spreadsheet";

/// The most cells read from one workbook, as the other readers' limit.
const MAX_CELLS: usize = 500_000;

/// A run of columns longer than this is the sheet's default, not a choice.
const BULK_COLUMNS: usize = 50;

const DATE_CODE: &str = "yyyy-mm-dd";
const DATETIME_CODE: &str = "yyyy-mm-dd hh:mm";

pub fn load(bytes: &[u8]) -> Result<Loaded, ParseError> {
    let mut zip = Archive::open(bytes, WHAT)?;
    if let Ok(Some(mime)) = zip.read("mimetype") {
        let mime = String::from_utf8_lossy(&mime).to_ascii_lowercase();
        if !mime.contains("opendocument") || !mime.contains("spreadsheet") {
            return Err(ParseError(format!("This is not {WHAT}.")));
        }
    }
    let content = zip.required("content.xml", WHAT)?;
    let styles_text = zip.xml("styles.xml")?.unwrap_or_default();
    let settings_text = zip.xml("settings.xml")?.unwrap_or_default();
    let doc = dom(&content)?;
    let styles_doc = if styles_text.is_empty() { None } else { dom(&styles_text).ok() };
    let settings_doc = if settings_text.is_empty() { None } else { dom(&settings_text).ok() };

    let mut lookup = Lookup::default();
    lookup.collect(&doc);
    if let Some(styles) = &styles_doc {
        lookup.collect(styles);
    }
    let frozen = settings_doc.as_ref().map(frozen_sheets).unwrap_or_default();

    let made_here = package::odf_made_here(bytes);
    let mut notes = Notes::default();
    let mut budget = Budget::default();
    let mut sheets = Vec::new();
    if let Some(spreadsheet) = doc
        .root_element()
        .children()
        .find(|n| is_named(n, "body"))
        .and_then(|b| b.children().find(|n| is_named(n, "spreadsheet")))
    {
        for table in spreadsheet.children().filter(|n| is_named(n, "table")) {
            if sheets.len() >= MAX_SHEETS {
                notes.add("sheets after the first fifty");
                break;
            }
            let at = sheets.len() + 1;
            sheets.push(read_table(table, at, &lookup, &frozen, &mut notes, &mut budget));
        }
    }
    if !made_here {
        scan_for_extras(&doc, &mut notes);
    }
    let mut left_out = Vec::new();
    if budget.truncated {
        left_out.push("rows or columns past the limit".to_string());
    }
    if !made_here {
        left_out.insert(0, "its colours, borders and fonts".to_string());
        left_out.extend(notes.list);
    }
    Ok(Loaded {
        source: Source::Sheets(Workbook { sheets }),
        pictures: Default::default(),
        made_here,
        left_out,
    })
}

// ---- what is left out ---------------------------------------------------------

#[derive(Default)]
struct Notes {
    list: Vec<String>,
}

impl Notes {
    fn add(&mut self, what: &str) {
        if !self.list.iter().any(|w| w == what) {
            self.list.push(what.to_string());
        }
    }
}

#[derive(Default)]
struct Budget {
    cells: usize,
    truncated: bool,
}

/// The things a workbook cannot hold, named once each if the file has them.
fn scan_for_extras(doc: &Document<'_>, notes: &mut Notes) {
    for node in doc.descendants().filter(|n| n.is_element()) {
        match node.tag_name().name() {
            "frame" => notes.add("charts, pictures and shapes"),
            "annotation" => notes.add("comments"),
            "conditional-formats" | "conditional-format" => notes.add("conditional formatting"),
            "content-validation" => notes.add("data validation"),
            "named-range" | "named-expression" => notes.add("defined names"),
            "data-pilot-table" => notes.add("pivot tables"),
            "database-range" => notes.add("filters"),
            "script" => notes.add("macros"),
            "table-cell" => {
                let spans = |name: &str| {
                    attr(&node, name).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1) > 1
                };
                if spans("number-columns-spanned") || spans("number-rows-spanned") {
                    notes.add("merged cells");
                }
            }
            _ => {}
        }
    }
}

// ---- styles -----------------------------------------------------------------

struct CellStyle {
    data: Option<String>,
    bold: Option<bool>,
    parent: Option<String>,
}

#[derive(Default)]
struct Lookup {
    cells: HashMap<String, CellStyle>,
    /// A number style's name and the code it is.
    data: HashMap<String, Option<String>>,
    /// A column style's width in inches, and whether it is an estimate.
    columns: HashMap<String, (Option<f64>, bool)>,
    /// Table styles that hide the sheet.
    hidden: HashSet<String>,
}

impl Lookup {
    fn collect(&mut self, doc: &Document<'_>) {
        for node in doc.descendants().filter(|n| n.is_element()) {
            let Some(name) = attr(&node, "name") else { continue };
            match node.tag_name().name() {
                "number-style" | "percentage-style" | "currency-style" | "date-style"
                | "time-style" => {
                    let code = codes::from_style(node).map(|p| codes::print(&p));
                    self.data.insert(name.to_string(), code);
                }
                "style" => match attr(&node, "family") {
                    Some("table-cell") => {
                        let bold = node
                            .children()
                            .find(|n| is_named(n, "text-properties"))
                            .and_then(|n| attr(&n, "font-weight"))
                            .map(|w| w == "bold" || w.parse::<u32>().is_ok_and(|n| n >= 600));
                        self.cells.insert(
                            name.to_string(),
                            CellStyle {
                                data: attr(&node, "data-style-name").map(str::to_string),
                                bold,
                                parent: attr(&node, "parent-style-name").map(str::to_string),
                            },
                        );
                    }
                    Some("table-column") => {
                        let props =
                            node.children().find(|n| is_named(n, "table-column-properties"));
                        let width =
                            props.and_then(|p| attr(&p, "column-width")).and_then(length_in_inches);
                        let optimal = props
                            .and_then(|p| attr(&p, "use-optimal-column-width"))
                            .is_some_and(|v| v == "true");
                        self.columns.insert(name.to_string(), (width, optimal));
                    }
                    Some("table") => {
                        let hidden = node
                            .children()
                            .find(|n| is_named(n, "table-properties"))
                            .and_then(|p| attr(&p, "display"))
                            .is_some_and(|v| v == "false");
                        if hidden {
                            self.hidden.insert(name.to_string());
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }

    /// The code and boldness a cell style gives, through its parents.
    fn cell_style(&self, name: Option<&str>) -> (Option<String>, bool) {
        let mut code = None;
        let mut bold = None;
        let mut next = name;
        for _ in 0..8 {
            let Some(style) = next.and_then(|n| self.cells.get(n)) else { break };
            if code.is_none() {
                code = style.data.as_deref().and_then(|d| self.data.get(d)).cloned().flatten();
            }
            if bold.is_none() {
                bold = style.bold;
            }
            next = style.parent.as_deref();
        }
        (code, bold.unwrap_or(false))
    }
}

/// A length such as `2.3in`, `5.8cm`, `58mm` or `120pt` in inches.
fn length_in_inches(text: &str) -> Option<f64> {
    let text = text.trim();
    let split = text.find(|c: char| c.is_ascii_alphabetic())?;
    let number: f64 = text[..split].parse().ok()?;
    let inches = match &text[split..] {
        "in" => number,
        "cm" => number / 2.54,
        "mm" => number / 25.4,
        "pt" => number / 72.0,
        _ => return None,
    };
    inches.is_finite().then_some(inches)
}

/// A column width in characters, from inches (the writer's arithmetic
/// reversed), to two decimals.
fn characters(inches: f64) -> Option<f64> {
    let chars = (inches * 96.0 - 5.0) / 7.0;
    let rounded = (chars * 100.0).round() / 100.0;
    (rounded > 0.0 && rounded <= 255.0).then_some(rounded)
}

/// The sheets whose first row is frozen, by name.
fn frozen_sheets(settings: &Document<'_>) -> HashSet<String> {
    let mut out = HashSet::new();
    for entry in settings.descendants().filter(|n| is_named(n, "config-item-map-entry")) {
        let Some(name) = attr(&entry, "name") else { continue };
        let item = |wanted: &str| {
            entry
                .children()
                .find(|n| is_named(n, "config-item") && attr(n, "name") == Some(wanted))
                .and_then(|n| n.text())
                .map(str::trim)
        };
        if item("VerticalSplitMode") == Some("2") && item("VerticalSplitPosition") == Some("1") {
            out.insert(name.to_string());
        }
    }
    out
}

// ---- a sheet ----------------------------------------------------------------

struct ColumnDef {
    column: Column,
    /// Part of a long run: the sheet's default, not a choice.
    bulk: bool,
}

fn repeats(node: &Node<'_, '_>, name: &str) -> usize {
    attr(node, name).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).clamp(1, 1_000_000)
}

fn read_table(
    table: Node<'_, '_>,
    at: usize,
    lookup: &Lookup,
    frozen: &HashSet<String>,
    notes: &mut Notes,
    budget: &mut Budget,
) -> Sheet {
    let name = match attr(&table, "name") {
        Some(n) if !n.trim().is_empty() => n.to_string(),
        _ => format!("Sheet{at}"),
    };
    if attr(&table, "style-name").is_some_and(|s| lookup.hidden.contains(s)) {
        notes.add("hidden sheets");
    }
    let mut defs = Vec::new();
    column_defs(table, lookup, &mut defs, 0);
    let mut reader = Rows { lookup, defs: &defs, notes, budget, rows: Vec::new() };
    reader.walk(table, 0);
    let mut rows = reader.rows;
    while rows.last().is_some_and(Vec::is_empty) {
        rows.pop();
    }
    let header = frozen.contains(&name);
    if header && let Some(first) = rows.first_mut() {
        for cell in first {
            cell.bold = false;
        }
    }
    let used = rows.iter().map(Vec::len).max().unwrap_or(0);
    let keep = defs
        .iter()
        .enumerate()
        .rposition(|(i, d)| (i < used || !d.bulk) && d.column != Column::default())
        .map_or(0, |i| i + 1);
    let columns = defs.into_iter().take(keep).map(|d| d.column).collect();
    Sheet { name, columns, rows, header }
}

fn column_defs(node: Node<'_, '_>, lookup: &Lookup, out: &mut Vec<ColumnDef>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    for child in node.children().filter(|n| n.is_element()) {
        match child.tag_name().name() {
            "table-column-group" | "table-columns" | "table-header-columns" => {
                column_defs(child, lookup, out, depth + 1);
            }
            "table-column" => {
                let times = repeats(&child, "number-columns-repeated");
                let (width, optimal) = attr(&child, "style-name")
                    .and_then(|s| lookup.columns.get(s))
                    .copied()
                    .unwrap_or((None, true));
                let width = if optimal { None } else { width.and_then(characters) };
                let (format, _) = lookup.cell_style(attr(&child, "default-cell-style-name"));
                let column = Column { width, format };
                let room = MAX_COLUMNS.saturating_sub(out.len());
                for _ in 0..times.min(room) {
                    out.push(ColumnDef { column: column.clone(), bulk: times > BULK_COLUMNS });
                }
            }
            _ => {}
        }
    }
}

struct Rows<'l, 'n> {
    lookup: &'l Lookup,
    defs: &'l [ColumnDef],
    notes: &'n mut Notes,
    budget: &'n mut Budget,
    rows: Vec<Vec<Cell>>,
}

impl Rows<'_, '_> {
    /// Rows through the groups they may be in; false once the limits are hit.
    fn walk(&mut self, node: Node<'_, '_>, depth: usize) -> bool {
        if depth > MAX_DEPTH {
            return true;
        }
        for child in node.children().filter(|n| n.is_element()) {
            match child.tag_name().name() {
                "table-header-rows" | "table-rows" | "table-row-group" => {
                    if !self.walk(child, depth + 1) {
                        return false;
                    }
                }
                "table-row" => {
                    let times = repeats(&child, "number-rows-repeated");
                    let cells = self.cells(child);
                    if cells.is_empty() {
                        let room = MAX_ROWS.saturating_sub(self.rows.len());
                        for _ in 0..times.min(room) {
                            self.rows.push(Vec::new());
                        }
                        continue;
                    }
                    for _ in 0..times {
                        if self.rows.len() >= MAX_ROWS
                            || self.budget.cells + cells.len() > MAX_CELLS
                        {
                            self.budget.truncated = true;
                            return false;
                        }
                        self.budget.cells += cells.len();
                        self.rows.push(cells.clone());
                    }
                }
                _ => {}
            }
        }
        true
    }

    /// A row's cells, empty ones at the end dropped, a run of empty ones
    /// only counted.
    fn cells(&mut self, row: Node<'_, '_>) -> Vec<Cell> {
        let mut cells: Vec<Cell> = Vec::new();
        let mut column = 0usize;
        for node in row
            .children()
            .filter(|n| is_named(n, "table-cell") || is_named(n, "covered-table-cell"))
        {
            let times = repeats(&node, "number-columns-repeated");
            let covered = node.tag_name().name() == "covered-table-cell";
            let first = self.cell(node, column, covered);
            if first.is_empty() {
                column = column.saturating_add(times);
                continue;
            }
            for copy in 0..times {
                if column + copy >= MAX_COLUMNS {
                    self.budget.truncated = true;
                    break;
                }
                let cell =
                    if copy == 0 { first.clone() } else { self.cell(node, column + copy, covered) };
                if cell.is_empty() {
                    continue;
                }
                cells.resize(column + copy, Cell::default());
                cells.push(cell);
            }
            column = column.saturating_add(times);
            if column >= MAX_COLUMNS {
                break;
            }
        }
        while cells.last().is_some_and(Cell::is_empty) {
            cells.pop();
        }
        cells
    }

    fn cell(&mut self, node: Node<'_, '_>, column: usize, covered: bool) -> Cell {
        if covered {
            return Cell::default();
        }
        let column_format = self.defs.get(column).and_then(|d| d.column.format.clone());
        let (code, bold) = self.lookup.cell_style(attr(&node, "style-name"));
        let text = cell_text(node);
        let formula = match attr(&node, "formula") {
            Some(f) => {
                let read = formula::from_odf(f);
                if read.is_none() {
                    self.notes.add("some formulas were kept as their values");
                }
                read
            }
            None => None,
        };
        let value = match formula {
            Some(f) => CellValue::Formula(f),
            None => value_of(&node, text),
        };
        let format = match code {
            Some(code) if Some(&code) == column_format.as_ref() => None,
            Some(code) if column_format.is_none() && is_default_for(&value, &code) => None,
            other => other,
        };
        Cell { value, format, bold }
    }
}

/// Whether `code` is what a date or a date and time is shown as when
/// nothing else is asked.
fn is_default_for(value: &CellValue, code: &str) -> bool {
    match value {
        CellValue::Date(_) => code == DATE_CODE,
        CellValue::DateTime(_) => code == DATETIME_CODE,
        _ => false,
    }
}

/// What a cell holds, from its type and value.
fn value_of(node: &Node<'_, '_>, text: String) -> CellValue {
    match attr(node, "value-type") {
        Some("float" | "percentage" | "currency") => {
            match attr(node, "value").and_then(|v| v.trim().parse::<f64>().ok()) {
                Some(n) if n.is_finite() => CellValue::Number(n),
                _ if text.is_empty() => CellValue::Empty,
                _ => CellValue::Text(text),
            }
        }
        Some("string") => CellValue::Text(match attr(node, "string-value") {
            Some(value) if text.is_empty() => value.to_string(),
            _ => text,
        }),
        Some("boolean") => match attr(node, "boolean-value") {
            Some("true") => CellValue::Bool(true),
            Some("false") => CellValue::Bool(false),
            _ => CellValue::Empty,
        },
        Some("date") => {
            let Some(value) = attr(node, "date-value") else { return CellValue::Empty };
            if value.contains('T') {
                value
                    .parse::<jiff::civil::DateTime>()
                    .map_or(CellValue::Text(text), CellValue::DateTime)
            } else {
                value.parse::<jiff::civil::Date>().map_or(CellValue::Text(text), CellValue::Date)
            }
        }
        Some("time") => attr(node, "time-value")
            .and_then(duration_days)
            .map_or(CellValue::Text(text), CellValue::Number),
        _ if text.is_empty() => CellValue::Empty,
        _ => CellValue::Text(text),
    }
}

/// `PT09H30M00S` as a part of a day, which is how a spreadsheet keeps a time.
fn duration_days(text: &str) -> Option<f64> {
    let rest = text.strip_prefix("PT")?;
    let mut seconds = 0.0;
    let mut number = String::new();
    for c in rest.chars() {
        match c {
            '0'..='9' | '.' => number.push(c),
            'H' | 'M' | 'S' => {
                let n: f64 = number.parse().ok()?;
                seconds += n * match c {
                    'H' => 3600.0,
                    'M' => 60.0,
                    _ => 1.0,
                };
                number.clear();
            }
            _ => return None,
        }
    }
    number.is_empty().then_some(seconds / 86_400.0)
}

/// The words in a cell: its paragraphs, a line each.
fn cell_text(cell: Node<'_, '_>) -> String {
    let mut lines = Vec::new();
    for paragraph in cell.children().filter(|n| is_named(n, "p") || is_named(n, "h")) {
        let mut line = String::new();
        paragraph_text(paragraph, &mut line, 0);
        lines.push(line);
    }
    lines.join("\n")
}

fn paragraph_text(node: Node<'_, '_>, out: &mut String, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    for child in node.children() {
        if child.is_text() {
            out.push_str(child.text().unwrap_or_default());
        } else if child.is_element() {
            match child.tag_name().name() {
                "s" => {
                    let n = attr(&child, "c").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1);
                    out.push_str(&" ".repeat(n.min(10_000)));
                }
                "tab" => out.push('\t'),
                "line-break" => out.push('\n'),
                "annotation" | "note" | "tracked-changes" => {}
                _ => paragraph_text(child, out, depth + 1),
            }
        }
    }
}
