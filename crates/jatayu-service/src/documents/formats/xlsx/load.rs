//! Reading an Excel workbook (`.xlsx`) back into a [`Workbook`], to change it.
//!
//! For a file this app wrote the book comes back exactly: the writer's own
//! habits are what the loader looks for (an inline string, a column width
//! that counts only with `customWidth`, a format that is the column's own
//! reading as "none"). A file from anywhere else is read as far as the book
//! can hold it -- shared and inline strings, numbers, booleans, errors as
//! their text, formulas, dates by their number format, formats, bold, column
//! widths, a frozen first row -- and [`Loaded::left_out`] says what it had
//! that the book cannot keep.

use std::collections::HashMap;

use jatayu_core::authoring::{
    Cell, CellValue, Column, Loaded, MAX_COLUMNS, MAX_ROWS, MAX_SHEETS, Pictures, Sheet, Source,
    Workbook, parse_cell_ref,
};
use roxmltree::Node;

use super::write::{DEFAULT_DATE, Kind, built_in_code, has_time, inherited};
use super::{civil_from_days, days_from_civil, is_date_format};
use crate::documents::formats::ParseError;
use crate::documents::formats::package::ooxml_made_here;
use crate::documents::formats::zipped::{
    Archive, MAX_DEPTH, dom, is_named, main_part, rel_id, rel_of_kind, rels,
};

const NOT_XLSX: &str = "an Excel workbook";

/// The most cells read from one workbook: more is a data dump, not a
/// sheet for a person to change.
const MAX_CELLS: usize = 1_000_000;

/// What a cell format says.
#[derive(Clone, Default)]
struct Xf {
    code: Option<String>,
    bold: bool,
}

struct Know {
    strings: Vec<String>,
    xfs: Vec<Xf>,
    date1904: bool,
}

/// Things the file had that the book cannot hold, each said once.
#[derive(Default)]
struct Left(Vec<String>);

impl Left {
    fn add(&mut self, what: &str) {
        if !self.0.iter().any(|w| w == what) {
            self.0.push(what.to_string());
        }
    }
}

/// An Excel workbook read back into its sheets of cells.
pub fn load(bytes: &[u8]) -> Result<Loaded, ParseError> {
    let mut zip = Archive::open(bytes, NOT_XLSX)?;
    let main = main_part(&mut zip, "xl/workbook.xml");
    let text = zip.required(&main, NOT_XLSX)?;
    let doc = dom(&text)?;
    if doc.root_element().tag_name().name() != "workbook" {
        return Err(ParseError(format!("This is not {NOT_XLSX}.")));
    }
    let made_here = ooxml_made_here(bytes);
    let package = rels(&mut zip, &main);
    let date1904 = doc
        .descendants()
        .find(|n| is_named(n, "workbookPr"))
        .and_then(|n| n.attribute("date1904"))
        .is_some_and(|v| matches!(v, "1" | "true"));
    let part = |suffix: &str, default: &str| {
        rel_of_kind(&package, suffix).map(|r| r.target.clone()).unwrap_or_else(|| default.into())
    };
    let strings = zip
        .xml(&part("/sharedStrings", "xl/sharedStrings.xml"))
        .ok()
        .flatten()
        .map(|text| shared_strings(&text))
        .unwrap_or_default();
    let xfs = zip
        .xml(&part("/styles", "xl/styles.xml"))
        .ok()
        .flatten()
        .map(|text| styles(&text))
        .unwrap_or_default();
    let know = Know { strings, xfs, date1904 };

    let mut left = Left::default();
    if !made_here {
        left.add("its colours, borders and fonts");
        if rel_of_kind(&package, "/vbaProject").is_some() {
            left.add("macros");
        }
        if rel_of_kind(&package, "/pivotCacheDefinition").is_some() {
            left.add("pivot tables");
        }
        let named = doc.descendants().any(|n| {
            is_named(&n, "definedName") && !n.attribute("name").unwrap_or("").starts_with("_xlnm")
        });
        if named {
            left.add("defined names");
        }
    }

    let mut sheets = Vec::new();
    let mut budget = MAX_CELLS;
    for node in doc.descendants().filter(|n| is_named(n, "sheet")) {
        let name = node.attribute("name").unwrap_or("Sheet").to_string();
        let Some(rel) = rel_id(&node).and_then(|id| package.iter().find(|rel| rel.id == id)) else {
            continue;
        };
        if !rel.kind.ends_with("/worksheet") {
            left.add("chart sheets");
            continue;
        }
        if sheets.len() >= MAX_SHEETS {
            left.add("sheets beyond the first 50");
            break;
        }
        if !made_here && matches!(node.attribute("state"), Some("hidden" | "veryHidden")) {
            left.add("hidden sheets (they are shown)");
        }
        let Some(data) = zip.xml(&rel.target)? else { continue };
        if !made_here {
            for kind in rels(&mut zip, &rel.target).iter().map(|r| r.kind.as_str()) {
                if kind.ends_with("/pivotTable") {
                    left.add("pivot tables");
                } else if kind.ends_with("/comments") {
                    left.add("comments");
                }
            }
        }
        sheets.push(read_sheet(&data, name, &know, made_here, &mut budget, &mut left)?);
    }
    Ok(Loaded {
        source: Source::Sheets(Workbook { sheets }),
        pictures: Pictures::new(),
        made_here,
        left_out: if made_here { Vec::new() } else { left.0 },
    })
}

// ---- styles and strings -------------------------------------------------------

/// What a cell format's number format code is: `None` for General.
fn styles(text: &str) -> Vec<Xf> {
    let Ok(doc) = dom(text) else { return Vec::new() };
    let mut custom: HashMap<u32, String> = HashMap::new();
    for fmt in doc.descendants().filter(|n| is_named(n, "numFmt")) {
        if let (Some(id), Some(code)) = (
            fmt.attribute("numFmtId").and_then(|v| v.parse::<u32>().ok()),
            fmt.attribute("formatCode"),
        ) {
            custom.insert(id, code.to_string());
        }
    }
    let fonts: Vec<bool> = doc
        .descendants()
        .find(|n| is_named(n, "fonts"))
        .map(|fonts| {
            fonts
                .children()
                .filter(|n| is_named(n, "font"))
                .map(|font| {
                    font.children().any(|b| {
                        is_named(&b, "b") && !matches!(b.attribute("val"), Some("0" | "false"))
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let Some(xfs) = doc.descendants().find(|n| is_named(n, "cellXfs")) else {
        return Vec::new();
    };
    xfs.children()
        .filter(|n| is_named(n, "xf"))
        .map(|xf| {
            let id = xf.attribute("numFmtId").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
            let code = match custom.get(&id) {
                Some(code) => Some(code.clone()),
                None => match id {
                    27..=36 | 50..=58 => Some(DEFAULT_DATE.to_string()),
                    other => built_in_code(other).map(str::to_string),
                },
            }
            .filter(|code| !code.trim().is_empty() && !code.eq_ignore_ascii_case("general"));
            let font = xf.attribute("fontId").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
            Xf { code, bold: fonts.get(font).copied().unwrap_or(false) }
        })
        .collect()
}

/// The text under `node`, its phonetic guides left out.
fn gather(node: Node<'_, '_>, out: &mut String, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    for child in node.children().filter(Node::is_element) {
        match child.tag_name().name() {
            "t" => {
                for text in child.children().filter(Node::is_text) {
                    out.push_str(text.text().unwrap_or_default());
                }
            }
            "r" | "is" | "si" => gather(child, out, depth + 1),
            _ => {}
        }
    }
}

fn shared_strings(text: &str) -> Vec<String> {
    let Ok(doc) = dom(text) else { return Vec::new() };
    doc.root_element()
        .children()
        .filter(|n| is_named(n, "si"))
        .map(|si| {
            let mut out = String::new();
            gather(si, &mut out, 0);
            out
        })
        .collect()
}

/// All of the text directly inside `node`.
fn own_text(node: Node<'_, '_>) -> String {
    node.children().filter(Node::is_text).filter_map(|t| t.text()).collect()
}

// ---- a sheet ---------------------------------------------------------------------

fn read_sheet(
    text: &str,
    name: String,
    know: &Know,
    made_here: bool,
    budget: &mut usize,
    left: &mut Left,
) -> Result<Sheet, ParseError> {
    let doc = dom(text)?;
    let root = doc.root_element();
    let mut header = false;
    // Per column: what is known, and whether the width is only the writer's guess.
    let mut columns: Vec<(Column, bool)> = Vec::new();
    let mut rows: Vec<Vec<Cell>> = Vec::new();
    let mut values_kept = false;
    let mut cut = false;

    // The columns come before the cells: a cell with no format of its own
    // shows its column's.
    for element in root.children().filter(Node::is_element) {
        match element.tag_name().name() {
            "cols" => {
                for col in element.children().filter(|n| is_named(n, "col")) {
                    let min =
                        col.attribute("min").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1);
                    let max =
                        col.attribute("max").and_then(|v| v.parse::<usize>().ok()).unwrap_or(min);
                    let width = col.attribute("width").and_then(|v| v.parse::<f64>().ok());
                    let custom = matches!(col.attribute("customWidth"), Some("1" | "true"));
                    let style = col.attribute("style").and_then(|v| v.parse::<usize>().ok());
                    let format = style.and_then(|s| know.xfs.get(s)).and_then(|x| x.code.clone());
                    let best_fit = matches!(col.attribute("bestFit"), Some("1" | "true"));
                    let entry = Column {
                        width: if made_here { width.filter(|_| custom) } else { width },
                        format,
                    };
                    for at in min.max(1)..=max.min(MAX_COLUMNS) {
                        if columns.len() < at {
                            columns.resize(at, (Column::default(), true));
                        }
                        columns[at - 1] = (entry.clone(), best_fit);
                    }
                }
            }
            "sheetViews" => {
                header = element.descendants().any(|n| {
                    is_named(&n, "pane")
                        && n.attribute("state") == Some("frozen")
                        && n.attribute("ySplit").and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0)
                            >= 1.0
                        && n.attribute("xSplit").and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0)
                            == 0.0
                });
            }
            "drawing" => left.add("charts and pictures"),
            "legacyDrawing" => left.add("comments"),
            "mergeCells" => left.add("merged cells"),
            "conditionalFormatting" => left.add("conditional formatting"),
            "dataValidations" => left.add("data validation"),
            "tableParts" => left.add("tables"),
            _ => {}
        }
    }

    let mut used = 0usize;
    if let Some(data) = root.children().find(|n| is_named(n, "sheetData")) {
        let mut next_row = 0usize;
        for row in data.children().filter(|n| is_named(n, "row")) {
            let at = row
                .attribute("r")
                .and_then(|v| v.parse::<usize>().ok())
                .map_or(next_row, |r| r.saturating_sub(1));
            next_row = at + 1;
            if at >= MAX_ROWS {
                cut = true;
                continue;
            }
            let mut next_col = 0usize;
            for cell in row.children().filter(|n| is_named(n, "c")) {
                let col = cell.attribute("r").and_then(parse_cell_ref).map_or(next_col, |(_, c)| c);
                next_col = col + 1;
                if col >= MAX_COLUMNS || *budget == 0 {
                    cut = true;
                    continue;
                }
                *budget -= 1;
                let column = columns.get(col).and_then(|(c, _)| c.format.as_deref());
                let (cell, kept) = read_cell(cell, know, column);
                values_kept |= kept;
                if rows.len() <= at {
                    rows.resize_with(at + 1, Vec::new);
                }
                let line = &mut rows[at];
                if line.len() <= col {
                    line.resize_with(col + 1, Cell::default);
                }
                line[col] = cell;
                used = used.max(col + 1);
            }
        }
    }
    if header && let Some(first) = rows.first_mut() {
        for cell in first {
            cell.bold = false;
        }
    }
    if cut {
        left.add("rows and columns past the limits (100000 rows, 1000 columns)");
    }
    if values_kept {
        left.add("some formulas were kept as their values");
    }
    // The columns the book declares: the writer marks the ones it only
    // guessed; in another program's file, those past the data mean nothing.
    let keep = if made_here {
        columns.iter().rposition(|(_, guessed)| !guessed).map_or(0, |at| at + 1)
    } else {
        columns.iter().rposition(|(c, _)| *c != Column::default()).map_or(0, |at| at + 1).min(used)
    };
    columns.truncate(keep);
    Ok(Sheet { name, columns: columns.into_iter().map(|(c, _)| c).collect(), rows, header })
}

/// One cell, and whether it was a shared formula's dependent kept as its value.
fn read_cell(cell: Node<'_, '_>, know: &Know, column: Option<&str>) -> (Cell, bool) {
    let kind = cell.attribute("t").unwrap_or("n");
    let xf = cell
        .attribute("s")
        .and_then(|s| s.parse::<usize>().ok())
        .and_then(|s| know.xfs.get(s))
        .cloned()
        .unwrap_or_default();
    let formula = cell.children().find(|n| is_named(n, "f"));
    let formula_text = formula.map(own_text).filter(|t| !t.trim().is_empty());
    let value_node = cell.children().find(|n| is_named(n, "v"));
    let v = value_node.map(own_text).unwrap_or_default();

    let mut kept = false;
    let mut shown_kind = Kind::Other;
    let value = if let Some(text) = formula_text {
        CellValue::Formula(text.trim().strip_prefix('=').unwrap_or(text.trim()).to_string())
    } else {
        kept = formula.is_some() && value_node.is_some();
        match kind {
            "s" => v
                .trim()
                .parse::<usize>()
                .ok()
                .and_then(|at| know.strings.get(at))
                .map_or(CellValue::Empty, |s| CellValue::Text(s.clone())),
            "inlineStr" => match cell.children().find(|n| is_named(n, "is")) {
                Some(is) => {
                    let mut out = String::new();
                    gather(is, &mut out, 0);
                    CellValue::Text(out)
                }
                None => CellValue::Empty,
            },
            "str" | "e" | "d" => {
                if value_node.is_some() {
                    CellValue::Text(v)
                } else {
                    CellValue::Empty
                }
            }
            "b" => match v.trim() {
                "1" | "true" => CellValue::Bool(true),
                "" => CellValue::Empty,
                _ => CellValue::Bool(false),
            },
            _ => match v.trim().parse::<f64>() {
                Ok(n) if n.is_finite() => {
                    let dated = xf.code.as_deref().filter(|c| is_date_format(c));
                    match dated.and_then(|code| from_serial(n, know.date1904, code)) {
                        Some((value, k)) => {
                            shown_kind = k;
                            value
                        }
                        None => CellValue::Number(n),
                    }
                }
                _ if v.trim().is_empty() => CellValue::Empty,
                _ => CellValue::Text(v),
            },
        }
    };
    let inherit = inherited(shown_kind, column);
    let format = match &xf.code {
        Some(code) if inherit.as_deref() == Some(code.as_str()) => None,
        other => other.clone(),
    };
    (Cell { value, format, bold: xf.bold }, kept)
}

/// A date or date and time from a serial number shown with `code`, and which
/// of the two. A serial that is only a time of day stays a number.
fn from_serial(serial: f64, date1904: bool, code: &str) -> Option<(CellValue, Kind)> {
    if !(0.0..2_958_466.0).contains(&serial) {
        return None;
    }
    let mut whole = serial.floor() as i64;
    let mut seconds = ((serial - serial.floor()) * 86_400.0).round() as i64;
    if seconds >= 86_400 {
        seconds -= 86_400;
        whole += 1;
    }
    let days = if date1904 {
        days_from_civil(1904, 1, 1) + whole
    } else if whole < 1 || whole == 60 {
        return None;
    } else if whole < 60 {
        days_from_civil(1899, 12, 31) + whole
    } else {
        days_from_civil(1899, 12, 30) + whole
    };
    let (year, month, day) = civil_from_days(days);
    let date = jiff::civil::Date::new(
        i16::try_from(year).ok()?,
        i8::try_from(month).ok()?,
        i8::try_from(day).ok()?,
    )
    .ok()?;
    if seconds == 0 && !has_time(code) {
        return Some((CellValue::Date(date), Kind::Date));
    }
    let time = jiff::civil::time(
        (seconds / 3600) as i8,
        (seconds / 60 % 60) as i8,
        (seconds % 60) as i8,
        0,
    );
    Some((CellValue::DateTime(date.to_datetime(time)), Kind::DateTime))
}

#[cfg(test)]
mod tests {
    use jatayu_core::authoring::Column;

    use super::super::super::zipped::fixtures::zipped;
    use super::super::write::{tests::sample, write};
    use super::*;

    fn sheets(loaded: Loaded) -> Vec<Sheet> {
        let Source::Sheets(book) = loaded.source else { panic!("not a workbook") };
        book.sheets
    }

    #[test]
    fn what_was_written_is_what_loads() {
        let book = sample();
        let loaded = load(&write(&book).unwrap()).unwrap();
        assert!(loaded.made_here);
        assert!(loaded.left_out.is_empty());
        let mut expect = book.clone();
        // The header row's bold belongs to the header, not to the cells.
        let Source::Sheets(got) = &loaded.source else { panic!() };
        assert_eq!(got.sheets.len(), expect.sheets.len());
        expect.sheets[0].header = true;
        assert_eq!(*got, expect);
    }

    #[test]
    fn a_book_with_nothing_but_defaults_round_trips() {
        let book = Workbook {
            sheets: vec![Sheet {
                name: "Plain".into(),
                columns: vec![],
                rows: vec![vec![
                    Cell::new(CellValue::Number(-3.0)),
                    Cell::new(CellValue::Text(String::new())),
                    Cell::new(CellValue::Date(jiff::civil::date(1999, 1, 2))),
                    Cell::new(CellValue::DateTime(jiff::civil::datetime(1999, 1, 2, 0, 0, 0, 0))),
                ]],
                header: false,
            }],
        };
        let loaded = load(&write(&book).unwrap()).unwrap();
        assert_eq!(loaded.source, Source::Sheets(book));
    }

    #[test]
    fn a_column_format_is_the_cells_unless_they_say_otherwise() {
        let book = Workbook {
            sheets: vec![Sheet {
                name: "S".into(),
                columns: vec![Column { width: Some(10.0), format: Some("0.0%".into()) }],
                rows: vec![
                    vec![Cell::new(CellValue::Number(0.5))],
                    vec![Cell {
                        value: CellValue::Number(2.0),
                        format: Some("0.00".into()),
                        bold: false,
                    }],
                ],
                header: false,
            }],
        };
        let loaded = load(&write(&book).unwrap()).unwrap();
        assert_eq!(loaded.source, Source::Sheets(book));
    }

    const NS: &str = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

    #[test]
    fn a_workbook_from_elsewhere_loads_as_far_as_it_can_and_says_what_it_lost() {
        let workbook = format!(
            r#"<workbook {NS}><sheets><sheet name="Data" sheetId="1" r:id="rId1"/><sheet name="Old" sheetId="2" state="hidden" r:id="rId2"/></sheets></workbook>"#
        );
        let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
            <Relationship Id="rId1" Type="http://x/worksheet" Target="worksheets/sheet1.xml"/>
            <Relationship Id="rId2" Type="http://x/worksheet" Target="worksheets/sheet2.xml"/></Relationships>"#;
        let strings = r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><si><t>Name</t></si><si><r><t>Rich </t></r><r><t>text</t></r></si></sst>"#;
        let styles = r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
            <numFmts><numFmt numFmtId="164" formatCode="yyyy\-mm\-dd"/></numFmts>
            <fonts count="2"><font/><font><b/></font></fonts>
            <cellXfs><xf numFmtId="0"/><xf numFmtId="164" fontId="0"/><xf numFmtId="9" fontId="1"/></cellXfs></styleSheet>"#;
        let one = format!(
            r#"<worksheet {NS}><sheetViews><sheetView><pane ySplit="1" state="frozen"/></sheetView></sheetViews>
            <cols><col min="1" max="1" width="30" customWidth="1"/></cols>
            <sheetData>
              <row r="1"><c r="A1" t="s" s="2"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row>
              <row r="2"><c r="A2" s="1"><v>45356</v></c><c r="B2" s="2"><v>0.5</v></c>
                <c r="C2"><f t="shared" ref="C2:C3" si="0">A2+1</f><v>45357</v></c></row>
              <row r="3"><c r="C3"><f t="shared" si="0"/><v>45358</v></c><c r="D3" t="e"><v>#N/A</v></c></row>
            </sheetData><mergeCells count="1"><mergeCell ref="A5:B5"/></mergeCells></worksheet>"#
        );
        let two = format!(
            r#"<worksheet {NS}><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#
        );
        let app = r#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Application>Microsoft Excel</Application></Properties>"#;
        let bytes = zipped(&[
            ("xl/workbook.xml", &workbook),
            ("xl/_rels/workbook.xml.rels", rels),
            ("xl/sharedStrings.xml", strings),
            ("xl/styles.xml", styles),
            ("xl/worksheets/sheet1.xml", &one),
            ("xl/worksheets/sheet2.xml", &two),
            ("docProps/app.xml", app),
        ]);
        let loaded = load(&bytes).unwrap();
        assert!(!loaded.made_here);
        let left = loaded.left_out.join("; ");
        assert!(left.contains("colours, borders and fonts"), "{left}");
        assert!(left.contains("merged cells"), "{left}");
        assert!(left.contains("hidden sheets"), "{left}");
        assert!(left.contains("kept as their values"), "{left}");
        let sheets = sheets(loaded);
        assert_eq!(sheets.len(), 2);
        let data = &sheets[0];
        assert!(data.header);
        assert_eq!(data.columns, vec![Column { width: Some(30.0), format: None }]);
        let text = |s: &str| CellValue::Text(s.into());
        assert_eq!(data.rows[0][0].value, text("Name"));
        assert!(!data.rows[0][0].bold, "the first row of a header sheet is bold by the header");
        assert_eq!(data.rows[0][1].value, text("Rich text"));
        assert_eq!(data.rows[1][0].value, CellValue::Date(jiff::civil::date(2024, 3, 5)));
        assert_eq!(data.rows[1][1].value, CellValue::Number(0.5));
        assert_eq!(data.rows[1][1].format.as_deref(), Some("0%"));
        assert_eq!(data.rows[1][2].value, CellValue::Formula("A2+1".into()));
        assert_eq!(data.rows[2][2].value, CellValue::Number(45358.0));
        assert_eq!(data.rows[2][3].value, text("#N/A"));
        assert_eq!(sheets[1].rows[0][0].value, CellValue::Number(1.0));
    }

    #[test]
    fn what_is_not_a_workbook_is_refused() {
        assert!(load(b"not a zip").is_err());
        assert!(load(&zipped(&[("a.txt", "x")])).is_err());
    }
}
