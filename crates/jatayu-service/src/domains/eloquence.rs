//! Scoring how well the owner put it in a meeting, and checking that the
//! scores mean anything before they are drawn. See
//! `jatayu_core::meeting::eloquence` and `crate::meeting::eloquence`.

use crate::command;
use crate::ctx::Ctx;
use crate::error::{CommandError, CommandResult, codes};
use crate::service::Service;
use jatayu_core::NoteId;
use jatayu_core::meeting::eloquence::{Eloquence, EloquenceCheckView};
use serde::Deserialize;
use std::sync::Arc;

use super::Nothing;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfMeeting {
    pub note_id: NoteId,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RateMeeting {
    pub note_id: NoteId,
    /// 1 to 10; `None` takes it back.
    #[serde(default)]
    pub rating: Option<u8>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrustEloquence {
    pub trusted: bool,
}

fn not_built() -> CommandError {
    CommandError::new(codes::UNSUPPORTED, "not built yet")
}

/// Score one meeting now, whatever the setting for new ones.
async fn score_eloquence(
    _svc: Arc<Service>,
    _ctx: Ctx,
    _args: OfMeeting,
) -> CommandResult<Eloquence> {
    Err(not_built())
}

/// How the check of the scores is going.
async fn eloquence_check(
    _svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<EloquenceCheckView> {
    Err(not_built())
}

/// Score the check's meetings twice each, in the background.
async fn start_eloquence_check(
    _svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<EloquenceCheckView> {
    Err(not_built())
}

/// The owner's own mark for a meeting, given without seeing the score.
async fn rate_eloquence(
    _svc: Arc<Service>,
    _ctx: Ctx,
    args: RateMeeting,
) -> CommandResult<EloquenceCheckView> {
    let _ = (args.note_id, args.rating);
    Err(not_built())
}

/// Start, or stop, drawing the scores and offering trackers for them.
async fn trust_eloquence(
    _svc: Arc<Service>,
    _ctx: Ctx,
    args: TrustEloquence,
) -> CommandResult<EloquenceCheckView> {
    let _ = args.trusted;
    Err(not_built())
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "score_eloquence", scope: Meetings, effect: Write,
        change: Transcript / Updated,
        id: |a: &OfMeeting| Some(a.note_id.to_string()),
        args: OfMeeting, returns: "Eloquence",
        signature: &[("noteId", "NoteId", true)],
        run: score_eloquence,
    },
    command! {
        name: "eloquence_check", scope: Meetings, effect: Read,
        args: Nothing, returns: "EloquenceCheckView", signature: &[],
        run: eloquence_check,
    },
    command! {
        name: "start_eloquence_check", scope: Meetings, effect: Write,
        change: Transcript / Updated,
        args: Nothing, returns: "EloquenceCheckView", signature: &[],
        run: start_eloquence_check,
    },
    command! {
        name: "rate_eloquence", scope: Meetings, effect: Write,
        change: Transcript / Updated,
        id: |a: &RateMeeting| Some(a.note_id.to_string()),
        args: RateMeeting, returns: "EloquenceCheckView",
        signature: &[("noteId", "NoteId", true), ("rating", "number | null", false)],
        run: rate_eloquence,
    },
    command! {
        name: "trust_eloquence", scope: Meetings, effect: Write,
        change: Settings / Updated,
        args: TrustEloquence, returns: "EloquenceCheckView",
        signature: &[("trusted", "boolean", true)],
        run: trust_eloquence,
    },
];
