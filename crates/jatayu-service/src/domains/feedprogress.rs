//! In progress, For me, and the suggestions and leans that teach the Feed
//! what somebody wants. See `crate::news::{progress, interest, suggest}` and
//! `docs/plans/feed-in-progress.md`.
//!
//! Thin doors: the work is in those modules and in
//! `jatayu_core::vault::listening`.

use std::sync::Arc;

use serde::Deserialize;

use crate::command;
use crate::ctx::Ctx;
use crate::error::CommandResult;
use crate::news::interest::{self, ForMePage};
use crate::news::progress::{self, InProgress};
use crate::news::{rank, suggest};
use crate::service::Service;
use jatayu_core::id::NewsSourceId;
use jatayu_core::news::FeedSettings;
use jatayu_core::store::news::StoryQuery;

use super::Nothing;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InProgressArgs {
    /// At most this many; 100 when left out, and never more than 200.
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoriesForMe {
    /// Which stories: its sources, unread or saved only. Its cursor and limit
    /// are not read.
    pub query: StoryQuery,
    /// At most this many; 100 when left out, and never more than 200.
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnswerSuggestion {
    pub id: String,
    /// Take it as a criterion, or never suggest it again.
    pub accept: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetSourceLean {
    pub source: NewsSourceId,
    /// 1 more of it, -1 less of it, 0 neither.
    pub lean: i8,
}

/// Everything partway through, most recently touched first.
async fn in_progress(
    svc: Arc<Service>,
    ctx: Ctx,
    args: InProgressArgs,
) -> CommandResult<Vec<InProgress>> {
    progress::in_progress(&svc, &ctx, args.limit.unwrap_or(0)).await
}

/// Stories best first, for a list sorted For me.
async fn stories_for_me(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: StoriesForMe,
) -> CommandResult<ForMePage> {
    interest::stories_for_me(&svc, args.query, args.limit.unwrap_or(0)).await
}

/// Suggest descriptions for the ranking now.
async fn suggest_criteria(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<FeedSettings> {
    suggest::suggest_now(&svc).await
}

/// Take a suggestion as a criterion, or decline it.
async fn answer_suggestion(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: AnswerSuggestion,
) -> CommandResult<FeedSettings> {
    let saved = svc.on_vault(move |vault| vault.answer_suggestion(&args.id, args.accept)).await?;
    // A criterion taken changes what every rank must have answered.
    if args.accept {
        rank::wake(&svc);
    }
    Ok(saved)
}

/// More, or less, of one source.
async fn set_source_lean(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SetSourceLean,
) -> CommandResult<FeedSettings> {
    let saved = svc.on_vault(move |vault| vault.set_source_lean(args.source, args.lean)).await?;
    // Recommended's order leans with it.
    rank::forget_window(&svc);
    Ok(saved)
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "in_progress", scope: News, effect: Read,
        args: InProgressArgs, returns: "InProgress[]",
        signature: &[("limit", "number | null", false)],
        run: in_progress,
    },
    command! {
        name: "stories_for_me", scope: News, effect: Read,
        args: StoriesForMe, returns: "ForMePage",
        signature: &[("query", "StoryQuery", true), ("limit", "number | null", false)],
        run: stories_for_me,
    },
    command! {
        name: "suggest_criteria", scope: News, effect: Write,
        change: Settings / Updated,
        args: Nothing, returns: "FeedSettings", signature: &[],
        run: suggest_criteria,
    },
    command! {
        name: "answer_suggestion", scope: News, effect: Write,
        change: Settings / Updated,
        args: AnswerSuggestion, returns: "FeedSettings",
        signature: &[("id", "string", true), ("accept", "boolean", true)],
        run: answer_suggestion,
    },
    command! {
        name: "set_source_lean", scope: News, effect: Write,
        change: Settings / Updated,
        args: SetSourceLean, returns: "FeedSettings",
        signature: &[("source", "NewsSourceId", true), ("lean", "number", true)],
        run: set_source_lean,
    },
];
