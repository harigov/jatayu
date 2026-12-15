//! Number format codes (Excel's spelling: `#,##0.00`, `0%`, `"$"#,##0.00`,
//! `yyyy-mm-dd hh:mm`) and OpenDocument's number styles, in both directions.
//!
//! Neither is kept as text. A code is read into a [`Pattern`] -- the same
//! small structure an ODF `number:number-style`, `percentage-style`,
//! `currency-style`, `date-style` or `time-style` is read into -- and each
//! side is printed from it, so a code this writes comes back as the same
//! code, and a style LibreOffice wrote becomes a code Excel would accept.
//!
//! Only what is common is understood: one section; a number with grouping
//! and decimals; a percentage; text and a currency symbol (`"$"`, `[$€]`,
//! ` €`) before or after; a date and time made of year, month, day, weekday,
//! hour, minute, second and AM/PM with their separators. Anything else
//! (several sections, colours, conditions, fractions, scientific, elapsed
//! time) is not understood: [`parse`] gives `None` and the cell is written
//! as general.
//!
//! Printing is canonical, so a few spellings come back normalised: text in a
//! code is quoted unless it is only spaces, `-`, `/`, `:` or a non-ASCII
//! symbol (and `.` `,` in a date), so a bare `$` is read and printed as `"$"`.

use crate::documents::formats::package::esc;

/// A piece of text beside a number.
#[derive(Debug, Clone, PartialEq)]
pub enum Lit {
    Text(String),
    /// A currency symbol, `[$€]` in a code.
    Currency(String),
}

/// A number: what comes before it, how its digits are laid out, what after.
#[derive(Debug, Clone, PartialEq)]
pub struct Number {
    pub prefix: Vec<Lit>,
    pub grouping: bool,
    /// Digits before the point that are always shown (at least one).
    pub int_digits: usize,
    pub decimals: usize,
    /// Decimals that are always shown; the rest (`#`) only when needed.
    pub min_decimals: usize,
    pub percent: bool,
    pub suffix: Vec<Lit>,
}

/// One piece of a date or time pattern.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Year { long: bool },
    Month { long: bool, text: bool },
    Day { long: bool },
    Weekday { long: bool },
    Hour { long: bool },
    Minute { long: bool },
    Second { long: bool },
    AmPm,
    Text(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pattern {
    Number(Number),
    Date(Vec<Part>),
}

impl Pattern {
    /// Whether this shows a date or a time, not a plain number.
    #[cfg(test)]
    pub fn is_date(&self) -> bool {
        matches!(self, Pattern::Date(_))
    }
}

// ---- Excel's code -> a pattern ----------------------------------------------

/// A format code read into a [`Pattern`]; `None` if it is not one this
/// understands.
pub fn parse(code: &str) -> Option<Pattern> {
    let code = code.trim();
    if code.is_empty() || code.eq_ignore_ascii_case("general") {
        return None;
    }
    parse_number(code).map(Pattern::Number).or_else(|| parse_date(code).map(Pattern::Date))
}

/// Text that may stand bare in a number code.
fn bare_in_number(c: char) -> bool {
    matches!(c, ' ' | '-' | '/' | ':') || (!c.is_ascii() && !c.is_alphanumeric())
}

/// What may be written bare in a code but is read back quoted.
fn readable_bare(c: char) -> bool {
    bare_in_number(c) || "+$()!^&'~{}<>=".contains(c)
}

/// A piece of quoted or escaped or currency text at `chars[i]`, if there is
/// one: what it is and where it ends.
fn quoted(chars: &[char], i: usize) -> Option<Option<(Lit, usize)>> {
    match chars[i] {
        '"' => {
            let close = chars[i + 1..].iter().position(|&c| c == '"')? + i + 1;
            Some(Some((Lit::Text(chars[i + 1..close].iter().collect()), close + 1)))
        }
        '\\' => {
            let c = *chars.get(i + 1)?;
            Some(Some((Lit::Text(c.to_string()), i + 2)))
        }
        '[' => {
            if chars.get(i + 1) != Some(&'$') {
                return Some(None);
            }
            let close = chars[i + 2..].iter().position(|&c| c == ']')? + i + 2;
            let inside: String = chars[i + 2..close].iter().collect();
            let symbol = inside.split('-').next().unwrap_or_default().to_string();
            if symbol.is_empty() {
                return Some(None);
            }
            Some(Some((Lit::Currency(symbol), close + 1)))
        }
        _ => None,
    }
}

fn push_lit(list: &mut Vec<Lit>, lit: Lit) {
    if let (Lit::Text(add), Some(Lit::Text(last))) = (&lit, list.last_mut()) {
        last.push_str(add);
        return;
    }
    list.push(lit);
}

fn parse_number(code: &str) -> Option<Number> {
    let chars: Vec<char> = code.chars().collect();
    let mut i = 0;
    let mut prefix = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        if matches!(c, '#' | '0' | ',' | '.') {
            break;
        }
        match quoted(&chars, i) {
            Some(Some((lit, next))) => {
                push_lit(&mut prefix, lit);
                i = next;
            }
            Some(None) => return None,
            None if readable_bare(c) => {
                push_lit(&mut prefix, Lit::Text(c.to_string()));
                i += 1;
            }
            None => return None,
        }
    }
    let start = i;
    while i < chars.len() && matches!(chars[i], '#' | '0' | ',') {
        i += 1;
    }
    let int: String = chars[start..i].iter().collect();
    let mut frac = String::new();
    if chars.get(i) == Some(&'.') {
        i += 1;
        let from = i;
        while i < chars.len() && matches!(chars[i], '#' | '0') {
            i += 1;
        }
        frac = chars[from..i].iter().collect();
        if frac.is_empty() {
            return None;
        }
    }
    // The integer part: `0`s, or `#,##0` with one comma and `0`s at the end.
    let grouping = int.contains(',');
    if int.matches(',').count() > 1 {
        return None;
    }
    let digits: String = int.chars().filter(|&c| c != ',').collect();
    let zeros = digits.chars().rev().take_while(|&c| c == '0').count();
    let hashes = digits.len() - zeros;
    if zeros == 0 || (digits[..hashes]).contains('0') || (!grouping && hashes > 0) {
        return None;
    }
    if grouping && (hashes == 0 || int.starts_with(',') || int.ends_with(',')) {
        return None;
    }
    let decimals = frac.len();
    let min_decimals = frac.chars().take_while(|&c| c == '0').count();
    if frac[min_decimals..].contains('0') {
        return None;
    }
    let mut percent = false;
    let mut suffix = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        if c == '%' && !percent && suffix.is_empty() {
            percent = true;
            i += 1;
            continue;
        }
        match quoted(&chars, i) {
            Some(Some((lit, next))) => {
                push_lit(&mut suffix, lit);
                i = next;
            }
            Some(None) => return None,
            None if readable_bare(c) => {
                push_lit(&mut suffix, Lit::Text(c.to_string()));
                i += 1;
            }
            None => return None,
        }
    }
    let currency = prefix.iter().chain(&suffix).any(|l| matches!(l, Lit::Currency(_)));
    if percent && currency {
        return None;
    }
    Some(Number { prefix, grouping, int_digits: zeros, decimals, min_decimals, percent, suffix })
}

/// A token of a date code before `m` is told apart as month or minute.
#[derive(Debug, Clone, PartialEq)]
enum Raw {
    Y(usize),
    M(usize),
    D(usize),
    H(usize),
    S(usize),
    AmPm,
    Text(String),
}

fn parse_date(code: &str) -> Option<Vec<Part>> {
    let chars: Vec<char> = code.chars().collect();
    let mut raw: Vec<Raw> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i].to_ascii_lowercase();
        if matches!(c, 'y' | 'm' | 'd' | 'h' | 's') {
            let mut n = 0;
            while i < chars.len() && chars[i].to_ascii_lowercase() == c {
                n += 1;
                i += 1;
            }
            raw.push(match c {
                'y' => Raw::Y(n),
                'm' => Raw::M(n),
                'd' => Raw::D(n),
                'h' => Raw::H(n),
                _ => Raw::S(n),
            });
            continue;
        }
        if chars[i..].iter().take(5).collect::<String>().eq_ignore_ascii_case("AM/PM") {
            raw.push(Raw::AmPm);
            i += 5;
            continue;
        }
        match quoted(&chars, i) {
            Some(Some((Lit::Text(text), next))) => {
                raw.push(Raw::Text(text));
                i = next;
            }
            Some(_) => return None,
            None if bare_in_number(chars[i]) || matches!(chars[i], '.' | ',') => {
                raw.push(Raw::Text(chars[i].to_string()));
                i += 1;
            }
            None => return None,
        }
    }
    // `m` is a minute straight after an hour or straight before a second.
    let mut parts: Vec<Part> = Vec::new();
    let significant: Vec<usize> =
        (0..raw.len()).filter(|&k| !matches!(raw[k], Raw::Text(_))).collect();
    for (k, token) in raw.iter().enumerate() {
        let part = match token {
            Raw::Y(2) => Part::Year { long: false },
            Raw::Y(4) => Part::Year { long: true },
            Raw::Y(_) => return None,
            Raw::D(1) => Part::Day { long: false },
            Raw::D(2) => Part::Day { long: true },
            Raw::D(3) => Part::Weekday { long: false },
            Raw::D(4) => Part::Weekday { long: true },
            Raw::D(_) => return None,
            Raw::H(1) => Part::Hour { long: false },
            Raw::H(2) => Part::Hour { long: true },
            Raw::H(_) => return None,
            Raw::S(1) => Part::Second { long: false },
            Raw::S(2) => Part::Second { long: true },
            Raw::S(_) => return None,
            Raw::AmPm => Part::AmPm,
            Raw::Text(text) => {
                match parts.last_mut() {
                    Some(Part::Text(last)) => last.push_str(text),
                    _ => parts.push(Part::Text(text.clone())),
                }
                continue;
            }
            Raw::M(n) => {
                let at = significant.iter().position(|&s| s == k)?;
                let after_hour = at > 0 && matches!(raw[significant[at - 1]], Raw::H(_));
                let before_second =
                    significant.get(at + 1).is_some_and(|&s| matches!(raw[s], Raw::S(_)));
                if after_hour || before_second {
                    match n {
                        1 => Part::Minute { long: false },
                        2 => Part::Minute { long: true },
                        _ => return None,
                    }
                } else {
                    match n {
                        1 => Part::Month { long: false, text: false },
                        2 => Part::Month { long: true, text: false },
                        3 => Part::Month { long: false, text: true },
                        4 => Part::Month { long: true, text: true },
                        _ => return None,
                    }
                }
            }
        };
        parts.push(part);
    }
    if parts.iter().all(|p| matches!(p, Part::Text(_) | Part::AmPm)) {
        return None;
    }
    Some(parts)
}

// ---- a pattern -> Excel's code ----------------------------------------------

/// The code for `pattern`.
pub fn print(pattern: &Pattern) -> String {
    match pattern {
        Pattern::Number(n) => {
            let mut out = String::new();
            lits(&n.prefix, &mut out);
            if n.grouping {
                out.push_str("#,##");
                out.push_str(&"0".repeat(n.int_digits.max(1)));
            } else {
                out.push_str(&"0".repeat(n.int_digits.max(1)));
            }
            if n.decimals > 0 {
                out.push('.');
                let min = n.min_decimals.min(n.decimals);
                out.push_str(&"0".repeat(min));
                out.push_str(&"#".repeat(n.decimals - min));
            }
            if n.percent {
                out.push('%');
            }
            lits(&n.suffix, &mut out);
            out
        }
        Pattern::Date(parts) => {
            let mut out = String::new();
            for part in parts {
                match part {
                    Part::Year { long } => out.push_str(if *long { "yyyy" } else { "yy" }),
                    Part::Month { long, text } => out.push_str(match (long, text) {
                        (false, false) => "m",
                        (true, false) => "mm",
                        (false, true) => "mmm",
                        (true, true) => "mmmm",
                    }),
                    Part::Day { long } => out.push_str(if *long { "dd" } else { "d" }),
                    Part::Weekday { long } => out.push_str(if *long { "dddd" } else { "ddd" }),
                    Part::Hour { long } => out.push_str(if *long { "hh" } else { "h" }),
                    Part::Minute { long } => out.push_str(if *long { "mm" } else { "m" }),
                    Part::Second { long } => out.push_str(if *long { "ss" } else { "s" }),
                    Part::AmPm => out.push_str("AM/PM"),
                    Part::Text(text) => text_run(text, &mut out, true),
                }
            }
            out
        }
    }
}

fn lits(list: &[Lit], out: &mut String) {
    for lit in list {
        match lit {
            Lit::Text(text) => text_run(text, out, false),
            Lit::Currency(symbol) => {
                out.push_str("[$");
                out.push_str(symbol);
                out.push(']');
            }
        }
    }
}

/// Text in a code: what comes before the first and after the last character
/// that cannot stand bare is written bare where it can, and everything
/// between them is quoted whole.
fn text_run(text: &str, out: &mut String, date: bool) {
    let bare = |c: char| bare_in_number(c) || (date && matches!(c, '.' | ','));
    let chars: Vec<char> = text.chars().collect();
    let Some(first) = chars.iter().position(|&c| !bare(c)) else {
        out.push_str(text);
        return;
    };
    let last = chars.iter().rposition(|&c| !bare(c)).unwrap_or(first);
    out.extend(&chars[..first]);
    out.push('"');
    out.extend(chars[first..=last].iter().filter(|&&c| c != '"'));
    out.push('"');
    out.extend(&chars[last + 1..]);
}

// ---- a pattern -> an OpenDocument number style ------------------------------

/// The `number:*-style` element called `name` for `pattern`.
pub fn style_xml(name: &str, pattern: &Pattern) -> String {
    let name = esc(name);
    match pattern {
        Pattern::Number(n) => {
            let tag = if n.percent {
                "percentage-style"
            } else if n.prefix.iter().chain(&n.suffix).any(|l| matches!(l, Lit::Currency(_))) {
                "currency-style"
            } else {
                "number-style"
            };
            let mut inner = String::new();
            lits_xml(&n.prefix, &mut inner);
            let min = if n.min_decimals < n.decimals {
                format!(" number:min-decimal-places=\"{}\"", n.min_decimals)
            } else {
                String::new()
            };
            inner.push_str(&format!(
                "<number:number number:decimal-places=\"{}\"{min} \
                 number:min-integer-digits=\"{}\"{}/>",
                n.decimals,
                n.int_digits.max(1),
                if n.grouping { " number:grouping=\"true\"" } else { "" }
            ));
            if n.percent {
                inner.push_str("<number:text>%</number:text>");
            }
            lits_xml(&n.suffix, &mut inner);
            format!("<number:{tag} style:name=\"{name}\">{inner}</number:{tag}>")
        }
        Pattern::Date(parts) => {
            let tag = if parts.iter().any(|p| {
                matches!(
                    p,
                    Part::Year { .. }
                        | Part::Month { .. }
                        | Part::Day { .. }
                        | Part::Weekday { .. }
                )
            }) {
                "date-style"
            } else {
                "time-style"
            };
            let mut inner = String::new();
            for part in parts {
                let style = |long: bool| if long { " number:style=\"long\"" } else { "" };
                match part {
                    Part::Year { long } => {
                        inner.push_str(&format!("<number:year{}/>", style(*long)))
                    }
                    Part::Month { long, text } => inner.push_str(&format!(
                        "<number:month{}{}/>",
                        if *text { " number:textual=\"true\"" } else { "" },
                        style(*long)
                    )),
                    Part::Day { long } => inner.push_str(&format!("<number:day{}/>", style(*long))),
                    Part::Weekday { long } => {
                        inner.push_str(&format!("<number:day-of-week{}/>", style(*long)))
                    }
                    Part::Hour { long } => {
                        inner.push_str(&format!("<number:hours{}/>", style(*long)))
                    }
                    Part::Minute { long } => {
                        inner.push_str(&format!("<number:minutes{}/>", style(*long)))
                    }
                    Part::Second { long } => {
                        inner.push_str(&format!("<number:seconds{}/>", style(*long)))
                    }
                    Part::AmPm => inner.push_str("<number:am-pm/>"),
                    Part::Text(text) => {
                        inner.push_str(&format!("<number:text>{}</number:text>", esc(text)))
                    }
                }
            }
            format!("<number:{tag} style:name=\"{name}\">{inner}</number:{tag}>")
        }
    }
}

fn lits_xml(list: &[Lit], out: &mut String) {
    for lit in list {
        match lit {
            Lit::Text(text) => out.push_str(&format!("<number:text>{}</number:text>", esc(text))),
            Lit::Currency(symbol) => out.push_str(&format!(
                "<number:currency-symbol>{}</number:currency-symbol>",
                esc(symbol)
            )),
        }
    }
}

// ---- an OpenDocument number style -> a pattern ------------------------------

fn named<'a>(node: &roxmltree::Node<'a, '_>) -> &'a str {
    node.tag_name().name()
}

fn flag(node: &roxmltree::Node<'_, '_>, name: &str) -> Option<bool> {
    node.attributes().find(|a| a.name() == name).map(|a| a.value() == "true")
}

fn text_of(node: &roxmltree::Node<'_, '_>) -> String {
    node.descendants().filter(|n| n.is_text()).filter_map(|n| n.text()).collect()
}

/// A `number:*-style` element read into a [`Pattern`]; `None` for one this
/// does not understand.
pub fn from_style(style: roxmltree::Node<'_, '_>) -> Option<Pattern> {
    let kind = named(&style);
    match kind {
        "number-style" | "percentage-style" | "currency-style" => {
            let mut prefix = Vec::new();
            let mut suffix = Vec::new();
            let mut number: Option<(usize, usize, usize, bool)> = None;
            let percent = kind == "percentage-style";
            let mut first_after = true;
            for child in style.children().filter(|n| n.is_element()) {
                let after = number.is_some();
                match named(&child) {
                    "text" => {
                        let mut text = text_of(&child);
                        if after
                            && std::mem::take(&mut first_after)
                            && percent
                            && let Some(rest) = text.strip_prefix('%')
                        {
                            text = rest.to_string();
                        }
                        if !text.is_empty() {
                            push_lit(
                                if after { &mut suffix } else { &mut prefix },
                                Lit::Text(text),
                            );
                        }
                    }
                    "currency-symbol" => push_lit(
                        if after { &mut suffix } else { &mut prefix },
                        Lit::Currency(text_of(&child)),
                    ),
                    "number" => {
                        if after || child.children().any(|n| n.is_element()) {
                            return None;
                        }
                        let get = |name: &str| {
                            child
                                .attributes()
                                .find(|a| a.name() == name)
                                .and_then(|a| a.value().parse::<usize>().ok())
                        };
                        let decimals = get("decimal-places")?;
                        let min_decimals = get("min-decimal-places").unwrap_or(decimals);
                        let int_digits = get("min-integer-digits").unwrap_or(1).max(1);
                        let grouping = flag(&child, "grouping").unwrap_or(false);
                        number = Some((int_digits, decimals, min_decimals.min(decimals), grouping));
                    }
                    "map" | "text-properties" => {}
                    _ => return None,
                }
            }
            let (int_digits, decimals, min_decimals, grouping) = number?;
            Some(Pattern::Number(Number {
                prefix,
                grouping,
                int_digits,
                decimals,
                min_decimals,
                percent,
                suffix,
            }))
        }
        "date-style" | "time-style" => {
            let mut parts: Vec<Part> = Vec::new();
            for child in style.children().filter(|n| n.is_element()) {
                let long = child
                    .attributes()
                    .find(|a| a.name() == "style")
                    .is_some_and(|a| a.value() == "long");
                let part = match named(&child) {
                    "year" => Part::Year { long },
                    "month" => Part::Month { long, text: flag(&child, "textual").unwrap_or(false) },
                    "day" => Part::Day { long },
                    "day-of-week" => Part::Weekday { long },
                    "hours" => Part::Hour { long },
                    "minutes" => Part::Minute { long },
                    "seconds" => {
                        let places = child.attributes().find(|a| a.name() == "decimal-places");
                        if places.is_some_and(|a| a.value() != "0") {
                            return None;
                        }
                        Part::Second { long }
                    }
                    "am-pm" => Part::AmPm,
                    "text" => {
                        let text = text_of(&child);
                        match parts.last_mut() {
                            Some(Part::Text(last)) => last.push_str(&text),
                            _ => parts.push(Part::Text(text)),
                        }
                        continue;
                    }
                    "text-properties" | "map" => continue,
                    _ => return None,
                };
                parts.push(part);
            }
            if flag(&style, "truncate-on-overflow") == Some(false) {
                return None;
            }
            if parts.iter().all(|p| matches!(p, Part::Text(_) | Part::AmPm)) {
                return None;
            }
            Some(Pattern::Date(parts))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(code: &str) {
        let pattern = parse(code).unwrap_or_else(|| panic!("{code} not understood"));
        assert_eq!(print(&pattern), code);
    }

    fn style_of(pattern: &Pattern) -> Pattern {
        let xml =
            format!("<r xmlns:number=\"n\" xmlns:style=\"s\">{}</r>", style_xml("N1", pattern));
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let node = doc.root_element().first_element_child().unwrap();
        from_style(node).unwrap()
    }

    #[test]
    fn the_named_formats_are_understood_and_come_back_exactly() {
        for (_, code) in jatayu_core::authoring::NAMED_FORMATS {
            same(code);
            let pattern = parse(code).unwrap();
            assert_eq!(print(&style_of(&pattern)), *code);
        }
    }

    #[test]
    fn numbers_decimals_and_currency_come_back_exactly() {
        for code in [
            "0",
            "00",
            "0.00",
            "0.0#",
            "#,##0",
            "#,##0.00",
            "0.00%",
            "\"$\"#,##0.00",
            "\"$\"#,##0",
            "[$€]#,##0.00",
            "[$£]#,##0.00",
            "#,##0.00 €",
            "#,##0.00 \"kg\"",
            "0.0% \"of total\"",
            "\"EUR\" #,##0.00",
            "-#,##0.00",
            "\"Q\"0",
        ] {
            same(code);
            let pattern = parse(code).unwrap();
            assert_eq!(print(&style_of(&pattern)), code, "{code}");
        }
    }

    #[test]
    fn dates_and_times_come_back_exactly() {
        for code in [
            "yyyy-mm-dd",
            "yyyy-mm-dd hh:mm",
            "yyyy-mm-dd hh:mm:ss",
            "dd/mm/yyyy",
            "mm/dd/yy",
            "d mmm yyyy",
            "dddd, d mmmm yyyy",
            "dd.mm.yyyy",
            "hh:mm",
            "h:mm AM/PM",
            "h:mm:ss",
            "mmm yy",
            "yyyy-mm-dd\"T\"hh:mm",
            "mm",
        ] {
            same(code);
            let pattern = parse(code).unwrap();
            assert!(pattern.is_date());
            assert_eq!(print(&style_of(&pattern)), code, "{code}");
        }
    }

    #[test]
    fn m_is_a_minute_next_to_hours_and_seconds_and_a_month_elsewhere() {
        let Some(Pattern::Date(parts)) = parse("hh:mm") else { panic!() };
        assert!(parts.contains(&Part::Minute { long: true }));
        let Some(Pattern::Date(parts)) = parse("mm:ss") else { panic!() };
        assert!(parts.contains(&Part::Minute { long: true }));
        let Some(Pattern::Date(parts)) = parse("mm-dd") else { panic!() };
        assert!(parts.contains(&Part::Month { long: true, text: false }));
    }

    #[test]
    fn spellings_are_normalised() {
        assert_eq!(print(&parse("$#,##0.00").unwrap()), "\"$\"#,##0.00");
        assert_eq!(print(&parse("YYYY-MM-DD").unwrap()), "yyyy-mm-dd");
        assert_eq!(print(&parse("#,##0.00\\ \"x\"").unwrap()), "#,##0.00 \"x\"");
        assert_eq!(print(&parse("[$€-407]#,##0.00").unwrap()), "[$€]#,##0.00");
        assert_eq!(print(&parse("yyyy-mm-dd\\Thh:mm").unwrap()), "yyyy-mm-dd\"T\"hh:mm");
        assert_eq!(print(&parse("0 \"EUR \"").unwrap()), "0 \"EUR\" ");
    }

    #[test]
    fn what_is_not_understood_is_none() {
        for code in [
            "",
            "General",
            "@",
            "0.00E+00",
            "# ?/?",
            "0;-0",
            "[Red]0",
            "#,##0.00_);(#,##0.00)",
            "[h]:mm",
            "0.00,",
            "hh:mm:ss.00",
            "0.",
            "abc",
            "[$€]0%",
        ] {
            assert_eq!(parse(code), None, "{code}");
        }
    }

    #[test]
    fn a_style_from_libreoffice_reads_without_our_names() {
        let xml = r#"<r xmlns:number="n" xmlns:style="s">
          <number:number-style style:name="N10"><number:number number:decimal-places="2" number:min-integer-digits="1" number:grouping="true"/></number:number-style>
          <number:currency-style style:name="N11"><number:currency-symbol number:language="en" number:country="US">$</number:currency-symbol><number:number number:decimal-places="2" number:min-integer-digits="1" number:grouping="true"/></number:currency-style>
          <number:number-style style:name="N12"><number:number number:min-integer-digits="1"/></number:number-style>
        </r>"#;
        let doc = roxmltree::Document::parse(xml).unwrap();
        let styles: Vec<_> = doc.root_element().children().filter(|n| n.is_element()).collect();
        assert_eq!(print(&from_style(styles[0]).unwrap()), "#,##0.00");
        assert_eq!(print(&from_style(styles[1]).unwrap()), "[$$]#,##0.00");
        // No decimal places named: "general".
        assert!(from_style(styles[2]).is_none());
    }
}
