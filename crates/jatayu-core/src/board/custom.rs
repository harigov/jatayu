//! Custom cards: a card somebody writes in HTML and CSS, to put a quote or a
//! picture on a page. See `docs/plans/custom-cards.md`.
//!
//! A [`CustomCard`] is a record of its own, and a page places it by
//! reference: a [`BoardCard`] whose type is [`CUSTOM`] and whose subject is
//! the card's id, as a tracker's chart names its tracker. One card may be on
//! several pages, and one taken off every page is still kept.
//!
//! What is kept is what was written. It is cleaned each time it is read to be
//! drawn (`jatayu_mail::custom_card`), and drawn in a frame that runs nothing.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::{BoardCard, BoardId, Boards};
use crate::error::{Error, Result};
use crate::id::{CustomCardId, FileId};

pub use crate::record::aad::boards::custom_card_aad;

/// The type, in the catalogue, of the card that draws a [`CustomCard`].
pub const CUSTOM: &str = "custom";

/// The longest name, in characters. A title over a card.
pub const MAX_NAME_CHARS: usize = 80;
/// The most HTML one card may hold, in bytes, its CSS included: a small picture
/// written into it as `data:` fits, a photograph does not (that is what Files is
/// for).
pub const MAX_HTML_BYTES: usize = 300_000;
/// The most custom cards a vault keeps.
pub const MAX_CUSTOM_CARDS: usize = 200;

/// A card of somebody's own. See the module docs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CustomCard {
    pub id: CustomCardId,
    /// What it is called: in Add a card, in its menu, and over it when
    /// [`heading`](Self::heading) is on.
    pub name: String,
    /// What it shows, as written, with its CSS in a `<style>`.
    #[serde(default)]
    pub html: String,
    /// Whether the name is drawn over the card. Off, the HTML runs to the
    /// card's edges.
    #[serde(default)]
    pub heading: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl CustomCard {
    pub fn new(name: impl Into<String>, now: Timestamp) -> Self {
        Self {
            id: CustomCardId::new(),
            name: name.into(),
            html: String::new(),
            heading: false,
            created_at: now,
            updated_at: now,
        }
    }

    pub fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() {
            return Err(Error::Invalid("a custom card needs a name".into()));
        }
        if self.name.chars().count() > MAX_NAME_CHARS {
            return Err(Error::Invalid(format!(
                "a custom card’s name is at most {MAX_NAME_CHARS} characters"
            )));
        }
        if self.html.len() > MAX_HTML_BYTES {
            return Err(Error::Invalid(format!(
                "a custom card is at most {} KB. Keep large pictures in Files",
                MAX_HTML_BYTES / 1000
            )));
        }
        Ok(())
    }

    /// Whether this is what somebody means by `named`: its id, or its name
    /// whatever its case.
    pub fn answers_to(&self, named: &str) -> bool {
        let named = named.trim();
        self.id.to_string() == named || self.name.trim().to_lowercase() == named.to_lowercase()
    }
}

/// The custom card a card on a page shows, if that is what it is. `None` for
/// every other card, and for a custom one that names nothing readable.
pub fn shown_by(card: &BoardCard) -> Option<CustomCardId> {
    (card.kind == CUSTOM).then(|| CustomCardId::parse(card.subject.as_deref()?).ok()).flatten()
}

/// The pages a custom card is on, in the pages' own order.
pub fn pages_with(boards: &Boards, id: CustomCardId) -> Vec<BoardId> {
    BoardId::ALL
        .into_iter()
        .filter(|&board| {
            boards
                .page(board)
                .is_some_and(|page| page.cards.iter().any(|card| shown_by(card) == Some(id)))
        })
        .collect()
}

/// Take a custom card off every page it is on.
pub fn take_off_pages(boards: &mut Boards, id: CustomCardId, now: Timestamp) {
    for board in pages_with(boards, id) {
        let Some(mut page) = boards.page(board).cloned() else { continue };
        page.cards.retain(|card| shown_by(card) != Some(id));
        page.updated_at = now;
        boards.set_page(board, Some(page));
    }
}

/// The file a picture's address names, when it is one of the vault's own:
/// `files:` and an id, and nothing else.
pub fn file_named(address: &str) -> Option<FileId> {
    FileId::parse(address.trim().strip_prefix("files:")?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{BoardPage, CardSize};

    fn now() -> Timestamp {
        Timestamp::from_second(1_790_000_000).unwrap()
    }

    fn placed(id: &str, subject: Option<String>) -> BoardCard {
        BoardCard {
            id: id.into(),
            kind: id.split(':').next().unwrap().into(),
            size: CardSize::Medium,
            subject,
            days: None,
        }
    }

    #[test]
    fn a_name_is_needed_and_has_a_length() {
        let mut card = CustomCard::new("  ", now());
        assert!(card.validate().is_err());
        card.name = "é".repeat(MAX_NAME_CHARS);
        assert!(card.validate().is_ok(), "counted in characters, not bytes");
        card.name.push('é');
        assert!(card.validate().is_err());
    }

    #[test]
    fn a_card_too_large_to_keep_says_where_pictures_go() {
        let mut card = CustomCard::new("Art", now());
        card.html = "x".repeat(MAX_HTML_BYTES + 1);
        assert!(card.validate().unwrap_err().to_string().contains("Files"));
    }

    #[test]
    fn a_card_answers_to_its_id_and_to_its_name() {
        let card = CustomCard::new("Morning quote", now());
        assert!(card.answers_to(&card.id.to_string()));
        assert!(card.answers_to(" morning QUOTE "));
        assert!(!card.answers_to("quote"));
    }

    /// Off every page it was on, and nothing else moved.
    #[test]
    fn taking_a_card_off_the_pages_leaves_the_rest() {
        let card = CustomCard::new("Quote", now());
        let other = CustomCard::new("Art", now());
        let page = |cards| BoardPage { cards, introduced: Vec::new(), updated_at: now() };
        let mut boards = Boards::default();
        boards.set_page(
            BoardId::Overview,
            Some(page(vec![
                placed("custom:1", Some(card.id.to_string())),
                placed("brief:1", None),
                placed("custom:2", Some(other.id.to_string())),
                placed("custom:3", Some(card.id.to_string())),
            ])),
        );
        boards.set_page(BoardId::Mail, Some(page(vec![placed("custom:1", None)])));
        assert_eq!(pages_with(&boards, card.id), vec![BoardId::Overview]);

        take_off_pages(&mut boards, card.id, now());
        let left: Vec<&str> = boards
            .page(BoardId::Overview)
            .unwrap()
            .cards
            .iter()
            .map(|card| card.id.as_str())
            .collect();
        assert_eq!(left, ["brief:1", "custom:2"]);
        assert_eq!(boards.page(BoardId::Mail).unwrap().cards.len(), 1);
        assert!(pages_with(&boards, card.id).is_empty());
    }

    #[test]
    fn only_files_and_an_id_names_a_file() {
        let id = FileId::new();
        assert_eq!(file_named(&format!(" files:{id} ")), Some(id));
        assert_eq!(file_named(&format!("files:{id}?x=1")), None);
        assert_eq!(file_named("https://example.com/a.png"), None);
        assert_eq!(file_named("files:"), None);
    }
}
