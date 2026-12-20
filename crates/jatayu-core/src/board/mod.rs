//! Pages of cards somebody arranges: the Overview, Health's dashboard, the
//! mail home and the Feed's home. See `docs/plans/layouts-in-vault.md`.
//!
//! # Why this is in the vault
//!
//! The pages used to be kept in the interface's own storage, one copy per
//! window, as chrome. Two things changed that. The assistant arranges them
//! now ("put the brief above everything else on the Overview"), and it runs
//! here, where a window's storage cannot be reached. And a page arranged on
//! the laptop should be the page the phone and the machine under the desk
//! open on. So every arranged page is one sealed singleton, [`Boards`], and a
//! page never arranged is absent from it and follows the catalogue's default.
//!
//! # Where the catalogue comes from
//!
//! What cards exist, which page offers which, what sizes and day windows
//! each may take, and what each page starts as, are decided by the interface
//! (`WIDGETS`, `offeredOn`, `defaultLayout`, `defaultBoard` and `INTRODUCED`
//! in `ui/src/lib/dashboard.ts`). `npm --prefix ui run gen:cards` writes them
//! to `cards.json` beside this file, and `ui/scripts/cards.test.mjs` fails
//! when the committed file no longer matches -- the generated command
//! client's arrangement, the other way round. Nothing here hard-codes a card.
//!
//! # What is checked where
//!
//! [`check_page`] bounds what any caller may store: lengths, counts, ids
//! unique on a page. It does not refuse a card type it does not know, because
//! the interface that wrote it may be a newer build than this one (a phone
//! app ahead of its server), and the interface reads a page forgivingly. The
//! assistant's own changes go through the arranging rules below, which only
//! ever place cards the catalogue offers on that page.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// The most cards one page may hold. Far past any page a person arranges:
/// the catalogue has under seventy cards.
pub const MAX_CARDS: usize = 200;
/// The longest card id, card type or subject id taken.
pub const MAX_ID_LEN: usize = 128;
/// The longest day window a card may be set to, in days.
pub const MAX_DAYS: u32 = 3_660;

/// Which page of cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum BoardId {
    /// The Overview: offers every card.
    Overview,
    /// Health's dashboard.
    Health,
    /// The mail home: the reading pane with no thread open.
    Mail,
    /// The Feed's home: the reading pane with no story open.
    Feed,
}

impl BoardId {
    /// Every page, in the order the catalogue and the tools list them.
    pub const ALL: [BoardId; 4] = [BoardId::Overview, BoardId::Health, BoardId::Mail, BoardId::Feed];

    /// The wire name: `overview`, `health`, `mail`, `feed`.
    pub fn as_str(self) -> &'static str {
        match self {
            BoardId::Overview => "overview",
            BoardId::Health => "health",
            BoardId::Mail => "mail",
            BoardId::Feed => "feed",
        }
    }

    /// A page by its wire name or by what a person calls it: `home` and
    /// `dashboard` are the Overview, `email` and `inbox` the mail home,
    /// `news` the Feed. Case and spaces do not matter. `None` for anything
    /// else.
    pub fn parse(value: &str) -> Option<BoardId> {
        let _ = value;
        None
    }

    /// The page as a sentence names it: "the Overview", "Health's
    /// dashboard", "the mail home", "the Feed's home".
    pub fn label(self) -> &'static str {
        match self {
            BoardId::Overview => "the Overview",
            BoardId::Health => "Health's dashboard",
            BoardId::Mail => "the mail home",
            BoardId::Feed => "the Feed's home",
        }
    }
}

/// How wide a card is, in the page's six-column grid. `WidgetSize` in
/// `dashboard.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum CardSize {
    Small,
    Medium,
    Large,
}

impl CardSize {
    /// The wire name: `small`, `medium`, `large`.
    pub fn as_str(self) -> &'static str {
        match self {
            CardSize::Small => "small",
            CardSize::Medium => "medium",
            CardSize::Large => "large",
        }
    }

    /// A size by its wire name, case-insensitively; `None` for anything else.
    pub fn parse(value: &str) -> Option<CardSize> {
        let _ = value;
        None
    }
}

/// One card placed on a page. `Widget` in `dashboard.ts`, field for field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BoardCard {
    /// This card, as distinct from another of the same type on the page:
    /// `<type>:<n>`, the first free `n` -- see [`next_id`].
    pub id: String,
    /// Which card: a key of the catalogue (`brief`, `healthSleep`).
    #[serde(rename = "type")]
    pub kind: String,
    pub size: CardSize,
    /// Which record the card is about, for a card that asks for one (a
    /// tracker's id). `None` until chosen, and for every other card.
    #[serde(default)]
    pub subject: Option<String>,
    /// The day window, for a card that has one; `None` for every other card.
    #[serde(default)]
    pub days: Option<u32>,
}

/// One arranged page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BoardPage {
    /// The cards, in the order they are drawn.
    pub cards: Vec<BoardCard>,
    /// Which of the catalogue's newcomers ([`Catalogue::introduced`]) this
    /// page has already been shown, so a card somebody removed is not put
    /// back at the top. Only the Overview uses it; empty on the others.
    #[serde(default)]
    pub introduced: Vec<String>,
    /// When it was last arranged, by anyone.
    pub updated_at: Timestamp,
}

/// Every arranged page: the vault's one sealed record of them. A page never
/// arranged -- or put back to its default -- is `None` and follows the
/// catalogue's default page, so a card the catalogue adds to a default later
/// reaches it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct Boards {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overview: Option<BoardPage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health: Option<BoardPage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mail: Option<BoardPage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feed: Option<BoardPage>,
}

impl Boards {
    /// The page as arranged, or `None` when it follows its default.
    pub fn page(&self, id: BoardId) -> Option<&BoardPage> {
        let _ = id;
        None
    }

    /// Put a page in (`Some`) or let it follow its default again (`None`).
    pub fn set_page(&mut self, id: BoardId, page: Option<BoardPage>) {
        let _ = (id, page);
    }
}

/// The additional authenticated data the [`Boards`] record is sealed under.
pub fn boards_aad() -> Vec<u8> {
    b"jatayu.boards.v1".to_vec()
}

/// What may be stored as a page, from any caller: at most [`MAX_CARDS`]
/// cards and as many `introduced` entries; every id, type, subject and
/// introduced entry non-empty (bar a `None` subject) and at most
/// [`MAX_ID_LEN`] bytes; `days`, when set, in `1..=MAX_DAYS`; no two cards
/// with one id. [`Error::Invalid`] naming the first thing wrong otherwise.
/// Card types the catalogue does not know are allowed -- see the module doc.
pub fn check_page(cards: &[BoardCard], introduced: &[String]) -> Result<()> {
    let _ = (cards, introduced);
    Ok(())
}

// ---- the catalogue ------------------------------------------------------

/// One card the interface can draw: a `WIDGETS` entry, as `cards.json`
/// carries it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardInfo {
    /// The card's type, as [`BoardCard::kind`] names it.
    pub key: String,
    /// Its heading.
    pub label: String,
    /// One line: what it answers.
    pub note: String,
    /// The app whose data it shows (`health`, `mail`, `assistant`...).
    pub app: String,
    /// The size it arrives at.
    pub size: CardSize,
    /// The sizes it may be.
    pub sizes: Vec<CardSize>,
    /// The day windows it may be set to, longest last; empty when it has none.
    pub windows: Vec<u32>,
    /// The window it arrives at, when not the longest.
    pub window: Option<u32>,
    /// What kind of record it asks to be about (`tracker`), or `None`.
    pub subject: Option<String>,
    /// The pages that offer it. Always includes the Overview.
    pub boards: Vec<BoardId>,
}

/// The whole of `cards.json`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalogue {
    /// Every card, in the catalogue's own order.
    pub cards: Vec<CardInfo>,
    /// The page each board starts as, and goes back to.
    pub defaults: BTreeMap<BoardId, Vec<BoardCard>>,
    /// Cards added to the catalogue after pages were already arranged, each
    /// put at the top of an arranged Overview once. `INTRODUCED` in
    /// `dashboard.ts`; see `introduce` there.
    pub introduced: Vec<String>,
}

/// The catalogue, read from `cards.json` once.
pub fn catalogue() -> &'static Catalogue {
    static CATALOGUE: OnceLock<Catalogue> = OnceLock::new();
    CATALOGUE.get_or_init(|| {
        serde_json::from_str(include_str!("cards.json"))
            .expect("cards.json is written by `npm --prefix ui run gen:cards` and parses")
    })
}

impl Catalogue {
    /// The card with this key, if there is one.
    pub fn card(&self, key: &str) -> Option<&CardInfo> {
        let _ = key;
        None
    }

    /// The cards `board` offers, in catalogue order.
    pub fn offered_on(&self, board: BoardId) -> Vec<&CardInfo> {
        let _ = board;
        Vec::new()
    }

    /// The page `board` starts as: a fresh copy of its default.
    pub fn default_page(&self, board: BoardId) -> Vec<BoardCard> {
        let _ = board;
        Vec::new()
    }
}

/// The page `board` shows now: as arranged, or the catalogue's default
/// (with every newcomer counted as seen, as `introduce` in `dashboard.ts`
/// does for a page nobody arranged) when it was never arranged. The second
/// value says which: `true` when it was arranged.
pub fn current_page(boards: &Boards, board: BoardId, now: Timestamp) -> (BoardPage, bool) {
    let _ = (boards, board);
    (BoardPage { cards: Vec::new(), introduced: Vec::new(), updated_at: now }, false)
}

// ---- arranging: the rules `dashboard.ts` applies, for the assistant ------
//
// Each mirrors the function of the same job in `dashboard.ts`, so a card the
// assistant moves lands where a drag would have put it.

/// The first free id for a card of type `kind` on this page: `<kind>:<n>`,
/// counting from 1. `nextId` in `dashboard.ts`.
pub fn next_id(cards: &[BoardCard], kind: &str) -> String {
    let _ = (cards, kind);
    String::new()
}

/// A new card of `info`'s type with this id, at the size it arrives at and
/// its default window -- `window` when set, else the longest of `windows`,
/// else `None`. `widget` in `dashboard.ts`.
pub fn new_card(info: &CardInfo, subject: Option<String>, id: String) -> BoardCard {
    BoardCard { id, kind: info.key.clone(), size: info.size, subject, days: None }
}

/// Where a card goes on a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// Above every other card.
    Top,
    /// Below every other card.
    Bottom,
    /// Just in front of the card with this id.
    Before(String),
    /// Just after the card with this id.
    After(String),
}

/// Put a new card of `info`'s type on the page at `place`, and answer its id.
/// [`Error::NotFound`] when `place` names a card not on the page.
pub fn add_card(
    cards: &mut Vec<BoardCard>,
    info: &CardInfo,
    subject: Option<String>,
    place: &Place,
) -> Result<String> {
    let _ = (cards, info, subject, place);
    Err(Error::Invalid(String::new()))
}

/// Move the card `id` to `place`. [`Error::NotFound`] when either card is not
/// on the page; moving a card before or after itself is
/// [`Error::Invalid`].
pub fn move_card(cards: &mut Vec<BoardCard>, id: &str, place: &Place) -> Result<()> {
    let _ = (cards, id, place);
    Ok(())
}

/// Take the card `id` off the page and answer it. [`Error::NotFound`] when it
/// is not there.
pub fn remove_card(cards: &mut Vec<BoardCard>, id: &str) -> Result<BoardCard> {
    let _ = (cards, id);
    Err(Error::Invalid(String::new()))
}

/// Set the card `id`'s size. [`Error::Invalid`] naming the sizes it may be
/// when its catalogue entry does not list `size` (a card the catalogue no
/// longer has takes any size); [`Error::NotFound`] when it is not on the page.
pub fn resize_card(cards: &mut [BoardCard], id: &str, size: CardSize) -> Result<()> {
    let _ = (cards, id, size);
    Ok(())
}

/// Set the card `id`'s day window. [`Error::Invalid`] naming the windows it
/// may take when it has none or `days` is not one of them;
/// [`Error::NotFound`] when it is not on the page.
pub fn set_card_days(cards: &mut [BoardCard], id: &str, days: u32) -> Result<()> {
    let _ = (cards, id, days);
    Ok(())
}

/// The kind of record [`Error::NotFound`] names for a card.
pub const CARD: &str = "card";
