//! Rows and columns, and lists: CSV, TSV, Anki's text export, and what
//! somebody pastes.
//!
//! Which of these a text is, is worked out from the text. Anki's own export
//! says in its first lines; lines of `Q:` and `A:` are plain to see; a table
//! has the same number of columns in most of its rows; and what is left is a
//! list, a term and its meaning on a line.

use std::collections::{BTreeSet, HashMap};

use super::collection::{MAX_WORDS, TOO_MUCH, into_decks, is_blank, leave_out, short, weight};
use super::side;
use super::{Columns, Deck, DeckCard, DeckKind, LeftOutKind, Schedule, Side, Table};
use crate::formats::ParseError;

const MAX_ROWS: usize = 200_000;
const MAX_COLUMNS: usize = 100;
const NO_CARDS: &str = "There are no cards in this that Jatayu can tell apart. Put each on a line \
     of its own, with a tab between the question and the answer.";

/// What stands between a term and its meaning on a line of a list.
const DASHES: [&str; 4] = [" - ", " – ", " — ", " = "];

type Rows = Vec<Vec<String>>;

/// What the first lines of Anki's own export say. Columns are counted from 0.
#[derive(Default)]
struct Header {
    separator: Option<char>,
    html: bool,
    tags: Option<usize>,
    guid: Option<usize>,
    notetype: Option<usize>,
    deck: Option<usize>,
    /// `#deck:`, the deck of every row.
    deck_name: String,
    /// `#tags:`, the tags of every row.
    every: Vec<String>,
    columns: Option<String>,
}

pub(super) fn read(text: &str, columns: Option<Columns>) -> Result<Deck, ParseError> {
    let text = text.trim_start_matches('\u{feff}');
    let (header, body) = header(text);
    let (kind, rows) = if let Some(header) = &header {
        let separator = header.separator.unwrap_or_else(|| {
            if body.contains('\t') {
                '\t'
            } else if body.contains(';') {
                ';'
            } else {
                ','
            }
        });
        (DeckKind::Table, records(body, separator))
    } else if let Some(pairs) = questions(body) {
        (DeckKind::List, pairs)
    } else if let Some(rows) = delimited(body) {
        (DeckKind::Table, rows)
    } else {
        (DeckKind::List, list(body).ok_or_else(|| ParseError(NO_CARDS.into()))?)
    };
    cards(kind, rows, columns, header)
}

fn header(text: &str) -> (Option<Header>, &str) {
    let mut header = Header::default();
    let mut known = false;
    let mut body = text;
    while body.starts_with('#') {
        let (line, rest) = body.split_once('\n').unwrap_or((body, ""));
        body = rest;
        let Some((key, value)) = line[1..].trim_end_matches(['\r']).split_once(':') else {
            continue;
        };
        let column = || value.trim().parse::<usize>().ok().and_then(|n| n.checked_sub(1));
        match key.trim().to_ascii_lowercase().as_str() {
            "separator" => header.separator = separator(value),
            "html" => header.html = value.trim().eq_ignore_ascii_case("true"),
            "tags column" => header.tags = column(),
            "guid column" => header.guid = column(),
            "notetype column" => header.notetype = column(),
            "deck column" => header.deck = column(),
            "deck" => header.deck_name = value.trim().to_string(),
            "tags" => header.every = value.split_whitespace().map(str::to_string).collect(),
            "columns" => header.columns = Some(value.to_string()),
            "notetype" => {}
            // What a later Anki may add, or a comment of somebody's own.
            _ => continue,
        }
        known = true;
    }
    if known { (Some(header), body) } else { (None, text) }
}

fn separator(value: &str) -> Option<char> {
    Some(match value.trim().to_ascii_lowercase().as_str() {
        "tab" => '\t',
        "comma" => ',',
        "semicolon" => ';',
        "pipe" => '|',
        "colon" => ':',
        "space" => ' ',
        // The character itself, which may be a tab or a space.
        _ => value.chars().next()?,
    })
}

/// The rows of delimited text. A field may be quoted, with a quote in it
/// written twice and line breaks kept. A quote that is never closed is a
/// quote, not the start of the rest of the file. Blank rows are left out.
fn records(text: &str, separator: char) -> Rows {
    // Where the last run of an odd number of quotes starts: past it, no
    // quoted field can end.
    let mut last_close = None;
    let mut run = (0, 0);
    for (at, byte) in text.bytes().chain([b' ']).enumerate() {
        if byte == b'"' {
            if run.1 == 0 {
                run.0 = at;
            }
            run.1 += 1;
        } else {
            if run.1 % 2 == 1 {
                last_close = Some(run.0);
            }
            run.1 = 0;
        }
    }

    let mut rows: Rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let (mut quoted, mut start) = (false, true);
    let mut chars = text.char_indices().peekable();
    while rows.len() < MAX_ROWS {
        let next = chars.next();
        match next {
            Some((_, '"')) if quoted => {
                if chars.next_if(|&(_, c)| c == '"').is_some() {
                    field.push('"');
                } else {
                    quoted = false;
                }
            }
            Some((_, ch)) if quoted => field.push(ch),
            Some((at, '"'))
                if start
                    && (text[at..].bytes().take_while(|&b| b == b'"').count() % 2 == 0
                        || last_close.is_some_and(|close| close > at)) =>
            {
                (quoted, start) = (true, false);
            }
            Some((_, ch)) if ch == separator => {
                if row.len() < MAX_COLUMNS {
                    row.push(std::mem::take(&mut field));
                }
                field.clear();
                start = true;
            }
            Some((_, '\r')) if chars.peek().is_some_and(|&(_, c)| c == '\n') => {}
            Some((_, '\n' | '\r')) | None => {
                if row.len() < MAX_COLUMNS {
                    row.push(std::mem::take(&mut field));
                }
                field.clear();
                if row.iter().any(|cell| !cell.trim().is_empty()) {
                    rows.push(std::mem::take(&mut row));
                }
                row.clear();
                start = true;
                if next.is_none() {
                    break;
                }
            }
            Some((_, ch)) => {
                field.push(ch);
                start = false;
            }
        }
    }
    rows
}

/// The share of `rows` that have the most usual number of columns, when that
/// is two or more and four rows in five have it.
fn evenness(rows: &Rows) -> Option<f64> {
    let mut counts: HashMap<usize, usize> = HashMap::new();
    for row in rows {
        *counts.entry(row.len()).or_default() += 1;
    }
    let (_, most) = counts.into_iter().filter(|&(n, _)| n >= 2).max_by_key(|&(_, m)| m)?;
    let share = most as f64 / rows.len() as f64;
    (share >= 0.8).then_some(share)
}

/// `text` as a table: tabs first, else whichever of the comma and the
/// semicolon splits it more evenly.
fn delimited(text: &str) -> Option<Rows> {
    let tabbed = records(text, '\t');
    if evenness(&tabbed).is_some() {
        return Some(tabbed);
    }
    let lines = || text.lines().filter(|line| !line.trim().is_empty());
    // Where both split it as evenly, the one that comes first is meant.
    let mut separators = [';', ','];
    separators.sort_by_key(|&separator| std::cmp::Reverse(text.find(separator)));
    separators
        .into_iter()
        .filter(|&separator| {
            // "hello - hi, hey" is a list whose meanings have commas in them.
            let dashed = lines()
                .filter(|line| {
                    let head = line.split(separator).next().unwrap_or(line);
                    DASHES.iter().any(|dash| head.contains(dash))
                })
                .count();
            dashed * 5 < lines().count() * 4
        })
        .filter_map(|separator| {
            let rows = records(text, separator);
            Some((evenness(&rows)?, rows))
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, rows)| rows)
}

/// Pairs of `Q: …` and `A: …` lines, each running on to the next.
fn questions(text: &str) -> Option<Rows> {
    fn after(line: &str, letter: char) -> Option<&str> {
        let mut chars = line.chars();
        let first = chars.next()?.eq_ignore_ascii_case(&letter);
        chars.as_str().strip_prefix(':').filter(|_| first).map(str::trim)
    }
    let first = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    after(first, 'q')?;
    let mut pairs: Rows = Vec::new();
    let mut answering = false;
    for line in text.lines().map(str::trim) {
        if let Some(question) = after(line, 'q') {
            if pairs.len() == MAX_ROWS {
                break;
            }
            pairs.push(vec![question.to_string(), String::new()]);
            answering = false;
        } else if let Some(answer) = after(line, 'a').filter(|_| !answering) {
            if let Some(pair) = pairs.last_mut() {
                pair[1] = answer.to_string();
                answering = true;
            }
        } else if !line.is_empty()
            && let Some(pair) = pairs.last_mut()
        {
            let cell = &mut pair[usize::from(answering)];
            if !cell.is_empty() {
                cell.push('\n');
            }
            cell.push_str(line);
        }
    }
    let answered = pairs.iter().filter(|pair| !pair[1].is_empty()).count();
    (answered * 2 > pairs.len()).then_some(pairs)
}

/// A line without the bullet or the number it starts with.
fn unbulleted(line: &str) -> &str {
    if let Some(rest) = ["- ", "* ", "• ", "+ ", "· "].iter().find_map(|b| line.strip_prefix(b))
    {
        return rest.trim_start();
    }
    let digits = line.trim_start_matches(|c: char| c.is_ascii_digit());
    if digits.len() < line.len()
        && let Some(rest) = digits.strip_prefix(". ").or_else(|| digits.strip_prefix(") "))
    {
        return rest.trim_start();
    }
    line
}

/// A term and its meaning on each line, when most lines have both.
fn list(text: &str) -> Option<Rows> {
    let mut rows = Vec::new();
    let mut pairs = 0;
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()).take(MAX_ROWS) {
        let line = unbulleted(line);
        let split = ["\t", ": "]
            .iter()
            .chain(&DASHES)
            .filter_map(|mark| line.find(mark).map(|at| (at, mark.len())))
            .min()
            .map(|(at, length)| (line[..at].trim(), line[at + length..].trim()))
            .filter(|(term, meaning)| {
                !term.is_empty() && !meaning.is_empty() && term.chars().count() <= 100
            });
        match split {
            Some((term, meaning)) => {
                pairs += 1;
                rows.push(vec![term.to_string(), meaning.to_string()]);
            }
            None => rows.push(vec![line.to_string()]),
        }
    }
    (pairs * 2 > rows.len()).then_some(rows)
}

/// Which columns a row of names speaks of, when it names a front and a back.
fn named(row: &[String]) -> Option<Columns> {
    let find = |names: &[&str]| {
        let at =
            row.iter().position(|cell| names.contains(&cell.trim().to_lowercase().as_str()))?;
        u32::try_from(at).ok()
    };
    Some(Columns {
        front: find(&["front", "question", "term", "word", "prompt"])?,
        back: find(&["back", "answer", "definition", "meaning", "translation", "response"])?,
        tags: find(&["tags", "tag"]),
    })
}

/// The columns Anki's export means: the first two that are fields.
fn exported(header: &Header) -> Columns {
    let names: Option<Vec<String>> = header.columns.as_deref().map(|line| {
        let separator = header.separator.unwrap_or('\t');
        line.split(separator).map(str::to_string).collect()
    });
    let tags = header.tags.and_then(|n| u32::try_from(n).ok());
    if let Some(columns) = names.as_deref().and_then(named) {
        return Columns { tags: tags.or(columns.tags), ..columns };
    }
    let special = [header.guid, header.notetype, header.deck, header.tags];
    let mut fields = (0..).filter(|&n: &u32| !special.contains(&Some(n as usize)));
    let mut field = || fields.next().unwrap_or(0);
    Columns { front: field(), back: field(), tags }
}

fn cards(
    kind: DeckKind,
    rows: Rows,
    chosen: Option<Columns>,
    header: Option<Header>,
) -> Result<Deck, ParseError> {
    let preview: Rows = rows
        .iter()
        .take(5)
        .map(|row| row.iter().map(|cell| cell.chars().take(200).collect()).collect())
        .collect();
    let (columns, skip) = match &header {
        Some(header) => (exported(header), 0),
        None => match rows.first().and_then(|row| named(row)) {
            Some(columns) => (columns, 1),
            None => (Columns { front: 0, back: 1, tags: None }, 0),
        },
    };
    let columns = chosen.unwrap_or(columns);
    let header_given = header.is_some();
    let header = header.unwrap_or_default();

    let (mut half, mut blank) = (0, 0);
    let (mut missing, mut remote, mut other) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    let mut built = Vec::new();
    let mut held = 0;
    for row in rows.iter().skip(skip) {
        let cell = |at: usize| row.get(at).map_or("", |cell| cell.trim());
        let front = cell(columns.front as usize);
        let back = cell(columns.back as usize);
        if front.is_empty() || back.is_empty() {
            half += usize::from(!(front.is_empty() && back.is_empty()));
            continue;
        }
        // HTML only where the file says it is; else the words are the words.
        let mut made_side = |cell: &str| -> Side {
            if !header.html {
                return side::from_text(cell);
            }
            let made = side::from_html(cell);
            remote.extend(made.remote);
            other.extend(made.other);
            // A text file holds no media.
            missing.extend(made.side.media.into_iter().map(|medium| medium.name));
            Side { media: Vec::new(), ..made.side }
        };
        let (front_side, back_side) = (made_side(front), made_side(back));
        let words = if header.html { side::plain(front) } else { front.to_string() };
        let title = words
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .map(|line| line.chars().take(200).collect())
            .unwrap_or_default();
        let mut tags: Vec<String> = columns
            .tags
            .map(|at| cell(at as usize))
            .unwrap_or_default()
            // Anki's tags are apart by spaces; a spreadsheet's may have commas.
            .split(|c: char| c.is_whitespace() || !header_given && matches!(c, ',' | ';'))
            .filter(|tag| !tag.is_empty())
            .map(str::to_string)
            .collect();
        tags.extend(header.every.iter().cloned());
        let card = DeckCard {
            deck: 0,
            note: short(header.guid.map(cell).unwrap_or_default()),
            ord: 0,
            title,
            front: front_side,
            back: back_side,
            tags,
            suspended: false,
            answers: 0,
            schedule: Schedule::New,
        };
        if is_blank(&card) {
            blank += 1;
            continue;
        }
        let deck =
            header.deck.map(cell).filter(|name| !name.is_empty()).unwrap_or(&header.deck_name);
        held += weight(deck, &card.note, &card.tags, [&card.front, &card.back]);
        if held > MAX_WORDS {
            return Err(ParseError(TOO_MUCH.into()));
        }
        built.push((deck.to_string(), card));
    }
    if built.is_empty() {
        return Err(ParseError(NO_CARDS.into()));
    }

    let mut deck = Deck {
        kind,
        name: String::new(),
        decks: Vec::new(),
        cards: Vec::new(),
        made: 0,
        table: Some(Table { rows: preview, columns }),
        left_out: Vec::new(),
    };
    into_decks(&mut deck, built);
    for (what, count) in [
        (LeftOutKind::HalfRow, half),
        (LeftOutKind::Blank, blank),
        (LeftOutKind::MissingMedia, missing.len()),
        (LeftOutKind::OtherMedia, other.len()),
        (LeftOutKind::RemoteMedia, remote.len()),
    ] {
        leave_out(&mut deck, what, count);
    }
    Ok(deck)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decks::LeftOut;

    fn pairs(deck: &Deck) -> Vec<(&str, &str)> {
        deck.cards.iter().map(|c| (c.front.text.as_str(), c.back.text.as_str())).collect()
    }

    fn table(text: &str) -> Deck {
        read(text, None).unwrap()
    }

    #[test]
    fn tabs_commas_and_semicolons_with_quotes() {
        let deck = table("uno\tone\ndos\ttwo\n");
        assert_eq!(deck.kind, DeckKind::Table);
        assert_eq!(pairs(&deck), [("uno", "one"), ("dos", "two")]);
        let deck = table("\"a, b\",\"say \"\"hi\"\"\"\n\"two\nlines\",*x*\n");
        assert_eq!(pairs(&deck), [("a, b", "say \"hi\""), ("two\nlines", "\\*x\\*")]);
        assert_eq!(pairs(&table("a;1,5\nb;2,5\n")), [("a", "1,5"), ("b", "2,5")]);
        assert_eq!(pairs(&table("a,1; 5\nb,2; 5\n")), [("a", "1; 5"), ("b", "2; 5")]);
        // A quote that is never closed is a quote.
        assert_eq!(pairs(&table("\"a\tb\nc\td\n")), [("\"a", "b"), ("c", "d")]);
    }

    #[test]
    fn what_a_file_says_once_is_counted_for_every_row() {
        let text = format!("#tags:{}\n{}", "aa ".repeat(40_000), "uno\tone\n".repeat(2_000));
        assert_eq!(read(&text, None).unwrap_err().0, TOO_MUCH);
    }

    #[test]
    fn a_header_row_is_not_a_card_and_says_which_column_is_which() {
        let deck = table("Answer,Question,Tags\n4,2+2,\"a, b\"\n,x,\n");
        assert_eq!(pairs(&deck), [("2+2", "4")]);
        assert_eq!(deck.cards[0].tags, ["a", "b"]);
        assert_eq!(deck.left_out, [LeftOut { what: LeftOutKind::HalfRow, count: 1 }]);
        let shown = deck.table.unwrap();
        assert_eq!(shown.columns, Columns { front: 1, back: 0, tags: Some(2) });
        assert_eq!(shown.rows[0], ["Answer", "Question", "Tags"]);
        let swapped = Columns { front: 1, back: 0, tags: None };
        let deck = read("front,back\na,b\n", Some(swapped));
        assert_eq!(pairs(&deck.unwrap()), [("b", "a")]);
    }

    #[test]
    fn ankis_own_export_says_what_its_columns_are() {
        let deck = table(
            "#separator:tab\n#html:true\n#guid column:1\n#notetype column:2\n#deck column:3\n\
             #tags column:6\nG1\tBasic\tA::B\t<b>x</b>\ty<img src=\"p.png\">\tt1 t2\n",
        );
        assert_eq!(pairs(&deck), [("**x**", "y")]);
        assert_eq!(deck.cards[0].note, "G1");
        assert_eq!(deck.cards[0].title, "x");
        assert_eq!(deck.cards[0].tags, ["t1", "t2"]);
        assert_eq!(deck.name, "A::B");
        assert_eq!(deck.left_out, [LeftOut { what: LeftOutKind::MissingMedia, count: 1 }]);
        // Without `#html:true`, a cell is words.
        let deck = table("#separator:Comma\n<b>x</b>,y\n");
        assert_eq!(pairs(&deck), [("\\<b>x\\</b>", "y")]);
    }

    #[test]
    fn lists_and_questions() {
        let deck = table("- hola - hello, hi\n\n2. adiós: goodbye\n* sí – yes\n");
        assert_eq!(deck.kind, DeckKind::List);
        assert_eq!(pairs(&deck), [("hola", "hello, hi"), ("adiós", "goodbye"), ("sí", "yes")]);
        let deck = table("uno - one, a\ndos - two, b\n");
        assert_eq!(pairs(&deck), [("uno", "one, a"), ("dos", "two, b")]);
        let deck = table("Q: why, then?\nA: because,\nit is\n\nQ: and?\nA: so\n");
        assert_eq!(pairs(&deck), [("why, then?", "because,\nit is"), ("and?", "so")]);
    }

    #[test]
    fn what_has_no_cards_is_said_so() {
        for text in ["", "hello", "Just a sentence.\nAnd one more.\n", "a\t\nb\t\n"] {
            assert_eq!(read(text, None).unwrap_err().0, NO_CARDS, "{text:?}");
        }
    }
}
