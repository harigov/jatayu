//! Cards from elsewhere: an Anki deck, a spreadsheet or a pasted list, read
//! into a [`Deck`].
//!
//! Bytes in, a deck out. Nothing here knows of a vault, a topic or a day: how
//! a card's schedule becomes one of ours is `jatayu_service::practice::decks`.
//!
//! # Where each part is
//!
//! - [`anki`]: the package: which collection in it is the newest, its media.
//! - [`collection`]: the collection, a SQLite database, read into notes, cards
//!   and templates.
//! - [`template`]: a note and a template made into the two sides of a card.
//! - [`side`]: a side's HTML made into Markdown and a list of media.
//! - [`table`]: CSV, TSV, Anki's own text export and pasted lists.
//!
//! # A stranger made it
//!
//! A shared deck is a zip, a database and web pages by somebody nobody here
//! knows. The zip is read with limits and none of its names is ever a path on
//! the disk. The database is read in the worker that reads documents
//! ([`crate::worker`]), where there is one, because SQLite is the one part of
//! this written in C. The pages lose their scripts, their styles and every
//! address outside the file: nothing on a card asks the network for anything.

mod anki;
mod collection;
mod side;
mod table;
mod template;

use serde::{Deserialize, Serialize};

use crate::formats::ParseError;

pub use anki::Media;

/// The most cards one deck may bring at once.
pub const MAX_CARDS: usize = 10_000;

/// How large the parts of a deck may be, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub file: u64,
    pub collection: u64,
    /// One picture or recording.
    pub media: u64,
}

const MB: u64 = 1024 * 1024;

impl Limits {
    pub const COMPUTER: Limits = Limits { file: 512 * MB, collection: 256 * MB, media: 64 * MB };
    /// One program may not have more memory than this leaves it.
    pub const PHONE: Limits = Limits { file: 100 * MB, collection: 64 * MB, media: 32 * MB };

    /// What this device can hold.
    pub fn here() -> Limits {
        if cfg!(any(target_os = "android", target_os = "ios")) {
            Self::PHONE
        } else {
            Self::COMPUTER
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DeckKind {
    Anki,
    /// Rows and columns: CSV, TSV, or Anki's text export.
    Table,
    /// Lines with a term and what it means.
    List,
}

/// Everything read out of one file or one pasted text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Deck {
    pub kind: DeckKind,
    /// What it calls itself: the one deck in it, or the one the others are in.
    /// Empty when it does not say.
    pub name: String,
    /// The decks in it with cards of their own, by their whole names
    /// ("Spanish::Verbs"), in the order of those names.
    pub decks: Vec<DeckName>,
    /// In the order they were to be learned in.
    pub cards: Vec<DeckCard>,
    /// When its collection was made, in seconds since 1970: what the days in
    /// its schedule are counted from. 0 for a table or a list.
    pub made: i64,
    /// For a table or a list, its columns and which of them were used.
    pub table: Option<Table>,
    /// What could not be brought in, most first.
    pub left_out: Vec<LeftOut>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckName {
    pub name: String,
    pub cards: u32,
}

/// Cards, or something on them, that were left behind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftOut {
    pub what: LeftOutKind,
    pub count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LeftOutKind {
    /// Cards that hide a part of a picture.
    Occlusion,
    /// Cards with nothing on the front, or nothing on the back.
    Blank,
    /// Rows with only one side.
    HalfRow,
    /// Pictures and recordings the deck names and does not hold.
    MissingMedia,
    /// Pictures and recordings of a kind that cannot be shown.
    OtherMedia,
    /// Pictures that were to be fetched from the internet.
    RemoteMedia,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckCard {
    /// Which of [`Deck::decks`] it is in.
    pub deck: u32,
    /// Its note's `guid`, the same in every copy of a deck. Empty for a row.
    pub note: String,
    /// Which of its note's cards it is.
    pub ord: u32,
    /// What to call it in a list: plain text, one line.
    pub title: String,
    pub front: Side,
    pub back: Side,
    pub tags: Vec<String>,
    pub suspended: bool,
    /// How often it has been answered.
    pub answers: u32,
    pub schedule: Schedule,
}

/// One side of a card.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Side {
    /// Markdown, with no pictures in it.
    pub text: String,
    /// In the order they come.
    pub media: Vec<SideMedia>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SideMedia {
    /// Its name in the deck.
    pub name: String,
    pub kind: SideMediaKind,
    /// What a picture's `alt` says. Often empty.
    pub alt: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SideMediaKind {
    Picture,
    Sound,
    Video,
}

/// When a card was to be asked next, as its deck has it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Schedule {
    /// Never answered.
    #[default]
    New,
    /// Answered a few times, and not yet on a schedule of days.
    Learning { due: Due },
    Review {
        due: Due,
        /// Its last interval, in days.
        interval: u32,
        /// How much longer each interval is than the last: 2.5, usually.
        /// 0 when the deck does not say.
        ease: f64,
        /// FSRS's own two numbers, when the deck was learned with FSRS.
        #[serde(default)]
        fsrs: Option<(f64, f64)>,
        /// When it was last answered, in seconds since 1970.
        #[serde(default)]
        last: Option<i64>,
    },
}

/// A day, or a moment, in a deck's own terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Due {
    /// Days since [`Deck::made`].
    Day(i64),
    /// Seconds since 1970.
    At(i64),
}

/// The columns of a table, and which of them hold what.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Table {
    /// Its first few rows, as they are.
    pub rows: Vec<Vec<String>>,
    pub columns: Columns,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Columns {
    pub front: u32,
    pub back: u32,
    #[serde(default)]
    pub tags: Option<u32>,
}

/// Read `bytes`, the contents of a file or a pasted text. What it is, is
/// worked out from the bytes and never from a name. `columns` is which columns
/// of a table to use, when somebody has said.
///
/// Blocking, and slow for a large deck.
pub fn read(bytes: &[u8], columns: Option<Columns>, limits: Limits) -> Result<Deck, ParseError> {
    if bytes.len() as u64 > limits.file {
        return Err(ParseError("This deck is too large to be brought in here.".into()));
    }
    if bytes.starts_with(b"PK\x03\x04") {
        return anki::read(bytes, limits);
    }
    if bytes.starts_with(b"SQLite format 3\0") {
        return Err(ParseError(
            "This is Anki’s own database. In Anki, choose File → Export and bring that file in."
                .into(),
        ));
    }
    table::read(&crate::formats::decode(bytes, false), columns)
}

/// Read a collection, here: what the worker does with one, and what is done in
/// this process where there is no worker. A panic in it is words for the
/// person and nothing worse.
pub fn read_collection(bytes: &[u8]) -> Result<Deck, ParseError> {
    crate::formats::guarded(|| collection::read(bytes))
}
