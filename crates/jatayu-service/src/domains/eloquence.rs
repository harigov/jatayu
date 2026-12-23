//! Scoring how well the owner put it in a meeting, and checking that the
//! scores mean anything before they are drawn. See
//! `jatayu_core::meeting::eloquence` and `crate::meeting::eloquence`.

use crate::command;
use crate::ctx::Ctx;
use crate::error::CommandResult;
use crate::meeting::eloquence;
use crate::service::Service;
use jatayu_core::NoteId;
use jatayu_core::meeting::eloquence::EloquenceCheckView;
use jatayu_core::meeting::speaking::MeetingSpeaking;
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

/// Score one meeting now, whatever the setting for new ones. Answers what the
/// meeting now shows, which leaves the score out while it is to be rated.
async fn score_eloquence(
    svc: Arc<Service>,
    ctx: Ctx,
    args: OfMeeting,
) -> CommandResult<MeetingSpeaking> {
    let transcript = eloquence::score_now(&svc, args.note_id).await?;
    let access = ctx.access();
    svc.on_vault(move |vault| super::speaking::shown(vault, &access, &transcript)).await
}

/// How the check of the scores is going.
async fn eloquence_check(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<EloquenceCheckView> {
    eloquence::check_view(&svc).await
}

/// Score the check's meetings twice each, in the background.
async fn start_eloquence_check(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<EloquenceCheckView> {
    eloquence::start_check(&svc).await
}

/// The owner's own mark for a meeting, given without seeing the score.
async fn rate_eloquence(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: RateMeeting,
) -> CommandResult<EloquenceCheckView> {
    eloquence::rate(&svc, args.note_id, args.rating).await
}

/// Start, or stop, drawing the scores and offering trackers for them.
async fn trust_eloquence(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: TrustEloquence,
) -> CommandResult<EloquenceCheckView> {
    eloquence::trust(&svc, args.trusted).await
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "score_eloquence", scope: Meetings, effect: Write,
        change: Transcript / Updated,
        args: OfMeeting, returns: "MeetingSpeaking",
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
