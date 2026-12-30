//! Payloads for Practice: a topic, one card, case or round of questions, and
//! cards that were deleted together.
//!
//! Capture and restore live in `crate::vault::trash::practice`. A field added
//! here later needs `#[serde(default)]`, so an entry saved before it still
//! reads back.

use serde::{Deserialize, Serialize};

/// A topic and everything that was in it, which its delete takes with it.
///
/// The files the items show are not in here: their references are kept while
/// the topic sits in Recently deleted, as a note's are.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashedPracticeTopic {
    pub topic: crate::practice::PracticeTopic,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<crate::practice::PracticeItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashedPracticeItem {
    pub item: crate::practice::PracticeItem,
}

/// Cards that were deleted at once: a whole deck or set, or the ones somebody
/// picked. One entry, so that Recently deleted is not a thousand lines long.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashedPracticeCards {
    pub items: Vec<crate::practice::PracticeItem>,
}
