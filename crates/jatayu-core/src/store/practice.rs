//! Storage for Practice: topics, and the cards, cases, rounds of questions,
//! chapters and sets in them.
//!
//! Two tables. In the clear: which topic an item is in, which of the five it
//! is, whether a model still has work to do on it, and when it was made and
//! changed. That is what a topic's page, a topic's delete and the background
//! sweep are queried by. Sealed: everything anybody wrote or answered, and
//! with it when a card is due and how well it is known. A database can
//! therefore say that somebody has forty cards in one topic -- never what is
//! on them, nor how they are doing.
//!
//! A topic's delete takes its items with it, in one transaction.
//!
//! See [`crate::practice`] for the records.

use crate::Result;
use crate::id::{PracticeItemId, PracticeTopicId};
use crate::practice::{PracticeItem, PracticeKind, PracticeTopic};
pub use crate::record::aad::practice::{practice_item_aad, practice_topic_aad};
use serde::{Deserialize, Serialize};

/// Which items. Everything by default.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PracticeQuery {
    pub topic_id: Option<PracticeTopicId>,
    /// Only those in no topic. `topic_id` is passed over.
    pub unsorted: bool,
    /// Keep only these kinds. Empty means any.
    pub kinds: Vec<PracticeKind>,
    /// Only those a model still has work to do on.
    pub working: bool,
}

impl PracticeQuery {
    pub fn topic(id: PracticeTopicId) -> Self {
        Self { topic_id: Some(id), ..Self::default() }
    }

    pub fn working() -> Self {
        Self { working: true, ..Self::default() }
    }

    pub fn matches(&self, item: &PracticeItem) -> bool {
        let topic = if self.unsorted {
            item.topic_id.is_none()
        } else {
            self.topic_id.is_none_or(|topic| item.topic_id == Some(topic))
        };
        topic
            && (self.kinds.is_empty() || self.kinds.contains(&item.kind()))
            && (!self.working || item.work.is_some())
    }

    /// Filter, oldest first. Done here as well as in SQL so that two backends
    /// cannot disagree about where a tie goes.
    pub fn apply(&self, mut items: Vec<PracticeItem>) -> Vec<PracticeItem> {
        items.retain(|item| self.matches(item));
        items.sort_by(|a, b| a.created_at.cmp(&b.created_at).then_with(|| a.id.cmp(&b.id)));
        items
    }
}

/// What a backend must do to hold Practice.
pub trait PracticeStore: Send + Sync {
    /// By when they were made, oldest first.
    fn list_practice_topics(&self) -> Result<Vec<PracticeTopic>>;
    fn get_practice_topic(&self, id: PracticeTopicId) -> Result<PracticeTopic>;
    /// Idempotent: saving the same topic twice leaves one.
    fn put_practice_topic(&self, topic: &PracticeTopic) -> Result<()>;
    /// Delete a topic and every item in it, or none of them. Deleting one
    /// that is not there is not an error.
    fn delete_practice_topic(&self, id: PracticeTopicId) -> Result<()>;

    fn list_practice_items(&self, query: &PracticeQuery) -> Result<Vec<PracticeItem>>;
    fn get_practice_item(&self, id: PracticeItemId) -> Result<PracticeItem>;
    fn put_practice_item(&self, item: &PracticeItem) -> Result<()>;
    /// Save all of `items`, or none of them.
    fn put_practice_items(&self, items: &[PracticeItem]) -> Result<()>;
    /// Deleting one that is not there is not an error.
    fn delete_practice_item(&self, id: PracticeItemId) -> Result<()>;
    /// Delete all of `ids`, or none of them. One that is not there is passed
    /// over.
    fn delete_practice_items(&self, ids: &[PracticeItemId]) -> Result<()>;
}
