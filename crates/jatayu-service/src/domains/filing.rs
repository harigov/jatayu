//! Filing -- see [`crate::filing`]: an area for a goal typed without one, and
//! the person's answer to a task or project waiting on a new goal or area.

use crate::command;
use crate::ctx::Ctx;
use crate::error::CommandResult;
use crate::filing::FilingRef;
use crate::service::Service;
use jatayu_core::filing::AreaSuggestion;
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestGoalArea {
    pub title: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnswerFiling {
    pub record: FilingRef,
    pub accept: bool,
}

async fn suggest_goal_area(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SuggestGoalArea,
) -> CommandResult<AreaSuggestion> {
    crate::filing::suggest_goal_area(&svc, args.title, args.notes).await
}

async fn answer_filing(svc: Arc<Service>, _ctx: Ctx, args: AnswerFiling) -> CommandResult<()> {
    crate::filing::answer(&svc, args.record, args.accept).await
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "suggest_goal_area", scope: Purpose, effect: Read,
        args: SuggestGoalArea, returns: "AreaSuggestion",
        signature: &[("title", "string", true), ("notes", "string", false)],
        run: suggest_goal_area,
    },
    command! {
        name: "answer_filing", scope: Purpose, effect: Write,
        change: Task / Updated,
        // Declares `Task/Updated` because the answer is usually about a task, but
        // one about a project writes the project (and the goal or area it makes) and
        // no task at all. The task list reloading for nothing is harmless; the
        // project's own refresh is the interface's, which asks for it.
        unchecked_change: true,
        args: AnswerFiling, returns: "void",
        signature: &[("record", "FilingRef", true), ("accept", "boolean", true)],
        run: answer_filing,
    },
];
