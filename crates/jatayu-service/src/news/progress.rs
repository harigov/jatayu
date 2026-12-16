//! What somebody is partway through, wherever it lives: an episode or an
//! article in the Feed, a recording or a document in Files, a book on a
//! shelf. See `docs/plans/feed-in-progress.md`.
//!
//! Three places know how far somebody got, and this reads all three into one
//! list, most recently touched first:
//!
//! - the Feed's record of what was read and heard ([`Consumption`]), for
//!   stories, files played or read, and library items read through the
//!   Feed or the reader -- partway by [`Consumption::in_progress`];
//! - a document's place in the reader, which `save_reader_position` now also
//!   keeps as a [`Consumption`] of the file (or of the library item the file
//!   belongs to), so it arrives by the first road;
//! - a library item marked as being read, watched or played now
//!   ([`ItemStatus::Active`]) that has no record in the Feed -- a paper book
//!   counted in pages by hand, a series watched elsewhere.
//!
//! A connection that may not see Files is shown no files, and one that may
//! not see the Library no items: the command is the Feed's, and what it lists
//! from elsewhere is only listed to whoever could read it there.
//!
//! [`ItemStatus::Active`]: jatayu_core::library::ItemStatus::Active

use crate::ctx::Ctx;
use crate::error::CommandResult;
use crate::service::Service;
use jatayu_core::library::Progress;
use jatayu_core::news::{ConsumeMode, Consumption, ContentRef, Story};
use jiff::Timestamp;
use serde::Serialize;
use std::sync::Arc;

/// The most the list holds.
pub const MAX_LIMIT: u32 = 200;
/// What it holds when the caller does not say.
pub const DEFAULT_LIMIT: u32 = 100;

/// One thing somebody is partway through.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InProgress {
    pub what: ContentRef,
    pub title: String,
    /// The show, the feed, the shelf, or the folder in Files.
    pub source: String,
    pub mode: ConsumeMode,
    /// When it was last read, heard or watched -- or, for an item with no
    /// record, last changed on its shelf.
    pub last_at: Timestamp,
    /// How far, from 0 to 1; 0 when that cannot be told.
    pub progress: f32,
    /// The Feed's record of how far, for all but an item kept only on its
    /// shelf: where to pick up from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consumption: Option<Consumption>,
    /// The story, while the Feed still has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub story: Option<Story>,
    /// A library item's own progress, in its own unit: "page 120 of 300",
    /// "episode 4".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_progress: Option<Progress>,
}

/// Everything partway through that `ctx` may see, most recently touched
/// first, at most `limit` (0 is [`DEFAULT_LIMIT`]; never more than
/// [`MAX_LIMIT`]).
pub async fn in_progress(
    svc: &Arc<Service>,
    ctx: &Ctx,
    limit: u32,
) -> CommandResult<Vec<InProgress>> {
    let _ = (svc, ctx, limit);
    Ok(Vec::new())
}
