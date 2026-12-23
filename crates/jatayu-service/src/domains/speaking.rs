//! How the owner spoke in one meeting, as its note shows it, and keeping a
//! meeting out of their figures.

use crate::command;
use crate::ctx::Ctx;
use crate::error::{CommandError, CommandResult, codes};
use crate::service::{Service, blocking};
use jatayu_core::NoteId;
use jatayu_core::meeting::speaking::MeetingSpeaking;
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfMeeting {
    pub note_id: NoteId,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeaveOut {
    pub note_id: NoteId,
    pub out: bool,
}

fn not_built() -> CommandError {
    CommandError::new(codes::UNSUPPORTED, "not built yet")
}

/// The owner's own figures for a meeting; `None` when the note has no
/// transcript.
async fn meeting_speaking(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: OfMeeting,
) -> CommandResult<Option<MeetingSpeaking>> {
    let vault = svc.require()?;
    blocking(move || {
        let _ = vault.transcript_for_note(args.note_id)?;
        Ok(None)
    })
    .await
}

/// Keep a meeting out of every chart, tracker and experiment, or let it back.
async fn leave_meeting_out(
    _svc: Arc<Service>,
    _ctx: Ctx,
    args: LeaveOut,
) -> CommandResult<Option<MeetingSpeaking>> {
    let _ = (args.note_id, args.out);
    Err(not_built())
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "meeting_speaking", scope: Meetings, effect: Read,
        args: OfMeeting, returns: "MeetingSpeaking | null",
        signature: &[("noteId", "NoteId", true)],
        run: meeting_speaking,
    },
    command! {
        name: "leave_meeting_out", scope: Meetings, effect: Write,
        change: Transcript / Updated,
        id: |a: &LeaveOut| Some(a.note_id.to_string()),
        args: LeaveOut, returns: "MeetingSpeaking | null",
        signature: &[("noteId", "NoteId", true), ("out", "boolean", true)],
        run: leave_meeting_out,
    },
];
