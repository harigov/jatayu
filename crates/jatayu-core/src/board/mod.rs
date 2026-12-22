//! Pages of cards somebody arranges: the Overview, Health's dashboard, the
//! mail home, the Feed's home, Money's overview and Screen time's summary. See
//! `docs/plans/layouts-in-vault.md`.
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

use std::collections::{BTreeMap, BTreeSet};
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
    /// Money's overview.
    Money,
    /// Screen time's summary.
    Screentime,
}

impl BoardId {
    /// Every page, in the order the catalogue and the tools list them.
    pub const ALL: [BoardId; 6] = [
        BoardId::Overview,
        BoardId::Health,
        BoardId::Mail,
        BoardId::Feed,
        BoardId::Money,
        BoardId::Screentime,
    ];

    /// The wire name: `overview`, `health`, `mail`, `feed`, `money`, `screentime`.
    pub fn as_str(self) -> &'static str {
        match self {
            BoardId::Overview => "overview",
            BoardId::Health => "health",
            BoardId::Mail => "mail",
            BoardId::Feed => "feed",
            BoardId::Money => "money",
            BoardId::Screentime => "screentime",
        }
    }

    /// A page by its wire name or by what a person calls it: `home` and
    /// `dashboard` are the Overview, `email` and `inbox` the mail home,
    /// `news` the Feed. Case and spaces do not matter. `None` for anything
    /// else.
    pub fn parse(value: &str) -> Option<BoardId> {
        let key: String = value
            .chars()
            .filter(|c| c.is_ascii_alphabetic())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        match key.as_str() {
            "overview" | "home" | "dashboard" | "homepage" => Some(BoardId::Overview),
            "health" | "healthdashboard" => Some(BoardId::Health),
            "mail" | "email" | "inbox" | "mailhome" => Some(BoardId::Mail),
            "feed" | "news" | "feedhome" => Some(BoardId::Feed),
            "money" | "finance" | "finances" | "moneyoverview" | "moneydashboard" => {
                Some(BoardId::Money)
            }
            "screentime" | "screen" | "screentimesummary" => Some(BoardId::Screentime),
            _ => None,
        }
    }

    /// The page as a sentence names it: "the Overview", "Health's
    /// dashboard", "the mail home", "the Feed's home", "Screen time's
    /// summary".
    pub fn label(self) -> &'static str {
        match self {
            BoardId::Overview => "the Overview",
            BoardId::Health => "Health's dashboard",
            BoardId::Mail => "the mail home",
            BoardId::Feed => "the Feed's home",
            BoardId::Money => "Money's overview",
            BoardId::Screentime => "Screen time's summary",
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
        match value.trim().to_ascii_lowercase().as_str() {
            "small" => Some(CardSize::Small),
            "medium" => Some(CardSize::Medium),
            "large" => Some(CardSize::Large),
            _ => None,
        }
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub money: Option<BoardPage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub screentime: Option<BoardPage>,
}

impl Boards {
    /// The page as arranged, or `None` when it follows its default.
    pub fn page(&self, id: BoardId) -> Option<&BoardPage> {
        match id {
            BoardId::Overview => self.overview.as_ref(),
            BoardId::Health => self.health.as_ref(),
            BoardId::Mail => self.mail.as_ref(),
            BoardId::Feed => self.feed.as_ref(),
            BoardId::Money => self.money.as_ref(),
            BoardId::Screentime => self.screentime.as_ref(),
        }
    }

    /// Put a page in (`Some`) or let it follow its default again (`None`).
    pub fn set_page(&mut self, id: BoardId, page: Option<BoardPage>) {
        match id {
            BoardId::Overview => self.overview = page,
            BoardId::Health => self.health = page,
            BoardId::Mail => self.mail = page,
            BoardId::Feed => self.feed = page,
            BoardId::Money => self.money = page,
            BoardId::Screentime => self.screentime = page,
        }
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
    if cards.len() > MAX_CARDS {
        return Err(Error::Invalid(format!(
            "a page holds at most {MAX_CARDS} cards; this one has {}",
            cards.len()
        )));
    }
    if introduced.len() > MAX_CARDS {
        return Err(Error::Invalid(format!(
            "a page remembers at most {MAX_CARDS} introduced cards; this one has {}",
            introduced.len()
        )));
    }
    let mut seen = BTreeSet::new();
    for card in cards {
        if card.id.is_empty() {
            return Err(Error::Invalid("a card has an empty id".into()));
        }
        if card.id.len() > MAX_ID_LEN {
            return Err(Error::Invalid(format!(
                "card id \"{}\" is longer than {MAX_ID_LEN} bytes",
                card.id
            )));
        }
        if !seen.insert(card.id.as_str()) {
            return Err(Error::Invalid(format!("card id \"{}\" appears more than once", card.id)));
        }
        if card.kind.is_empty() {
            return Err(Error::Invalid(format!("card \"{}\" has an empty type", card.id)));
        }
        if card.kind.len() > MAX_ID_LEN {
            return Err(Error::Invalid(format!(
                "card \"{}\" has a type longer than {MAX_ID_LEN} bytes",
                card.id
            )));
        }
        if let Some(subject) = &card.subject
            && subject.is_empty()
        {
            return Err(Error::Invalid(format!("card \"{}\" has an empty subject", card.id)));
        }
        if let Some(subject) = &card.subject
            && subject.len() > MAX_ID_LEN
        {
            return Err(Error::Invalid(format!(
                "card \"{}\" has a subject longer than {MAX_ID_LEN} bytes",
                card.id
            )));
        }
        if let Some(days) = card.days
            && (days == 0 || days > MAX_DAYS)
        {
            return Err(Error::Invalid(format!(
                "card \"{}\" has a day window of {days}, outside 1..={MAX_DAYS}",
                card.id
            )));
        }
    }
    for kind in introduced {
        if kind.is_empty() {
            return Err(Error::Invalid("an introduced card has an empty type".into()));
        }
        if kind.len() > MAX_ID_LEN {
            return Err(Error::Invalid(format!(
                "introduced type \"{kind}\" is longer than {MAX_ID_LEN} bytes"
            )));
        }
    }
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
        self.cards.iter().find(|card| card.key == key)
    }

    /// The cards `board` offers, in catalogue order.
    pub fn offered_on(&self, board: BoardId) -> Vec<&CardInfo> {
        self.cards.iter().filter(|card| card.boards.contains(&board)).collect()
    }

    /// The page `board` starts as: a fresh copy of its default.
    pub fn default_page(&self, board: BoardId) -> Vec<BoardCard> {
        self.defaults.get(&board).cloned().unwrap_or_default()
    }
}

/// The page `board` shows now: as arranged, or the catalogue's default
/// (with every newcomer counted as seen, as `introduce` in `dashboard.ts`
/// does for a page nobody arranged) when it was never arranged. The second
/// value says which: `true` when it was arranged.
pub fn current_page(boards: &Boards, board: BoardId, now: Timestamp) -> (BoardPage, bool) {
    if let Some(page) = boards.page(board) {
        return (page.clone(), true);
    }
    let cat = catalogue();
    let introduced = if board == BoardId::Overview { cat.introduced.clone() } else { Vec::new() };
    (BoardPage { cards: cat.default_page(board), introduced, updated_at: now }, false)
}

// ---- arranging: the rules `dashboard.ts` applies, for the assistant ------
//
// Each mirrors the function of the same job in `dashboard.ts`, so a card the
// assistant moves lands where a drag would have put it.

/// The first free id for a card of type `kind` on this page: `<kind>:<n>`,
/// counting from 1. `nextId` in `dashboard.ts`.
pub fn next_id(cards: &[BoardCard], kind: &str) -> String {
    let taken: BTreeSet<&str> = cards.iter().map(|card| card.id.as_str()).collect();
    let mut n = 1u64;
    loop {
        let id = format!("{kind}:{n}");
        if !taken.contains(id.as_str()) {
            return id;
        }
        n += 1;
    }
}

/// A new card of `info`'s type with this id, at the size it arrives at and
/// its default window -- `window` when set, else the longest of `windows`,
/// else `None`. `widget` in `dashboard.ts`.
pub fn new_card(info: &CardInfo, subject: Option<String>, id: String) -> BoardCard {
    let days = info.window.or_else(|| info.windows.last().copied());
    BoardCard { id, kind: info.key.clone(), size: info.size, subject, days }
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

/// Where `place` puts a card in `cards`: the index to insert it at.
/// [`Error::NotFound`] when it names a card not on the page.
fn index_of(cards: &[BoardCard], place: &Place) -> Result<usize> {
    let position = |target: &str| {
        cards
            .iter()
            .position(|card| card.id == target)
            .ok_or_else(|| Error::NotFound { kind: CARD, id: target.to_string() })
    };
    match place {
        Place::Top => Ok(0),
        Place::Bottom => Ok(cards.len()),
        Place::Before(target) => position(target),
        Place::After(target) => Ok(position(target)? + 1),
    }
}

/// Put a new card of `info`'s type on the page at `place`, and answer its id.
/// [`Error::NotFound`] when `place` names a card not on the page.
pub fn add_card(
    cards: &mut Vec<BoardCard>,
    info: &CardInfo,
    subject: Option<String>,
    place: &Place,
) -> Result<String> {
    let at = index_of(cards, place)?;
    let id = next_id(cards, &info.key);
    let card = new_card(info, subject, id.clone());
    cards.insert(at, card);
    Ok(id)
}

/// Move the card `id` to `place`. [`Error::NotFound`] when either card is not
/// on the page; moving a card before or after itself is
/// [`Error::Invalid`].
pub fn move_card(cards: &mut Vec<BoardCard>, id: &str, place: &Place) -> Result<()> {
    let from = cards
        .iter()
        .position(|card| card.id == id)
        .ok_or_else(|| Error::NotFound { kind: CARD, id: id.to_string() })?;
    if let Place::Before(target) | Place::After(target) = place {
        if target.as_str() == id {
            return Err(Error::Invalid(format!(
                "card \"{id}\" cannot be moved before or after itself"
            )));
        }
        if !cards.iter().any(|card| card.id.as_str() == target.as_str()) {
            return Err(Error::NotFound { kind: CARD, id: target.to_string() });
        }
    }
    let moved = cards.remove(from);
    let at = index_of(cards, place)?;
    cards.insert(at, moved);
    Ok(())
}

/// Take the card `id` off the page and answer it. [`Error::NotFound`] when it
/// is not there.
pub fn remove_card(cards: &mut Vec<BoardCard>, id: &str) -> Result<BoardCard> {
    let at = cards
        .iter()
        .position(|card| card.id == id)
        .ok_or_else(|| Error::NotFound { kind: CARD, id: id.to_string() })?;
    Ok(cards.remove(at))
}

/// Set the card `id`'s size. [`Error::Invalid`] naming the sizes it may be
/// when its catalogue entry does not list `size` (a card the catalogue no
/// longer has takes any size); [`Error::NotFound`] when it is not on the page.
pub fn resize_card(cards: &mut [BoardCard], id: &str, size: CardSize) -> Result<()> {
    let at = cards
        .iter()
        .position(|card| card.id == id)
        .ok_or_else(|| Error::NotFound { kind: CARD, id: id.to_string() })?;
    let kind = cards[at].kind.clone();
    if let Some(info) = catalogue().card(&kind)
        && !info.sizes.contains(&size)
    {
        let allowed = info.sizes.iter().map(|size| size.as_str()).collect::<Vec<_>>().join(", ");
        return Err(Error::Invalid(format!(
            "card \"{id}\" ({kind}) may be sized {allowed}; not {}",
            size.as_str()
        )));
    }
    cards[at].size = size;
    Ok(())
}

/// Set the card `id`'s day window. [`Error::Invalid`] naming the windows it
/// may take when it has none or `days` is not one of them;
/// [`Error::NotFound`] when it is not on the page.
pub fn set_card_days(cards: &mut [BoardCard], id: &str, days: u32) -> Result<()> {
    let at = cards
        .iter()
        .position(|card| card.id == id)
        .ok_or_else(|| Error::NotFound { kind: CARD, id: id.to_string() })?;
    let kind = cards[at].kind.clone();
    let Some(info) = catalogue().card(&kind) else {
        return Err(Error::Invalid(format!("card \"{id}\" has no window")));
    };
    if info.windows.is_empty() {
        return Err(Error::Invalid(format!("card \"{id}\" has no window")));
    }
    if days == 0 || days > MAX_DAYS || !info.windows.contains(&days) {
        let allowed =
            info.windows.iter().map(|days| days.to_string()).collect::<Vec<_>>().join(", ");
        return Err(Error::Invalid(format!(
            "card \"{id}\" may be set to one of {allowed} days; not {days}"
        )));
    }
    cards[at].days = Some(days);
    Ok(())
}

/// The kind of record [`Error::NotFound`] names for a card.
pub const CARD: &str = "card";

#[cfg(test)]
mod tests {
    use super::*;

    fn make_card(id: &str, kind: &str) -> BoardCard {
        BoardCard {
            id: id.to_string(),
            kind: kind.to_string(),
            size: CardSize::Medium,
            subject: None,
            days: None,
        }
    }

    fn ids(cards: &[BoardCard]) -> Vec<&str> {
        cards.iter().map(|card| card.id.as_str()).collect()
    }

    #[test]
    fn parses_the_boards_and_sizes_by_their_names_and_aliases() {
        assert_eq!(BoardId::parse("overview"), Some(BoardId::Overview));
        assert_eq!(BoardId::parse("Overview"), Some(BoardId::Overview));
        assert_eq!(BoardId::parse("home"), Some(BoardId::Overview));
        assert_eq!(BoardId::parse("Home page"), Some(BoardId::Overview));
        assert_eq!(BoardId::parse("dashboard"), Some(BoardId::Overview));
        assert_eq!(BoardId::parse("homepage"), Some(BoardId::Overview));
        assert_eq!(BoardId::parse("health"), Some(BoardId::Health));
        assert_eq!(BoardId::parse("Health dashboard"), Some(BoardId::Health));
        assert_eq!(BoardId::parse("mail"), Some(BoardId::Mail));
        assert_eq!(BoardId::parse("email"), Some(BoardId::Mail));
        assert_eq!(BoardId::parse("Inbox"), Some(BoardId::Mail));
        assert_eq!(BoardId::parse("mail home"), Some(BoardId::Mail));
        assert_eq!(BoardId::parse("feed"), Some(BoardId::Feed));
        assert_eq!(BoardId::parse("news"), Some(BoardId::Feed));
        assert_eq!(BoardId::parse("feed home"), Some(BoardId::Feed));
        assert_eq!(BoardId::parse("screentime"), Some(BoardId::Screentime));
        assert_eq!(BoardId::parse("Screen time"), Some(BoardId::Screentime));
        assert_eq!(BoardId::parse("something else"), None);
        assert_eq!(BoardId::parse(""), None);

        assert_eq!(CardSize::parse("small"), Some(CardSize::Small));
        assert_eq!(CardSize::parse("MEDIUM"), Some(CardSize::Medium));
        assert_eq!(CardSize::parse(" Large "), Some(CardSize::Large));
        assert_eq!(CardSize::parse("wide"), None);
    }

    #[test]
    fn check_page_refuses_what_may_not_be_stored() {
        let valid = make_card("brief:1", "brief");
        assert!(check_page(std::slice::from_ref(&valid), &["brief".to_string()]).is_ok());

        let duplicate = [valid.clone(), valid.clone()];
        assert!(matches!(check_page(&duplicate, &[]), Err(Error::Invalid(_))));

        let too_many: Vec<BoardCard> =
            (0..=MAX_CARDS).map(|i| make_card(&format!("brief:{i}"), "brief")).collect();
        assert!(matches!(check_page(&too_many, &[]), Err(Error::Invalid(_))));

        let too_many_introduced: Vec<String> =
            (0..=MAX_CARDS).map(|i| format!("kind{i}")).collect();
        assert!(matches!(check_page(&[], &too_many_introduced), Err(Error::Invalid(_))));

        let empty_type = [make_card("brief:1", "")];
        match check_page(&empty_type, &[]) {
            Err(Error::Invalid(message)) => {
                assert!(message.contains("brief:1"), "names the card: {message}");
                assert!(message.contains("empty type"), "says what is wrong: {message}");
            }
            other => panic!("expected Invalid, got {other:?}"),
        }

        let zero_days = [BoardCard { days: Some(0), ..make_card("brief:1", "brief") }];
        assert!(matches!(check_page(&zero_days, &[]), Err(Error::Invalid(_))));

        let too_long = [make_card("brief:1", &"x".repeat(MAX_ID_LEN + 1))];
        assert!(matches!(check_page(&too_long, &[]), Err(Error::Invalid(_))));

        let empty_subject =
            [BoardCard { subject: Some(String::new()), ..make_card("brief:1", "brief") }];
        assert!(matches!(check_page(&empty_subject, &[]), Err(Error::Invalid(_))));

        assert!(matches!(check_page(&[], &[String::new()]), Err(Error::Invalid(_))));
    }

    #[test]
    fn ids_are_counted_from_one_and_reuse_a_gap() {
        let cards = [make_card("brief:1", "brief")];
        assert_eq!(next_id(&cards, "brief"), "brief:2");
        let gapped = [make_card("brief:1", "brief"), make_card("brief:3", "brief")];
        assert_eq!(next_id(&gapped, "brief"), "brief:2");
        assert_eq!(next_id(&gapped, "karma"), "karma:1");
    }

    #[test]
    fn a_new_card_takes_its_default_size_and_window() {
        let cat = catalogue();
        let plain = cat.card("brief").expect("brief");
        let card = new_card(plain, None, "brief:1".to_string());
        assert_eq!(card.size, plain.size);
        assert_eq!(card.days, None);

        let windowed = cat.card("topSenders").expect("topSenders");
        let card = new_card(windowed, None, "topSenders:1".to_string());
        assert_eq!(card.days, windowed.window);
        assert_eq!(card.days, Some(30));

        let longest = cat.card("trackerChart").expect("trackerChart");
        let card = new_card(longest, Some("t1".to_string()), "trackerChart:1".to_string());
        assert_eq!(card.days, Some(90));
        assert_eq!(card.subject.as_deref(), Some("t1"));
    }

    #[test]
    fn add_card_places_a_card_at_every_place() {
        let info = catalogue().card("brief").expect("brief");

        let mut cards = vec![make_card("x:1", "brief"), make_card("brief:1", "brief")];
        let id = add_card(&mut cards, info, None, &Place::Top).unwrap();
        assert_eq!(id, "brief:2");
        assert_eq!(ids(&cards), ["brief:2", "x:1", "brief:1"]);

        let id = add_card(&mut cards, info, None, &Place::Bottom).unwrap();
        assert_eq!(id, "brief:3");
        assert_eq!(ids(&cards), ["brief:2", "x:1", "brief:1", "brief:3"]);

        let id = add_card(&mut cards, info, None, &Place::Before("x:1".to_string())).unwrap();
        assert_eq!(id, "brief:4");
        assert_eq!(ids(&cards), ["brief:2", "brief:4", "x:1", "brief:1", "brief:3"]);

        let id = add_card(&mut cards, info, None, &Place::After("brief:1".to_string())).unwrap();
        assert_eq!(id, "brief:5");
        assert_eq!(ids(&cards), ["brief:2", "brief:4", "x:1", "brief:1", "brief:5", "brief:3"]);

        let before = cards.clone();
        let err = add_card(&mut cards, info, None, &Place::Before("missing:1".to_string()))
            .expect_err("names a card not on the page");
        assert!(matches!(err, Error::NotFound { kind: CARD, id } if id == "missing:1"));
        assert_eq!(cards, before, "a refused add leaves the page as it was");
    }

    #[test]
    fn move_card_moves_at_every_place_and_refuses_itself() {
        let mut cards = vec![
            make_card("a:1", "a"),
            make_card("b:1", "b"),
            make_card("c:1", "c"),
            make_card("d:1", "d"),
        ];

        move_card(&mut cards, "d:1", &Place::Top).unwrap();
        assert_eq!(ids(&cards), ["d:1", "a:1", "b:1", "c:1"]);

        move_card(&mut cards, "d:1", &Place::Bottom).unwrap();
        assert_eq!(ids(&cards), ["a:1", "b:1", "c:1", "d:1"]);

        move_card(&mut cards, "d:1", &Place::Before("b:1".to_string())).unwrap();
        assert_eq!(ids(&cards), ["a:1", "d:1", "b:1", "c:1"]);

        move_card(&mut cards, "a:1", &Place::After("c:1".to_string())).unwrap();
        assert_eq!(ids(&cards), ["d:1", "b:1", "c:1", "a:1"]);

        move_card(&mut cards, "b:1", &Place::Before("c:1".to_string())).unwrap();
        assert_eq!(
            ids(&cards),
            ["d:1", "b:1", "c:1", "a:1"],
            "a move that changes nothing is fine"
        );

        let err = move_card(&mut cards, "b:1", &Place::Before("b:1".to_string()))
            .expect_err("before itself");
        assert!(matches!(err, Error::Invalid(_)));
        let err = move_card(&mut cards, "b:1", &Place::After("b:1".to_string()))
            .expect_err("after itself");
        assert!(matches!(err, Error::Invalid(_)));

        let err = move_card(&mut cards, "missing:1", &Place::Top)
            .expect_err("moves a card not on the page");
        assert!(matches!(err, Error::NotFound { kind: CARD, .. }));
        let err = move_card(&mut cards, "b:1", &Place::Before("missing:1".to_string()))
            .expect_err("places before a card not on the page");
        assert!(matches!(err, Error::NotFound { kind: CARD, .. }));
    }

    #[test]
    fn resize_card_refuses_a_size_the_catalogue_does_not_list() {
        let mut cards = [make_card("brief:1", "brief"), make_card("old:1", "goneCard")];
        resize_card(&mut cards, "brief:1", CardSize::Medium).unwrap();
        assert_eq!(cards[0].size, CardSize::Medium);
        let err =
            resize_card(&mut cards, "brief:1", CardSize::Small).expect_err("brief is never small");
        match err {
            Error::Invalid(message) => {
                assert!(message.contains("medium"), "names the sizes: {message}");
                assert!(message.contains("large"), "names the sizes: {message}");
            }
            other => panic!("expected Invalid, got {other:?}"),
        }
        resize_card(&mut cards, "old:1", CardSize::Small).unwrap();
        assert_eq!(
            cards[1].size,
            CardSize::Small,
            "a card the catalogue no longer has takes any size"
        );
        let err =
            resize_card(&mut cards, "missing:1", CardSize::Small).expect_err("not on the page");
        assert!(matches!(err, Error::NotFound { kind: CARD, .. }));
    }

    #[test]
    fn set_card_days_takes_only_the_catalogues_windows() {
        let mut cards = [make_card("topSenders:1", "topSenders"), make_card("brief:1", "brief")];
        set_card_days(&mut cards, "topSenders:1", 30).unwrap();
        assert_eq!(cards[0].days, Some(30));
        let err = set_card_days(&mut cards, "topSenders:1", 10).expect_err("not offered");
        match err {
            Error::Invalid(message) => {
                assert!(message.contains("7"), "names the windows: {message}");
                assert!(message.contains("90"), "names the windows: {message}");
            }
            other => panic!("expected Invalid, got {other:?}"),
        }
        let err = set_card_days(&mut cards, "brief:1", 30).expect_err("has no window");
        match err {
            Error::Invalid(message) => assert!(message.contains("no window"), "{message}"),
            other => panic!("expected Invalid, got {other:?}"),
        }
        let mut unknown = [make_card("gone:1", "goneCard")];
        assert!(matches!(set_card_days(&mut unknown, "gone:1", 30), Err(Error::Invalid(_))));
        assert!(matches!(
            set_card_days(&mut cards, "missing:1", 30),
            Err(Error::NotFound { kind: CARD, .. })
        ));
    }

    #[test]
    fn current_page_answers_the_default_until_a_page_is_arranged() {
        let now = Timestamp::from_second(1_790_000_000).unwrap();
        let (page, arranged) = current_page(&Boards::default(), BoardId::Overview, now);
        let cat = catalogue();
        assert!(!arranged);
        assert_eq!(page.cards, cat.default_page(BoardId::Overview));
        assert_eq!(page.introduced, cat.introduced);
        for kind in &cat.introduced {
            assert!(page.introduced.contains(kind), "{kind} is counted as seen");
        }
        assert_eq!(page.updated_at, now);

        let (health, arranged) = current_page(&Boards::default(), BoardId::Health, now);
        assert!(!arranged);
        assert_eq!(health.cards, cat.default_page(BoardId::Health));
        assert!(health.introduced.is_empty());

        let stored = BoardPage {
            cards: vec![make_card("brief:1", "brief")],
            introduced: vec!["brief".to_string()],
            updated_at: now,
        };
        let mut boards = Boards::default();
        boards.set_page(BoardId::Overview, Some(stored.clone()));
        assert_eq!(boards.page(BoardId::Overview), Some(&stored));
        let (page, arranged) = current_page(&boards, BoardId::Overview, now);
        assert!(arranged);
        assert_eq!(page, stored);
    }

    #[test]
    fn the_catalogue_parses_and_every_default_card_is_offered_on_its_board() {
        let cat = catalogue();
        assert!(!cat.cards.is_empty());
        assert!(!cat.introduced.is_empty());
        for board in BoardId::ALL {
            let defaults = cat.default_page(board);
            assert!(!defaults.is_empty(), "{board:?} has a default page");
            let offered = cat.offered_on(board);
            for card in &defaults {
                assert!(
                    offered.iter().any(|info| info.key == card.kind),
                    "default card {} is not offered on {board:?}",
                    card.kind
                );
            }
        }
    }
}
