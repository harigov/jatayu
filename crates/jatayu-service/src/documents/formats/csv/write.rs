//! Writing a [`Workbook`]'s one sheet as comma-separated values.
//!
//! RFC 4180's quoting and CRLF line ends, so any spreadsheet program opens
//! it. A value that would be read as something else is spelled so that
//! [`super::load`] reads it back as it was: numbers in their shortest form,
//! booleans `TRUE`/`FALSE`, dates `YYYY-MM-DD`, date-times
//! `YYYY-MM-DD HH:MM[:SS]`, a formula as `=` and its text. Text that begins
//! with `=`, `+`, `-` or `@` -- which a spreadsheet program would run as a
//! formula -- gets a leading `'`. Formats, bold and widths have no place in
//! the file and are left out.

use jatayu_core::authoring::{CellValue, Workbook};

use crate::documents::formats::WriteError;

/// Whether `text` starts (after any apostrophes) with a character a
/// spreadsheet would take as the start of a formula.
pub(super) fn needs_guard(text: &str) -> bool {
    text.trim_start_matches('\'').starts_with(['=', '+', '-', '@'])
}

/// The one sheet of `book` as comma-separated values.
pub fn write(book: &Workbook) -> Result<Vec<u8>, WriteError> {
    if book.sheets.len() > 1 {
        return Err(WriteError(
            "A CSV file holds one sheet; this workbook has several, so make an .xlsx instead."
                .into(),
        ));
    }
    let mut out = String::new();
    for row in book.sheets.iter().flat_map(|sheet| sheet.rows.iter()) {
        for (at, cell) in row.iter().enumerate() {
            if at > 0 {
                out.push(',');
            }
            out.push_str(&field(&cell.value));
        }
        out.push_str("\r\n");
    }
    Ok(out.into_bytes())
}

fn field(value: &CellValue) -> String {
    let text = match value {
        CellValue::Empty => String::new(),
        CellValue::Text(text) if needs_guard(text) => format!("'{text}"),
        CellValue::Text(text) => text.clone(),
        CellValue::Number(n) if n.is_finite() => n.to_string(),
        CellValue::Number(_) => String::new(),
        CellValue::Bool(true) => "TRUE".into(),
        CellValue::Bool(false) => "FALSE".into(),
        CellValue::Date(d) => format!("{:04}-{:02}-{:02}", d.year(), d.month(), d.day()),
        CellValue::DateTime(dt) => {
            let mut text = format!(
                "{:04}-{:02}-{:02} {:02}:{:02}",
                dt.year(),
                dt.month(),
                dt.day(),
                dt.hour(),
                dt.minute()
            );
            if dt.second() != 0 {
                text.push_str(&format!(":{:02}", dt.second()));
            }
            text
        }
        CellValue::Formula(f) => format!("={}", f.strip_prefix('=').unwrap_or(f)),
    };
    // A semicolon or tab is quoted too, so the reader's guess at the
    // separator is never thrown off by a cell.
    let quote = text.contains([',', '"', '\r', '\n', ';', '\t'])
        || text.starts_with(' ')
        || text.ends_with(' ');
    if quote { format!("\"{}\"", text.replace('"', "\"\"")) } else { text }
}

#[cfg(test)]
mod tests {
    use jatayu_core::authoring::{Cell, Sheet, Source};
    use jiff::civil::{date, datetime};

    use super::super::load::load;
    use super::*;

    fn book(rows: Vec<Vec<CellValue>>, header: bool) -> Workbook {
        Workbook {
            sheets: vec![Sheet {
                name: "Sheet1".into(),
                columns: vec![],
                rows: rows.into_iter().map(|r| r.into_iter().map(Cell::new).collect()).collect(),
                header,
            }],
        }
    }

    fn text(s: &str) -> CellValue {
        CellValue::Text(s.into())
    }

    #[test]
    fn values_are_spelled_for_a_spreadsheet_and_the_reader_reads_them() {
        let b = book(
            vec![
                vec![text("name"), text("note")],
                vec![text("Salt, \"fine\""), CellValue::Number(2.5)],
                vec![CellValue::Bool(true), CellValue::Date(date(2026, 12, 14))],
                vec![
                    CellValue::DateTime(datetime(2026, 12, 14, 9, 30, 0, 0)),
                    CellValue::Formula("SUM(B2:B3)".into()),
                ],
            ],
            true,
        );
        let bytes = write(&b).unwrap();
        let raw = String::from_utf8(bytes.clone()).unwrap();
        assert_eq!(
            raw,
            "name,note\r\n\"Salt, \"\"fine\"\"\",2.5\r\nTRUE,2026-12-14\r\n2026-12-14 09:30,=SUM(B2:B3)\r\n"
        );
        let doc = super::super::parse(&bytes).unwrap();
        assert_eq!(doc.blocks[1].text, "Salt, \"fine\" | 2.5");
    }

    #[test]
    fn it_round_trips_and_guards_text_that_would_run() {
        let b = book(
            vec![
                vec![text("a"), text("b"), text("c")],
                vec![text("=1+1"), text("-5"), text("@x")],
                vec![text("'=odd"), text("'quiet"), text("line\nbreak")],
                vec![CellValue::Number(-5.0), CellValue::Number(123456789.25), CellValue::Empty],
                vec![
                    CellValue::Bool(false),
                    CellValue::DateTime(datetime(2026, 1, 2, 3, 4, 5, 0)),
                    text(" sp "),
                ],
                vec![text("semi;colon"), text("tab\there"), CellValue::Formula("A1&B1".into())],
            ],
            true,
        );
        let raw = String::from_utf8(write(&b).unwrap()).unwrap();
        assert!(raw.contains("'=1+1,'-5,'@x"), "{raw}");
        let loaded = load(raw.as_bytes()).unwrap();
        assert!(loaded.made_here && loaded.left_out.is_empty());
        let Source::Sheets(got) = loaded.source else { panic!() };
        assert_eq!(got, b);
    }

    #[test]
    fn more_than_one_sheet_is_refused() {
        let mut b = book(vec![], false);
        b.sheets.push(Sheet::default());
        assert!(write(&b).is_err());
        assert!(write(&Workbook::default()).unwrap().is_empty());
    }
}
