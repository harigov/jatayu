//! Reading comma-, semicolon- or tab-separated values back as a workbook of
//! one sheet, to change it.
//!
//! The separator is the one the reader finds ([`super::sniff`]). Each field
//! is read as what it looks like: a plain number, `TRUE`/`FALSE`, a
//! `YYYY-MM-DD` date, a `YYYY-MM-DD HH:MM[:SS]` date-time, `=...` a formula,
//! else text; text that starts with an apostrophe in front of `=`, `+`, `-`
//! or `@` has that one apostrophe taken off, which is how the writer kept a
//! spreadsheet program from running it. The first row is a header when it is
//! all text and there is more than one row. A number is a number only when
//! it is written back exactly as it was read (so `007`, `1e5` and a
//! sixteen-digit account number stay text). This says the file was made here;
//! `documents::making` takes that back for a file that would not be written
//! back exactly as it is, and names what would change.

use jatayu_core::authoring::{
    Cell, CellValue, Loaded, MAX_COLUMNS, MAX_ROWS, Pictures, Sheet, Source, Workbook,
};

use super::write::needs_guard;
use crate::documents::formats::{ParseError, decode};

/// Comma- or tab-separated values read back as a workbook of one sheet.
pub fn load(bytes: &[u8]) -> Result<Loaded, ParseError> {
    let text = decode(bytes, false);
    let text = text.trim_start_matches('\u{feff}');
    let (records, cut) = records(text, super::sniff(text));
    let rows: Vec<Vec<Cell>> = records
        .into_iter()
        .map(|fields| fields.iter().map(|f| Cell::new(classify(f))).collect())
        .collect();
    let header = rows.len() > 1
        && rows.first().is_some_and(|row| {
            !row.is_empty() && row.iter().all(|c| matches!(c.value, CellValue::Text(_)))
        });
    let sheet = Sheet { name: "Sheet1".into(), columns: Vec::new(), rows, header };
    Ok(Loaded {
        source: Source::Sheets(Workbook { sheets: vec![sheet] }),
        pictures: Pictures::new(),
        made_here: true,
        left_out: if cut {
            vec![format!(
                "rows or columns past the limits ({MAX_ROWS} rows, {MAX_COLUMNS} columns)"
            )]
        } else {
            Vec::new()
        },
    })
}

/// The records of `text`, each a list of fields exactly as written (quotes
/// removed, a doubled quote one quote), and whether any were cut. A blank
/// line is a record of no fields.
fn records(text: &str, delimiter: char) -> (Vec<Vec<String>>, bool) {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let (mut quoted, mut was_quoted, mut touched, mut cut) = (false, false, false, false);
    let mut chars = text.chars().peekable();
    let end_row = |rows: &mut Vec<Vec<String>>, row: &mut Vec<String>, cut: &mut bool| {
        if rows.len() >= MAX_ROWS {
            *cut = true;
        } else {
            rows.push(std::mem::take(row));
        }
        row.clear();
    };
    while let Some(ch) = chars.next() {
        if quoted {
            touched = true;
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    quoted = false;
                }
            } else {
                field.push(ch);
            }
        } else if ch == '"' && field.is_empty() && !was_quoted {
            quoted = true;
            was_quoted = true;
            touched = true;
        } else if ch == delimiter {
            touched = true;
            if row.len() < MAX_COLUMNS {
                row.push(std::mem::take(&mut field));
            } else {
                cut = true;
                field.clear();
            }
            was_quoted = false;
        } else if ch == '\n' || ch == '\r' {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            if touched {
                if row.len() < MAX_COLUMNS {
                    row.push(std::mem::take(&mut field));
                } else {
                    cut = true;
                }
            }
            end_row(&mut rows, &mut row, &mut cut);
            field.clear();
            (was_quoted, touched) = (false, false);
        } else {
            touched = true;
            field.push(ch);
        }
    }
    if touched {
        if row.len() < MAX_COLUMNS {
            row.push(field);
        }
        end_row(&mut rows, &mut row, &mut cut);
    }
    (rows, cut)
}

/// What a field is.
fn classify(field: &str) -> CellValue {
    if field.is_empty() {
        return CellValue::Empty;
    }
    match field {
        "TRUE" => return CellValue::Bool(true),
        "FALSE" => return CellValue::Bool(false),
        _ => {}
    }
    if is_number(field)
        && let Ok(n) = field.parse::<f64>()
        && n.is_finite()
        // Only a number that prints back as the same characters: not a code
        // with a leading zero, a long account number, `1.50` or `+3`. A
        // fraction may run to seventeen digits (a third, worked out) and is
        // still a number; a whole part of sixteen is a card or an account.
        && n.to_string() == field
        && whole_digits(field) < 16
    {
        return CellValue::Number(n);
    }
    if let Some(date) = date(field) {
        return CellValue::Date(date);
    }
    if let Some(datetime) = datetime(field) {
        return CellValue::DateTime(datetime);
    }
    if let Some(formula) = field.strip_prefix('=')
        && !formula.is_empty()
    {
        return CellValue::Formula(formula.to_string());
    }
    if field.starts_with('\'') && needs_guard(field) {
        return CellValue::Text(field[1..].to_string());
    }
    CellValue::Text(field.to_string())
}

/// How many digits a number's whole part has.
fn whole_digits(field: &str) -> usize {
    field.trim_start_matches('-').chars().take_while(char::is_ascii_digit).count()
}

/// `-?(0|[1-9]\d*)(\.\d+)?([eE][+-]?\d+)?`
fn is_number(text: &str) -> bool {
    let b = text.as_bytes();
    let mut at = usize::from(b.first() == Some(&b'-'));
    let digits = |at: &mut usize| {
        let start = *at;
        while b.get(*at).is_some_and(u8::is_ascii_digit) {
            *at += 1;
        }
        *at - start
    };
    match b.get(at) {
        Some(b'0') => at += 1,
        Some(b'1'..=b'9') => {
            digits(&mut at);
        }
        _ => return false,
    }
    if b.get(at) == Some(&b'.') {
        at += 1;
        if digits(&mut at) == 0 {
            return false;
        }
    }
    if matches!(b.get(at), Some(b'e' | b'E')) {
        at += 1;
        if matches!(b.get(at), Some(b'+' | b'-')) {
            at += 1;
        }
        if digits(&mut at) == 0 {
            return false;
        }
    }
    at == b.len()
}

fn number(text: &str) -> Option<i64> {
    if text.bytes().all(|b| b.is_ascii_digit()) { text.parse().ok() } else { None }
}

fn date(text: &str) -> Option<jiff::civil::Date> {
    let text = text.get(..10).filter(|_| text.len() == 10)?;
    let (y, rest) = text.split_once('-')?;
    let (m, d) = rest.split_once('-')?;
    if y.len() != 4 || m.len() != 2 || d.len() != 2 {
        return None;
    }
    jiff::civil::Date::new(
        i16::try_from(number(y)?).ok()?,
        i8::try_from(number(m)?).ok()?,
        i8::try_from(number(d)?).ok()?,
    )
    .ok()
}

fn datetime(text: &str) -> Option<jiff::civil::DateTime> {
    let day = date(text.get(..10)?)?;
    let rest = text.get(10..)?.strip_prefix([' ', 'T'])?;
    let mut parts = rest.split(':');
    let (h, m) = (parts.next()?, parts.next()?);
    let s = parts.next().unwrap_or("00");
    if parts.next().is_some() || h.len() != 2 || m.len() != 2 || s.len() != 2 {
        return None;
    }
    let time = jiff::civil::Time::new(
        i8::try_from(number(h)?).ok()?,
        i8::try_from(number(m)?).ok()?,
        i8::try_from(number(s)?).ok()?,
        0,
    )
    .ok()?;
    Some(day.to_datetime(time))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(bytes: &[u8]) -> (Vec<Vec<CellValue>>, bool) {
        let loaded = load(bytes).unwrap();
        let Source::Sheets(book) = loaded.source else { panic!() };
        let sheet = &book.sheets[0];
        (
            sheet.rows.iter().map(|r| r.iter().map(|c| c.value.clone()).collect()).collect(),
            sheet.header,
        )
    }

    #[test]
    fn a_long_fraction_is_a_number_and_a_long_whole_one_is_not() {
        let third = (1.0f64 / 3.0).to_string();
        assert_eq!(classify(&third), CellValue::Number(1.0 / 3.0));
        assert_eq!(classify("0.30000000000000004"), CellValue::Number(0.1 + 0.2));
        assert_eq!(classify("4111111111111111"), CellValue::Text("4111111111111111".into()));
        assert_eq!(classify("123456789012345"), CellValue::Number(123456789012345.0));
    }

    #[test]
    fn fields_are_read_as_what_they_look_like() {
        let (rows, header) =
            rows(b"name;n;when\nTea;4,5;2026-12-14\nx;007;2026-12-14T09:30\n\"1,5\";-2e3;=A1+1\n");
        assert!(header);
        // Semicolons separate; "4,5" is text, a leading zero is not a number.
        assert_eq!(rows[1][1], CellValue::Text("4,5".into()));
        assert_eq!(rows[1][2], CellValue::Date(jiff::civil::date(2026, 12, 14)));
        assert_eq!(rows[2][1], CellValue::Text("007".into()));
        assert_eq!(
            rows[2][2],
            CellValue::DateTime(jiff::civil::datetime(2026, 12, 14, 9, 30, 0, 0))
        );
        assert_eq!(rows[3][0], CellValue::Text("1,5".into()));
        assert_eq!(rows[3][1], CellValue::Text("-2e3".into()));
        assert_eq!(rows[3][2], CellValue::Formula("A1+1".into()));
    }

    #[test]
    fn text_that_only_looks_numeric_stays_text() {
        let (rows, _) = rows(
            b"x,y
007,02134
1234567890123456,-1234567890123456
1e5,1.50
+3,0.5
0,-2
",
        );
        let t = |s: &str| CellValue::Text(s.into());
        assert_eq!(rows[1], vec![t("007"), t("02134")]);
        assert_eq!(rows[2], vec![t("1234567890123456"), t("-1234567890123456")]);
        assert_eq!(rows[3], vec![t("1e5"), t("1.50")]);
        assert_eq!(rows[4][0], t("+3"));
        assert_eq!(rows[4][1], CellValue::Number(0.5));
        assert_eq!(rows[5], vec![CellValue::Number(0.0), CellValue::Number(-2.0)]);
    }

    #[test]
    fn a_tab_file_and_a_header_that_is_not_all_text() {
        let (rows, header) = rows(b"1\tb\n3\t4\n");
        assert!(!header);
        assert_eq!(rows[0], vec![CellValue::Number(1.0), CellValue::Text("b".into())]);
        assert!(!super::is_number("1."));
        assert!(super::is_number("0.5e-3"));
        assert!(!super::is_number("-"));
    }

    #[test]
    fn nothing_in_it_is_a_sheet_of_nothing() {
        let (rows, header) = rows(b"");
        assert!(rows.is_empty() && !header);
    }
}
