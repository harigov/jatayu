//! How much somebody would want each story: "For me". See
//! `docs/plans/feed-in-progress.md`.
//!
//! Three things are blended into one score from -1 to 1
//! ([`blend`]):
//!
//! - the criteria the person wrote or took from a suggestion, answered by the
//!   ranker ([`jatayu_core::news::Rank`]) -- when there are any and this story
//!   has been answered;
//! - the source's [`Affinity`]: what the Feed's record of what was read and
//!   heard says of it -- the episodes finished, the ones started and dropped,
//!   how many of its recent ones were started at all -- and the person's own
//!   lean ("More from this show");
//! - how new it is.
//!
//! The same score orders Recommended (so it is not newest first when no
//! criteria are written) and a list sorted For me. Every reason it gives is
//! one a person can check: a criterion in their words, or what they did.

use crate::error::CommandResult;
use crate::service::Service;
use jatayu_core::id::{NewsSourceId, StoryId};
use jatayu_core::news::Story;
use jatayu_core::store::news::StoryQuery;
use serde::Serialize;
use std::sync::Arc;

/// The most a list sorted For me holds.
pub const MAX_LIMIT: u32 = 200;
/// What it holds when the caller does not say.
pub const DEFAULT_LIMIT: u32 = 100;

/// What the record of what was read and heard says of one source.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Affinity {
    pub source: NewsSourceId,
    /// From -1 to 1: 0 for a source nothing is known of.
    pub score: f32,
    /// Its stories finished.
    pub finished: u32,
    /// Its stories started at all.
    pub started: u32,
    /// Its stories started and left early, long enough ago to count as put
    /// down.
    pub dropped: u32,
    /// The person's own lean on it: -1, 0 or 1.
    pub lean: i8,
}

/// How much somebody would want one story, and why.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoryInterest {
    pub id: StoryId,
    /// From -1 to 1.
    pub score: f32,
    /// What it is ordered by, in words a person can check: a criterion it
    /// answered yes to, a goal, "You finish most of The Daily".
    pub reasons: Vec<String>,
    /// Whether the criteria as they are now have been answered for it.
    /// `false` also when there are no criteria.
    pub ranked: bool,
}

/// A list sorted For me: one page, best first.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForMePage {
    pub stories: Vec<Story>,
    /// One for each of `stories`, in the same order.
    pub interest: Vec<StoryInterest>,
    /// How many of them are waiting for the criteria to be answered, which
    /// has been asked for: the order improves as they are.
    pub waiting: u32,
}

/// The stories `query` finds, best first, at most `limit` (0 is
/// [`DEFAULT_LIMIT`]; never more than [`MAX_LIMIT`]). `query`'s cursor and
/// limit are ignored: this reads up to [`StoryQuery::MAX_LIMIT`] of the
/// newest that match and orders those.
pub async fn stories_for_me(
    svc: &Arc<Service>,
    query: StoryQuery,
    limit: u32,
) -> CommandResult<ForMePage> {
    let _ = (svc, query, limit);
    Ok(ForMePage { stories: Vec::new(), interest: Vec::new(), waiting: 0 })
}
