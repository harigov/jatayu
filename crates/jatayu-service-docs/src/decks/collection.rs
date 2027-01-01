//! Anki's collection: a SQLite database of notes, cards and the templates that
//! make the one into the other.
//!
//! A stranger made the database, and SQLite is written in C. It is read from
//! memory with everything off that reading does not need: no writing, no
//! function of the schema's own, no table but those named here, and an end to
//! how long a query may run. A view or a trigger where Anki has a table is
//! refused.
//!
//! Two layouts are read. The old one (schema 11) keeps the note types and the
//! decks as JSON in `col`; the new one (15 and later) has tables of its own,
//! with their settings in protobuf.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::io::Read;

use rusqlite::config::DbConfig;
use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use rusqlite::limits::Limit;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, MAIN_DB, Row};
use serde_json::Value;

use super::anki::{Field, protobuf};
use super::{
    Deck, DeckCard, DeckKind, DeckName, Due, LeftOut, LeftOutKind, Schedule, Side, side, template,
};
use crate::formats::ParseError;

/// The most cards read at all. Past [`super::MAX_CARDS`] somebody chooses
/// decks, and past this there is nothing to choose from that fits in memory.
const MAX_READ: usize = 200_000;
/// How many thousands of SQLite's steps all the reading may take: many times
/// what the largest deck needs.
const STEPS: u32 = 1_000_000;

/// The most the sides of all its cards may come to, first as HTML and then as
/// what is kept of every card. One long note can be a hundred thousand cards.
const MAX_HTML: usize = 1024 * 1024 * 1024;
pub(super) const MAX_WORDS: usize = 192 * 1024 * 1024;

const DAMAGED: &str = "This deck could not be read. In Anki, export it again and bring in the new \
     file.";
const NOT_ANKI: &str = "This is not an Anki deck.";
pub(super) const TOO_MUCH: &str =
    "This deck has more in it than can be read at once. In Anki, export a part of it.";
const ODD: &str = "This deck is not made the way Anki makes them, so Jatayu has not opened it.";

/// Each table that is read, and the columns of it that are. The last two are
/// what SQLite itself reads to plan a query.
const TABLES: &[(&str, &[&str])] = &[
    ("col", &["crt", "models", "decks"]),
    ("notes", &["id", "guid", "mid", "tags", "flds", "sfld"]),
    (
        "cards",
        &[
            "id", "nid", "did", "ord", "type", "queue", "due", "ivl", "factor", "reps", "odue",
            "odid", "data",
        ],
    ),
    ("revlog", &["id", "cid", "type"]),
    ("notetypes", &["id", "name", "config"]),
    ("fields", &["ntid", "ord", "name", "config"]),
    ("templates", &["ntid", "ord", "name", "config"]),
    ("decks", &["id", "name"]),
    ("sqlite_master", &["type", "name", "tbl_name", "sql"]),
    ("sqlite_stat1", &["tbl", "idx", "stat"]),
    ("sqlite_stat4", &["tbl", "idx", "neq", "nlt", "ndlt", "sample"]),
];

/// Read a collection into a deck.
pub(super) fn read(bytes: &[u8]) -> Result<Deck, ParseError> {
    let db = open(bytes)?;
    let tables = tables(&db)?;
    if !["col", "notes", "cards"].iter().all(|name| tables.contains(*name)) {
        return Err(ParseError(NOT_ANKI.into()));
    }
    let collection = load(&db, &tables).map_err(damaged)?;
    deck(collection).ok_or_else(|| ParseError(TOO_MUCH.into()))
}

fn damaged(error: rusqlite::Error) -> ParseError {
    tracing::debug!(%error, "a deck's collection could not be read");
    ParseError(DAMAGED.into())
}

fn open(bytes: &[u8]) -> Result<Connection, ParseError> {
    if bytes.len() < 100 || !bytes.starts_with(b"SQLite format 3\0") {
        return Err(ParseError(DAMAGED.into()));
    }
    // A database in memory cannot keep a write-ahead log. These two bytes of
    // the header say that it does.
    let mut header = [0; 100];
    header.copy_from_slice(&bytes[..100]);
    for at in [18, 19] {
        if header[at] == 2 {
            header[at] = 1;
        }
    }
    configure(header, bytes).map_err(damaged)
}

fn configure(header: [u8; 100], bytes: &[u8]) -> rusqlite::Result<Connection> {
    let mut db = Connection::open_in_memory()?;
    db.deserialize_read_exact(MAIN_DB, header.as_slice().chain(&bytes[100..]), bytes.len(), true)?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    db.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
    db.execute_batch(
        "PRAGMA query_only = ON; PRAGMA cell_size_check = ON; PRAGMA temp_store = MEMORY;",
    )?;
    for (limit, most) in [
        (Limit::SQLITE_LIMIT_LENGTH, 32 * 1024 * 1024),
        (Limit::SQLITE_LIMIT_SQL_LENGTH, 100_000),
        (Limit::SQLITE_LIMIT_COLUMN, 100),
        (Limit::SQLITE_LIMIT_EXPR_DEPTH, 100),
        (Limit::SQLITE_LIMIT_COMPOUND_SELECT, 10),
        (Limit::SQLITE_LIMIT_FUNCTION_ARG, 10),
        (Limit::SQLITE_LIMIT_ATTACHED, 0),
        (Limit::SQLITE_LIMIT_LIKE_PATTERN_LENGTH, 100),
        (Limit::SQLITE_LIMIT_VARIABLE_NUMBER, 10),
        (Limit::SQLITE_LIMIT_WORKER_THREADS, 0),
    ] {
        db.set_limit(limit, most)?;
    }
    // Anki's own collation, which its indexes are declared with.
    db.create_collation("unicase", |a: &str, b: &str| a.to_lowercase().cmp(&b.to_lowercase()))?;
    let mut left = STEPS;
    db.progress_handler(
        1000,
        Some(move || {
            left = left.saturating_sub(1);
            left == 0
        }),
    )?;
    db.authorizer(Some(allow))?;
    Ok(db)
}

fn allow(context: AuthContext<'_>) -> Authorization {
    let allowed = match context.action {
        AuthAction::Select => true,
        AuthAction::Function { function_name } => function_name.eq_ignore_ascii_case("max"),
        AuthAction::Read { table_name, column_name } => TABLES.iter().any(|(table, columns)| {
            table.eq_ignore_ascii_case(table_name)
                && (column_name.is_empty()
                    || columns.iter().any(|c| c.eq_ignore_ascii_case(column_name)))
        }),
        _ => false,
    };
    if allowed { Authorization::Allow } else { Authorization::Deny }
}

/// The tables of the database that will be read, each checked to be a table
/// and nothing that runs.
fn tables(db: &Connection) -> Result<HashSet<String>, ParseError> {
    let schema = query(db, "SELECT type, name, tbl_name, sql FROM sqlite_master", |row| {
        Ok((text(row, 0)?, text(row, 1)?, text(row, 2)?, text(row, 3)?))
    })
    .map_err(damaged)?;
    let ours = |name: &str| TABLES.iter().any(|(table, _)| table.eq_ignore_ascii_case(name));
    let mut tables = HashSet::new();
    for (kind, name, on, sql) in schema {
        if kind == "trigger" && ours(&on) || kind == "view" && ours(&name) {
            return Err(ParseError(ODD.into()));
        }
        if kind == "table" && ours(&name) {
            // A virtual table is a module's code, not a table.
            if !sql.trim_start().to_ascii_uppercase().starts_with("CREATE TABLE") {
                return Err(ParseError(ODD.into()));
            }
            tables.insert(name.to_ascii_lowercase());
        }
    }
    Ok(tables)
}

fn query<T>(
    db: &Connection,
    sql: &str,
    mut read: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
) -> rusqlite::Result<Vec<T>> {
    let mut statement = db.prepare(sql)?;
    let rows = statement.query_map([], |row| read(row))?;
    rows.collect()
}

/// A value as words, whatever the column was declared to hold.
fn text(row: &Row<'_>, at: usize) -> rusqlite::Result<String> {
    Ok(match row.get_ref(at)? {
        ValueRef::Text(bytes) | ValueRef::Blob(bytes) => {
            String::from_utf8_lossy(bytes).into_owned()
        }
        ValueRef::Integer(n) => n.to_string(),
        ValueRef::Real(n) => n.to_string(),
        ValueRef::Null => String::new(),
    })
}

/// A value as a number; 0 when it is none.
fn number(row: &Row<'_>, at: usize) -> rusqlite::Result<i64> {
    Ok(match row.get_ref(at)? {
        ValueRef::Integer(n) => n,
        ValueRef::Real(n) => n as i64,
        ValueRef::Text(bytes) => {
            std::str::from_utf8(bytes).ok().and_then(|s| s.parse().ok()).unwrap_or(0)
        }
        ValueRef::Blob(_) | ValueRef::Null => 0,
    })
}

#[derive(Default)]
struct Notetype {
    name: String,
    cloze: bool,
    fields: Vec<String>,
    /// By `ord`.
    templates: BTreeMap<i64, Template>,
}

struct Template {
    name: String,
    question: String,
    answer: String,
}

struct Note {
    guid: String,
    kind: i64,
    tags: Vec<String>,
    fields: String,
    sort: String,
}

struct CardRow {
    id: i64,
    note: i64,
    deck: i64,
    ord: i64,
    kind: i64,
    queue: i64,
    due: i64,
    interval: i64,
    factor: i64,
    reps: i64,
    home_due: i64,
    home_deck: i64,
    data: String,
}

struct Collection {
    made: i64,
    kinds: HashMap<i64, Notetype>,
    decks: HashMap<i64, String>,
    cards: Vec<CardRow>,
    notes: HashMap<i64, Note>,
    /// When each card was last answered, in seconds.
    answered: HashMap<i64, i64>,
}

fn load(db: &Connection, tables: &HashSet<String>) -> rusqlite::Result<Collection> {
    let col = query(db, "SELECT crt, models, decks FROM col", |row| {
        Ok((number(row, 0)?, text(row, 1)?, text(row, 2)?))
    })?;
    let (made, models, decks) = col.into_iter().next().unwrap_or_default();
    let (kinds, decks) = if tables.contains("notetypes") {
        (notetypes(db)?, deck_names(db)?)
    } else {
        (json_notetypes(&models), json_deck_names(&decks))
    };

    let cards = query(
        db,
        &format!(
            "SELECT id, nid, did, ord, type, queue, due, ivl, factor, reps, odue, odid, data \
             FROM cards ORDER BY id LIMIT {MAX_READ}"
        ),
        |row| {
            Ok(CardRow {
                id: number(row, 0)?,
                note: number(row, 1)?,
                deck: number(row, 2)?,
                ord: number(row, 3)?,
                kind: number(row, 4)?,
                queue: number(row, 5)?,
                due: number(row, 6)?,
                interval: number(row, 7)?,
                factor: number(row, 8)?,
                reps: number(row, 9)?,
                home_due: number(row, 10)?,
                home_deck: number(row, 11)?,
                data: text(row, 12)?,
            })
        },
    )?;

    let wanted: HashSet<i64> = cards.iter().map(|card| card.note).collect();
    let mut notes = HashMap::new();
    let mut statement = db.prepare("SELECT id, guid, mid, tags, flds, sfld FROM notes")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let id = number(row, 0)?;
        if wanted.contains(&id) {
            let note = Note {
                guid: short(&text(row, 1)?),
                kind: number(row, 2)?,
                tags: text(row, 3)?.split_whitespace().map(str::to_string).collect(),
                fields: text(row, 4)?,
                sort: text(row, 5)?,
            };
            notes.insert(id, note);
        }
    }

    // Answers by hand (4) and in a cram session (3) say nothing of memory.
    let answered = if tables.contains("revlog") {
        query(db, "SELECT cid, max(id) FROM revlog WHERE type NOT IN (3, 4) GROUP BY cid", |row| {
            Ok((number(row, 0)?, number(row, 1)? / 1000))
        })?
        .into_iter()
        .collect()
    } else {
        HashMap::new()
    };
    Ok(Collection { made, kinds, decks, cards, notes, answered })
}

fn notetypes(db: &Connection) -> rusqlite::Result<HashMap<i64, Notetype>> {
    let mut kinds = HashMap::new();
    for (id, name, config) in query(db, "SELECT id, name, config FROM notetypes", |row| {
        Ok((number(row, 0)?, text(row, 1)?, blob(row, 2)?))
    })? {
        let cloze = protobuf(&config).any(|field| matches!(field, (1, Field::Number(1))));
        kinds.insert(id, Notetype { name, cloze, ..Notetype::default() });
    }
    for (kind, name) in query(db, "SELECT ntid, name FROM fields ORDER BY ntid, ord", |row| {
        Ok((number(row, 0)?, text(row, 1)?))
    })? {
        if let Some(kind) = kinds.get_mut(&kind) {
            kind.fields.push(name);
        }
    }
    for (kind, ord, name, config) in
        query(db, "SELECT ntid, ord, name, config FROM templates", |row| {
            Ok((number(row, 0)?, number(row, 1)?, text(row, 2)?, blob(row, 3)?))
        })?
    {
        let format = |wanted: u64| {
            protobuf(&config)
                .find_map(|field| match field {
                    (number, Field::Bytes(bytes)) if number == wanted => {
                        Some(String::from_utf8_lossy(bytes).into_owned())
                    }
                    _ => None,
                })
                .unwrap_or_default()
        };
        if let Some(kind) = kinds.get_mut(&kind) {
            let template = Template { name, question: format(1), answer: format(2) };
            kind.templates.insert(ord, template);
        }
    }
    Ok(kinds)
}

fn blob(row: &Row<'_>, at: usize) -> rusqlite::Result<Vec<u8>> {
    Ok(match row.get_ref(at)? {
        ValueRef::Blob(bytes) | ValueRef::Text(bytes) => bytes.to_vec(),
        _ => Vec::new(),
    })
}

fn deck_names(db: &Connection) -> rusqlite::Result<HashMap<i64, String>> {
    Ok(query(db, "SELECT id, name FROM decks", |row| {
        Ok((number(row, 0)?, text(row, 1)?.replace('\u{1f}', "::")))
    })?
    .into_iter()
    .collect())
}

/// The entries of one of `col`'s JSON objects, keyed by id.
fn json_entries(json: &str) -> impl Iterator<Item = (i64, Value)> {
    serde_json::from_str::<serde_json::Map<String, Value>>(json)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(id, value)| Some((id.parse().ok()?, value)))
}

fn json_notetypes(json: &str) -> HashMap<i64, Notetype> {
    let words = |value: &Value, key: &str| value[key].as_str().unwrap_or_default().to_string();
    let list = |value: &Value, key: &str| {
        let mut list = value[key].as_array().cloned().unwrap_or_default();
        list.sort_by_key(|item| item["ord"].as_i64());
        list
    };
    json_entries(json)
        .map(|(id, model)| {
            let templates = list(&model, "tmpls")
                .iter()
                .map(|t| {
                    let template = Template {
                        name: words(t, "name"),
                        question: words(t, "qfmt"),
                        answer: words(t, "afmt"),
                    };
                    (t["ord"].as_i64().unwrap_or(0), template)
                })
                .collect();
            let kind = Notetype {
                name: words(&model, "name"),
                cloze: model["type"].as_i64() == Some(1),
                fields: list(&model, "flds").iter().map(|f| words(f, "name")).collect(),
                templates,
            };
            (id, kind)
        })
        .collect()
}

fn json_deck_names(json: &str) -> HashMap<i64, String> {
    json_entries(json)
        .filter_map(|(id, deck)| Some((id, deck["name"].as_str()?.to_string())))
        .collect()
}

/// Whether a note type hides parts of pictures, which cannot be shown.
fn is_occlusion(kind: &Notetype) -> bool {
    let uses = |text: &str| {
        ["image-occlusion", "image-cloze", "imageOcclusion"].iter().any(|k| text.contains(k))
    };
    kind.name.contains("Image Occlusion Enhanced")
        || kind.cloze
            && (kind.fields.iter().any(|field| uses(field))
                || kind.templates.values().any(|t| uses(&t.question) || uses(&t.answer)))
}

fn schedule(row: &CardRow, due: i64, answered: Option<i64>) -> Schedule {
    // By its type, and not by its queue, which putting a card away overwrites.
    if row.kind == 0 {
        return Schedule::New;
    }
    // A card being learned is due at a moment or on a day, told apart by how
    // large the number is.
    let due =
        if matches!(row.kind, 1 | 3) && due > 1_000_000_000 { Due::At(due) } else { Due::Day(due) };
    if row.kind == 1 || row.interval <= 0 {
        return Schedule::Learning { due };
    }
    let data: Value = serde_json::from_str(&row.data).unwrap_or_default();
    Schedule::Review {
        due,
        interval: u32::try_from(row.interval).unwrap_or(u32::MAX),
        ease: row.factor.max(0) as f64 / 1000.0,
        fsrs: data["s"].as_f64().zip(data["d"].as_f64()),
        last: data["lrt"].as_i64().or(answered),
    }
}

fn first_line(words: &str) -> Option<String> {
    let line = words.lines().map(str::trim).find(|line| !line.is_empty())?;
    Some(line.chars().take(200).collect())
}

/// A card with a side that has neither words nor media.
pub(super) fn is_blank(card: &DeckCard) -> bool {
    [&card.front, &card.back].iter().any(|side| side.text.is_empty() && side.media.is_empty())
}

/// What a note is known by, which is kept on every card of it. Anki's are ten
/// characters.
pub(super) fn short(guid: &str) -> String {
    guid.chars().take(200).collect()
}

/// Roughly how many bytes a card takes: its words, and what it says of itself
/// that its note or its file says once for all of them.
pub(super) fn weight(deck: &str, note: &str, tags: &[String], sides: [&Side; 2]) -> usize {
    let each = |text: &str| text.len() + size_of::<String>();
    let media = |side: &Side| -> usize {
        side.media.iter().map(|medium| each(&medium.name) + each(&medium.alt)).sum()
    };
    let sides: usize = sides.iter().map(|side| side.text.len() + media(side)).sum();
    each(deck) + each(note) + tags.iter().map(|tag| each(tag)).sum::<usize>() + sides
}

/// None when it comes to more than can be held.
fn deck(collection: Collection) -> Option<Deck> {
    let Collection { made, kinds, decks, cards, notes, answered } = collection;
    let occlusion: HashSet<i64> =
        kinds.iter().filter(|(_, kind)| is_occlusion(kind)).map(|(id, _)| *id).collect();
    let (mut hidden, mut blank) = (0, 0);
    let (mut html, mut words) = (0, 0);
    let (mut remote, mut other) = (BTreeSet::new(), BTreeSet::new());
    // Each with its place in the order, and its deck.
    let mut built: Vec<((bool, i64), String, DeckCard)> = Vec::new();

    for row in &cards {
        let found = notes.get(&row.note).and_then(|note| Some((note, kinds.get(&note.kind)?)));
        let Some((note, kind)) = found else {
            blank += 1;
            continue;
        };
        if occlusion.contains(&note.kind) || kind.cloze && note.fields.contains("image-occlusion:")
        {
            hidden += 1;
            continue;
        }
        let ord = u32::try_from(row.ord).unwrap_or(0);
        // A cloze note type has one template, and `ord` says which cloze.
        let Some(template) = kind.templates.get(&if kind.cloze { 0 } else { row.ord }) else {
            blank += 1;
            continue;
        };
        // A card in a filtered deck is in its own deck and has its own day.
        let filtered = row.home_deck != 0;
        let due = if filtered && row.home_due != 0 { row.home_due } else { row.due };
        let deck = decks
            .get(&if filtered { row.home_deck } else { row.deck })
            .map_or("Default", String::as_str);
        let values: Vec<&str> = note.fields.split('\u{1f}').collect();
        let cloze = kind.cloze.then(|| ord.saturating_add(1));
        let sides = template::render(
            &template.question,
            &template.answer,
            &template::Card {
                names: &kind.fields,
                values: &values,
                tags: &note.tags,
                deck,
                template: &template.name,
                kind: &kind.name,
                cloze,
            },
        );
        html += sides.front.len() + sides.back.len();
        let front = side::from_html(&sides.front);
        let back = side::from_html(&sides.back);
        words += weight(deck, &note.guid, &note.tags, [&front.side, &back.side]);
        if html > MAX_HTML || words > MAX_WORDS {
            return None;
        }
        remote.extend(front.remote.into_iter().chain(back.remote));
        other.extend(front.other.into_iter().chain(back.other));

        let title = match (&sides.cloze, cloze) {
            (Some(field), Some(number)) => {
                first_line(&template::sentence(&side::plain(&template::told(field, number))))
            }
            _ => None,
        }
        .or_else(|| first_line(&side::plain(&sides.front)))
        .or_else(|| first_line(&side::plain(&note.sort)))
        .or_else(|| first_line(&side::plain(&sides.back)))
        .or_else(|| {
            let medium = front.side.media.first().or(back.side.media.first())?;
            first_line(&medium.name)
        })
        .unwrap_or_default();

        let schedule = schedule(row, due, answered.get(&row.id).copied());
        let order = match &schedule {
            Schedule::New => (false, due),
            Schedule::Learning { due } | Schedule::Review { due, .. } => (
                true,
                match *due {
                    Due::Day(day) => made.saturating_add(day.saturating_mul(86_400)),
                    Due::At(at) => at,
                },
            ),
        };
        let card = DeckCard {
            deck: 0,
            note: note.guid.clone(),
            ord,
            title,
            front: front.side,
            back: back.side,
            tags: note.tags.clone(),
            suspended: row.queue == -1,
            answers: u32::try_from(row.reps).unwrap_or(0),
            schedule,
        };
        if is_blank(&card) {
            blank += 1;
        } else {
            built.push((order, deck.to_string(), card));
        }
    }

    // Stable: cards due together stay in the order they were made.
    built.sort_by_key(|(order, ..)| *order);
    let mut deck = Deck {
        kind: DeckKind::Anki,
        name: String::new(),
        decks: Vec::new(),
        cards: Vec::new(),
        made,
        table: None,
        left_out: Vec::new(),
    };
    into_decks(&mut deck, built.into_iter().map(|(_, name, card)| (name, card)).collect());
    for (what, count) in [
        (LeftOutKind::Occlusion, hidden),
        (LeftOutKind::Blank, blank),
        (LeftOutKind::OtherMedia, other.len()),
        (LeftOutKind::RemoteMedia, remote.len()),
    ] {
        leave_out(&mut deck, what, count);
    }
    Some(deck)
}

/// Put `cards`, each with its deck's name, into `deck`: the decks they are in,
/// in the order of those names, what the whole is called, and each card told
/// which deck is its own.
pub(super) fn into_decks(deck: &mut Deck, cards: Vec<(String, DeckCard)>) {
    let mut counts: BTreeMap<&str, u32> = BTreeMap::new();
    for (name, _) in &cards {
        *counts.entry(name).or_default() += 1;
    }
    deck.decks =
        counts.into_iter().map(|(name, cards)| DeckName { name: name.into(), cards }).collect();
    let at = |name: &str| {
        let at = deck.decks.binary_search_by(|d| d.name.as_str().cmp(name)).unwrap_or(0);
        u32::try_from(at).unwrap_or(0)
    };
    deck.cards =
        cards.into_iter().map(|(name, card)| DeckCard { deck: at(&name), ..card }).collect();

    // The only deck's own name, or that of the one all the others are under.
    let mut names = deck.decks.iter().map(|d| d.name.split("::").collect::<Vec<_>>());
    let mut shared = names.next().unwrap_or_default();
    for name in names {
        let same = shared.iter().zip(&name).take_while(|(a, b)| a == b).count();
        shared.truncate(same);
    }
    deck.name = shared.join("::");
}

/// Count `count` more of `what` as left behind, keeping the most first.
pub(super) fn leave_out(deck: &mut Deck, what: LeftOutKind, count: usize) {
    if count == 0 {
        return;
    }
    let count = u32::try_from(count).unwrap_or(u32::MAX);
    match deck.left_out.iter_mut().find(|left| left.what == what) {
        Some(left) => left.count = left.count.saturating_add(count),
        None => deck.left_out.push(LeftOut { what, count }),
    }
    deck.left_out.sort_by_key(|left| std::cmp::Reverse(left.count));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A collection in the old layout with one basic note, and `more` run on it.
    fn collection(more: &str) -> Vec<u8> {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            r#"CREATE TABLE col (crt integer, models text, decks text);
               CREATE TABLE notes (id integer primary key, guid text, mid integer, tags text,
                                   flds text, sfld integer);
               CREATE TABLE cards (id integer primary key, nid integer, did integer, ord integer,
                                   type integer, queue integer, due integer, ivl integer,
                                   factor integer, reps integer, odue integer, odid integer,
                                   data text);
               INSERT INTO col VALUES (100,
                 '{"7":{"name":"Basic","type":0,"flds":[{"name":"F","ord":0},{"name":"B","ord":1}],
                        "tmpls":[{"name":"Card 1","ord":0,"qfmt":"{{F}}","afmt":"{{B}}"}]}}',
                 '{"5":{"name":"A::B"}}');
               INSERT INTO notes VALUES (1, 'g', 7, ' t ', 'q' || char(31) || 'a', 'q');
               INSERT INTO cards VALUES (2, 1, 5, 0, 0, 0, 3, 0, 0, 0, 0, 0, '');"#,
        )
        .unwrap();
        db.execute_batch(more).unwrap();
        db.serialize(MAIN_DB).unwrap().to_vec()
    }

    #[test]
    fn a_small_collection_is_read_with_or_without_a_log() {
        let mut bytes = collection("");
        let deck = read(&bytes).unwrap();
        assert_eq!((deck.name.as_str(), deck.made, deck.cards.len()), ("A::B", 100, 1));
        assert_eq!(deck.cards[0].front.text, "q");
        assert_eq!(deck.cards[0].tags, ["t"]);
        bytes[18] = 2;
        bytes[19] = 2;
        assert_eq!(read(&bytes).unwrap(), deck);
    }

    #[test]
    fn a_view_or_a_trigger_in_place_of_a_table_is_refused() {
        for more in [
            "ALTER TABLE notes RENAME TO kept; CREATE VIEW notes AS SELECT * FROM kept;",
            "CREATE TRIGGER t AFTER INSERT ON cards BEGIN SELECT 1; END;",
        ] {
            assert_eq!(read(&collection(more)).unwrap_err().0, ODD, "{more}");
        }
    }

    #[test]
    fn a_computed_column_cannot_fill_the_memory() {
        let bytes = collection(
            "ALTER TABLE cards RENAME COLUMN data TO kept;
             ALTER TABLE cards ADD COLUMN data blob AS (zeroblob(1000000000)) VIRTUAL;",
        );
        assert_eq!(read(&bytes).unwrap_err().0, DAMAGED);
    }

    #[test]
    fn what_a_note_says_once_is_counted_for_every_card_of_it() {
        let bytes = collection(
            "UPDATE notes SET tags = replace(hex(zeroblob(40000)), '00', 'aa ');
             WITH RECURSIVE n(i) AS (SELECT 10 UNION ALL SELECT i + 1 FROM n WHERE i < 2000)
             INSERT INTO cards SELECT i, 1, 5, 0, 0, 0, 3, 0, 0, 0, 0, 0, '' FROM n;",
        );
        assert_eq!(read(&bytes).unwrap_err().0, TOO_MUCH);
    }

    #[test]
    fn something_else_is_not_a_collection() {
        assert!(read(b"SQLite format 3\0 and no more").is_err());
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE other (a)").unwrap();
        let bytes = db.serialize(MAIN_DB).unwrap().to_vec();
        assert_eq!(read(&bytes).unwrap_err().0, NOT_ANKI);
    }

    #[test]
    fn a_picture_with_parts_hidden_is_left_out() {
        let deck = read(&collection(
            "UPDATE col SET models = replace(models, '\"type\":0', '\"type\":1');
             UPDATE notes SET flds = '{{c1::image-occlusion:rect}}' || char(31) || 'a';",
        ))
        .unwrap();
        assert!(deck.cards.is_empty());
        assert_eq!(deck.left_out, [LeftOut { what: LeftOutKind::Occlusion, count: 1 }]);
    }
}
