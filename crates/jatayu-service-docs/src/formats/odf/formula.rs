//! Formulas between Excel's spelling and OpenFormula's, the one `table:formula`
//! holds.
//!
//! The assistant (and the workbook it makes files from) writes formulas the
//! way Excel does: `SUM(B2:B9)`, `Sheet2!A1*2`, `'My Sheet'!A1:B2`, commas
//! between arguments. An OpenDocument spreadsheet wants `of:=SUM([.B2:.B9])`:
//! references in square brackets with a dot before the cell (`[.B2]`, and
//! `[$Sheet2.A1]` for another sheet, quoted when its name needs it),
//! semicolons between arguments, `TRUE()` for the constant, `|` between the
//! rows of an inline array. [`to_odf`] and [`from_odf`] convert between the
//! two, so a formula typed once works in LibreOffice, in Excel (which reads
//! `.ods`) and when it is read back to be changed.
//!
//! Strings (`"a,b"`) are never touched. Anything this does not understand
//! (a structured table reference, a reference into another file) is left as
//! it was written, or, reading, makes [`from_odf`] give up so the caller
//! shows the cell's value instead of a wrong formula. Function names are not
//! translated: the common ones are spelled alike in both.

/// An Excel-spelled formula (`SUM(B2:B9)`, no leading `=`) in
/// OpenFormula's spelling for `table:formula`: `of:=SUM([.B2:.B9])`.
pub fn to_odf(formula: &str) -> String {
    let formula = formula.trim_start_matches('=');
    let chars: Vec<char> = formula.chars().collect();
    let mut out = String::with_capacity(formula.len() + 16);
    let mut i = 0;
    let mut array = 0usize;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '"' => i = copy_string(&chars, i, &mut out),
            '\'' => match quoted_name(&chars, i) {
                Some((name, next)) if chars.get(next) == Some(&'!') => {
                    match reference(&chars, next + 1, Some(&name)) {
                        Some((text, end)) => {
                            out.push_str(&text);
                            i = end;
                        }
                        None => {
                            out.extend(&chars[i..=next]);
                            i = next + 1;
                        }
                    }
                }
                _ => {
                    out.push(c);
                    i += 1;
                }
            },
            '{' => {
                array += 1;
                out.push(c);
                i += 1;
            }
            '}' => {
                array = array.saturating_sub(1);
                out.push(c);
                i += 1;
            }
            ',' => {
                out.push(';');
                i += 1;
            }
            ';' if array > 0 => {
                out.push('|');
                i += 1;
            }
            '#' => i = copy_error(&chars, i, &mut out),
            c if starts_word(c) => {
                let (word, end) = read_word(&chars, i);
                let next = chars.get(end).copied();
                if next == Some('(') {
                    out.push_str(&word);
                    i = end;
                } else if next == Some('!') {
                    match reference(&chars, end + 1, Some(&word)) {
                        Some((text, stop)) => {
                            out.push_str(&text);
                            i = stop;
                        }
                        None => {
                            out.push_str(&word);
                            out.push('!');
                            i = end + 1;
                        }
                    }
                } else if let Some((text, stop)) = reference(&chars, i, None) {
                    out.push_str(&text);
                    i = stop;
                } else if word.eq_ignore_ascii_case("TRUE") || word.eq_ignore_ascii_case("FALSE") {
                    out.push_str(&word.to_ascii_uppercase());
                    out.push_str("()");
                    i = end;
                } else {
                    out.push_str(&word);
                    i = end;
                }
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    format!("of:={out}")
}

/// An OpenDocument `table:formula` back in Excel's spelling, without the
/// leading `=`. `None` for one in a namespace this does not read, or one
/// with a reference it cannot spell.
pub fn from_odf(formula: &str) -> Option<String> {
    let formula = formula.trim();
    if let Some(rest) = formula.strip_prefix("msoxl:=") {
        // Written by Excel through LibreOffice: already Excel's spelling.
        return Some(rest.to_string());
    }
    let body = formula.strip_prefix("of:=").or_else(|| formula.strip_prefix('='))?;
    let chars: Vec<char> = body.chars().collect();
    let mut out = String::with_capacity(body.len());
    let mut i = 0;
    let mut array = 0usize;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '"' => i = copy_string(&chars, i, &mut out),
            '[' => {
                let (inner, next) = bracketed(&chars, i)?;
                out.push_str(&odf_reference(&inner)?);
                i = next;
            }
            '{' => {
                array += 1;
                out.push(c);
                i += 1;
            }
            '}' => {
                array = array.saturating_sub(1);
                out.push(c);
                i += 1;
            }
            ';' => {
                out.push(',');
                i += 1;
            }
            '|' if array > 0 => {
                out.push(';');
                i += 1;
            }
            '#' => i = copy_error(&chars, i, &mut out),
            c if starts_word(c) => {
                let (word, end) = read_word(&chars, i);
                let constant =
                    word.eq_ignore_ascii_case("TRUE") || word.eq_ignore_ascii_case("FALSE");
                if constant && chars.get(end) == Some(&'(') && chars.get(end + 1) == Some(&')') {
                    out.push_str(&word.to_ascii_uppercase());
                    i = end + 2;
                } else {
                    out.push_str(&word);
                    i = end;
                }
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    Some(out)
}

// ---- scanning ---------------------------------------------------------------

fn starts_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

fn in_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '.' || c == '$'
}

/// The word that starts at `at`, and where it ends.
fn read_word(chars: &[char], at: usize) -> (String, usize) {
    let mut end = at;
    while end < chars.len() && in_word(chars[end]) {
        end += 1;
    }
    (chars[at..end].iter().collect(), end)
}

/// A string literal from its opening quote, copied whole (`""` inside it is
/// an escaped quote); returns where it ends.
fn copy_string(chars: &[char], at: usize, out: &mut String) -> usize {
    out.push('"');
    let mut i = at + 1;
    while i < chars.len() {
        out.push(chars[i]);
        if chars[i] == '"' {
            if chars.get(i + 1) == Some(&'"') {
                out.push('"');
                i += 2;
                continue;
            }
            return i + 1;
        }
        i += 1;
    }
    i
}

/// An error literal (`#REF!`, `#N/A`) copied as it stands.
fn copy_error(chars: &[char], at: usize, out: &mut String) -> usize {
    out.push('#');
    let mut i = at + 1;
    while i < chars.len() && (chars[i].is_ascii_alphanumeric() || "/?!_".contains(chars[i])) {
        let c = chars[i];
        out.push(c);
        i += 1;
        if c == '!' || c == '?' {
            break;
        }
    }
    i
}

/// A sheet name in single quotes (`''` is a quote in it), and where it ends.
fn quoted_name(chars: &[char], at: usize) -> Option<(String, usize)> {
    let mut name = String::new();
    let mut i = at + 1;
    while i < chars.len() {
        if chars[i] == '\'' {
            if chars.get(i + 1) == Some(&'\'') {
                name.push('\'');
                i += 2;
                continue;
            }
            return Some((name, i + 1));
        }
        name.push(chars[i]);
        i += 1;
    }
    None
}

/// The text of a `[...]` reference, quotes respected, and where it ends.
fn bracketed(chars: &[char], at: usize) -> Option<(String, usize)> {
    let mut inner = String::new();
    let mut quoted = false;
    let mut i = at + 1;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' {
            quoted = !quoted;
        } else if c == ']' && !quoted {
            return Some((inner, i + 1));
        }
        inner.push(c);
        i += 1;
    }
    None
}

// ---- references -------------------------------------------------------------

/// What one end of a reference is.
#[derive(PartialEq, Clone, Copy)]
enum Atom {
    Cell,
    Column,
    Row,
}

/// `$A$1`, `$A`, `$1` as which kind it is; `None` for anything else. At most
/// three letters, as no sheet has more columns than `XFD`.
fn atom_kind(text: &str) -> Option<Atom> {
    let text = text.strip_prefix('$').unwrap_or(text);
    let letters = text.bytes().take_while(u8::is_ascii_alphabetic).count();
    let rest = &text[letters..];
    let rest = if letters > 0 { rest.strip_prefix('$').unwrap_or(rest) } else { rest };
    let digits_ok =
        !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) && !rest.starts_with('0');
    match (letters, digits_ok, rest.is_empty()) {
        (1..=3, true, false) => Some(Atom::Cell),
        (1..=3, false, true) => Some(Atom::Column),
        (0, true, false) => Some(Atom::Row),
        _ => None,
    }
}

/// Whether a sheet name must be quoted: it has anything but letters, digits
/// and underscores, starts with a digit, or reads as a cell.
fn needs_quotes(name: &str) -> bool {
    name.is_empty()
        || name.starts_with(|c: char| c.is_ascii_digit())
        || !name.chars().all(|c| c.is_alphanumeric() || c == '_')
        || atom_kind(name) == Some(Atom::Cell)
}

fn quote(name: &str) -> String {
    if needs_quotes(name) { format!("'{}'", name.replace('\'', "''")) } else { name.to_string() }
}

/// A reference in Excel's spelling that starts at `at` (after any sheet and
/// `!`): a cell, a range, whole columns or whole rows, as OpenFormula's
/// `[$Sheet.A1:.B2]`. `None` when what is there is not one.
fn reference(chars: &[char], at: usize, sheet: Option<&str>) -> Option<(String, usize)> {
    let (first, end) = read_atom(chars, at)?;
    let kind = atom_kind(&first)?;
    let prefix = sheet.map(|s| format!("${}", quote(s))).unwrap_or_default();
    if kind != Atom::Cell && chars.get(end) != Some(&':') {
        return None;
    }
    if chars.get(end) == Some(&':') {
        if let Some((second, stop)) = read_atom(chars, end + 1)
            && atom_kind(&second) == Some(kind)
        {
            return Some((
                format!(
                    "[{prefix}.{}:.{}]",
                    first.to_ascii_uppercase(),
                    second.to_ascii_uppercase()
                ),
                stop,
            ));
        }
        if kind != Atom::Cell {
            return None;
        }
    }
    Some((format!("[{prefix}.{}]", first.to_ascii_uppercase()), end))
}

/// One end of a reference: a run of letters, digits and `$`. A `.` or `(`
/// right after means it was a name or a number, not a reference.
fn read_atom(chars: &[char], at: usize) -> Option<(String, usize)> {
    let mut end = at;
    while end < chars.len() && (chars[end].is_ascii_alphanumeric() || chars[end] == '$') {
        end += 1;
    }
    if end == at {
        return None;
    }
    if matches!(chars.get(end), Some('.' | '(' | '_')) {
        return None;
    }
    if chars.get(end).is_some_and(|c| c.is_alphanumeric()) {
        return None;
    }
    Some((chars[at..end].iter().collect(), end))
}

/// One `[...]` reference's inside in OpenFormula's spelling as Excel's.
fn odf_reference(inner: &str) -> Option<String> {
    let (first_sheet, first, rest) = odf_part(inner)?;
    let Some(rest) = rest else {
        return Some(qualified(first_sheet.as_deref(), &first));
    };
    let (second_sheet, second, tail) = odf_part(rest.strip_prefix(':')?)?;
    if tail.is_some() {
        return None;
    }
    if second_sheet.is_none() || second_sheet == first_sheet {
        Some(format!("{}:{}", qualified(first_sheet.as_deref(), &first), second))
    } else {
        Some(format!(
            "{}:{}",
            qualified(first_sheet.as_deref(), &first),
            qualified(second_sheet.as_deref(), &second)
        ))
    }
}

fn qualified(sheet: Option<&str>, atom: &str) -> String {
    match sheet {
        Some(sheet) => format!("{}!{atom}", quote(sheet)),
        None => atom.to_string(),
    }
}

/// What `odf_part` found: the sheet, the cell, and what is left (a `:` and
/// the range's other end).
type Part<'a> = (Option<String>, String, Option<&'a str>);

/// `$Sheet.A1` / `$'My Sheet'.A1` / `.A1`, up to a `:` that starts the
/// range's other end.
fn odf_part(text: &str) -> Option<Part<'_>> {
    let text = text.strip_prefix('$').unwrap_or(text);
    let (sheet, rest) = if let Some(rest) = text.strip_prefix('\'') {
        let mut name = String::new();
        let mut chars = rest.char_indices().peekable();
        let mut stop = None;
        while let Some((at, c)) = chars.next() {
            if c == '\'' {
                if matches!(chars.peek(), Some((_, '\''))) {
                    name.push('\'');
                    chars.next();
                    continue;
                }
                stop = Some(at + 1);
                break;
            }
            name.push(c);
        }
        let rest = rest[stop?..].strip_prefix('.')?;
        (Some(name), rest)
    } else {
        let dot = text.find('.')?;
        let name = &text[..dot];
        (if name.is_empty() { None } else { Some(name.to_string()) }, &text[dot + 1..])
    };
    let end = rest.find(':').unwrap_or(rest.len());
    let atom = &rest[..end];
    let tail = if end < rest.len() { Some(&rest[end..]) } else { None };
    if !atom.starts_with('#') {
        atom_kind(atom)?;
    }
    Some((sheet, atom.to_string(), tail))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn there(excel: &str) -> String {
        to_odf(excel)
    }

    fn back(odf: &str) -> String {
        from_odf(odf).unwrap()
    }

    /// Both directions at once: Excel's text becomes `odf`, and `odf` becomes
    /// Excel's text again.
    fn both(excel: &str, odf: &str) {
        assert_eq!(there(excel), format!("of:={odf}"), "to ODF: {excel}");
        assert_eq!(back(&format!("of:={odf}")), excel, "from ODF: {odf}");
    }

    #[test]
    fn a_cell_and_a_range() {
        both("B2", "[.B2]");
        both("SUM(B2:B9)", "SUM([.B2:.B9])");
        both("B2+C2*2", "[.B2]+[.C2]*2");
        both("AA10", "[.AA10]");
        both("XFD1048576", "[.XFD1048576]");
    }

    #[test]
    fn absolute_references_keep_their_dollars() {
        both("$A$1", "[.$A$1]");
        both("SUM($A1:B$9)", "SUM([.$A1:.B$9])");
        both("A$1/$B2", "[.A$1]/[.$B2]");
    }

    #[test]
    fn lower_case_references_are_spelled_upper_case() {
        assert_eq!(there("sum(a1:b2)"), "of:=sum([.A1:.B2])");
    }

    #[test]
    fn other_sheets() {
        both("Sheet2!A1", "[$Sheet2.A1]");
        both("Sheet2!A1:B2", "[$Sheet2.A1:.B2]");
        both("Sheet2!A1*2", "[$Sheet2.A1]*2");
        both("SUM(Sheet2!B2:B9)+1", "SUM([$Sheet2.B2:.B9])+1");
    }

    #[test]
    fn sheet_names_with_spaces_and_quotes() {
        both("'My Sheet'!A1", "[$'My Sheet'.A1]");
        both("'My Sheet'!A1:B2", "[$'My Sheet'.A1:.B2]");
        both("'It''s'!C3", "[$'It''s'.C3]");
        both("'2026'!A1", "[$'2026'.A1]");
        both("'Q1-2026'!$A$1", "[$'Q1-2026'.$A$1]");
        // A name that did not need quotes loses them.
        assert_eq!(there("'Budget'!A1"), "of:=[$Budget.A1]");
        assert_eq!(back("of:=[$'Budget'.A1]"), "Budget!A1");
        // A sheet named like a cell must stay quoted.
        both("'A1'!B2", "[$'A1'.B2]");
    }

    #[test]
    fn whole_columns_and_rows() {
        both("SUM(A:A)", "SUM([.A:.A])");
        both("SUM($B:$D)", "SUM([.$B:.$D])");
        both("SUM(2:2)", "SUM([.2:.2])");
        both("SUM(Sheet2!A:A)", "SUM([$Sheet2.A:.A])");
        both("COUNTA('My Sheet'!A:A)-1", "COUNTA([$'My Sheet'.A:.A])-1");
    }

    #[test]
    fn arguments_are_separated_by_semicolons() {
        both("IF(A1>0,\"yes\",\"no\")", "IF([.A1]>0;\"yes\";\"no\")");
        both("ROUND(A1,2)", "ROUND([.A1];2)");
        both("VLOOKUP(A2,Sheet2!A:B,2,FALSE)", "VLOOKUP([.A2];[$Sheet2.A:.B];2;FALSE())");
    }

    #[test]
    fn strings_are_left_alone() {
        both("CONCATENATE(\"a,b\",A1)", "CONCATENATE(\"a,b\";[.A1])");
        both("\"Sheet2!A1\"&B1", "\"Sheet2!A1\"&[.B1]");
        both("\"say \"\"hi, you\"\"\"&A1", "\"say \"\"hi, you\"\"\"&[.A1]");
        both("\"[.A1];x\"", "\"[.A1];x\"");
        both("IF(A1=\"A1:B2\",1,0)", "IF([.A1]=\"A1:B2\";1;0)");
    }

    #[test]
    fn nested_functions() {
        both(
            "IF(AND(A1>0,OR(B1<5,C1=\"x\")),SUM(D1:D9),AVERAGE(Sheet2!E1:E9))",
            "IF(AND([.A1]>0;OR([.B1]<5;[.C1]=\"x\"));SUM([.D1:.D9]);AVERAGE([$Sheet2.E1:.E9]))",
        );
        both("ROUND(SUM(A1:A3)/COUNT(A1:A3),2)", "ROUND(SUM([.A1:.A3])/COUNT([.A1:.A3]);2)");
    }

    #[test]
    fn function_names_that_look_like_references_stay_functions() {
        both("LOG10(A1)", "LOG10([.A1])");
        both("ATAN2(A1,B1)", "ATAN2([.A1];[.B1])");
        both("STDEV.S(A1:A9)", "STDEV.S([.A1:.A9])");
        both("DAYS360(A1,B1)", "DAYS360([.A1];[.B1])");
    }

    #[test]
    fn numbers_operators_and_percent() {
        both("1.5E+3*A1", "1.5E+3*[.A1]");
        both("A1^2-B1/3", "[.A1]^2-[.B1]/3");
        both("A1<>B1", "[.A1]<>[.B1]");
        both("A1&\" kg\"", "[.A1]&\" kg\"");
        both("A1*10%", "[.A1]*10%");
        both("-A1", "-[.A1]");
        both("SUM(2:3)", "SUM([.2:.3])");
    }

    #[test]
    fn booleans_are_functions_in_opendocument() {
        both("IF(A1,TRUE,FALSE)", "IF([.A1];TRUE();FALSE())");
        assert_eq!(back("of:=TRUE()"), "TRUE");
        // A name that merely ends in true is left alone.
        both("MYTRUE", "MYTRUE");
    }

    #[test]
    fn defined_names_and_errors_pass_through() {
        both("TaxRate*A1", "TaxRate*[.A1]");
        both("IFERROR(A1/B1,#N/A)", "IFERROR([.A1]/[.B1];#N/A)");
        both("#REF!", "#REF!");
    }

    #[test]
    fn inline_arrays_use_pipes_between_rows() {
        both("SUM({1,2;3,4})", "SUM({1;2|3;4})");
        both("MATCH(A1,{\"a\",\"b\"},0)", "MATCH([.A1];{\"a\";\"b\"};0)");
    }

    #[test]
    fn whitespace_is_kept() {
        both("SUM( A1 , B1 )", "SUM( [.A1] ; [.B1] )");
    }

    #[test]
    fn a_leading_equals_is_not_doubled() {
        assert_eq!(to_odf("=SUM(A1:A2)"), "of:=SUM([.A1:.A2])");
    }

    #[test]
    fn the_other_namespaces() {
        // Excel's own spelling, kept through LibreOffice.
        assert_eq!(from_odf("msoxl:=SUM(A1:A2)"), Some("SUM(A1:A2)".to_string()));
        // No namespace: OpenFormula.
        assert_eq!(from_odf("=SUM([.A1:.A2])"), Some("SUM(A1:A2)".to_string()));
        // Not read.
        assert_eq!(from_odf("oooc:=SUM([.A1])"), None);
        assert_eq!(from_odf("SUM([.A1])"), None);
    }

    #[test]
    fn references_that_cannot_be_spelled_give_up() {
        assert_eq!(from_odf("of:=['file.ods'#$Sheet1.A1]"), None);
        assert_eq!(from_odf("of:=[.A1"), None);
        assert_eq!(from_odf("of:=[.AAAA1]"), None);
    }

    #[test]
    fn libreoffice_spellings_read_back() {
        assert_eq!(back("of:=SUM([.B2:.B9])"), "SUM(B2:B9)");
        assert_eq!(back("of:=[Sheet2.A1]+[.A1]"), "Sheet2!A1+A1");
        assert_eq!(back("of:=SUM([$Sheet2.A1:$Sheet2.B2])"), "SUM(Sheet2!A1:B2)");
        assert_eq!(back("of:=SUM([$Sheet2.A1:$Sheet3.B2])"), "SUM(Sheet2!A1:Sheet3!B2)");
        assert_eq!(back("of:=[.A1:.B2]"), "A1:B2");
        assert_eq!(back("of:=[.#REF!]"), "#REF!");
    }

    #[test]
    fn what_is_not_a_reference_is_copied() {
        assert_eq!(there("Rate*2"), "of:=Rate*2");
        // Three letters that are not followed by a colon are a name.
        assert_eq!(there("tax*A1"), "of:=tax*[.A1]");
        // A sheet-qualified name this cannot place is copied.
        assert_eq!(there("Sheet2!Rate"), "of:=Sheet2!Rate");
    }

    #[test]
    fn a_long_formula_round_trips() {
        let excel = "SUMPRODUCT((A2:A100=\"x, y\")*(B2:B100>=$F$1)*C2:C100)/COUNTIF(A:A,\"x, y\")";
        assert_eq!(back(&there(excel)), excel);
    }
}
