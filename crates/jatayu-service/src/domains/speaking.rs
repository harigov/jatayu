//! How the owner spoke in one meeting, as its note shows it, and keeping a
//! meeting out of their figures.

use crate::command;
use crate::ctx::Ctx;
use crate::error::CommandResult;
use crate::events::{Change, Kind, Op};
use crate::service::{Service, blocking};
use jatayu_core::id::TranscriptId;
use jatayu_core::measure::{Access, ObservationQuery, Origin, eloquence as scores};
use jatayu_core::meeting::speaking::{self, MeetingSpeaking};
use jatayu_core::meeting::{Stage, Transcript, eloquence};
use jatayu_core::{NoteId, Vault};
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

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfTranscript {
    pub id: TranscriptId,
}

/// `transcript`'s meeting as `access` may see it.
pub(super) fn shown(
    vault: &Vault,
    access: &Access,
    transcript: &Transcript,
) -> jatayu_core::Result<MeetingSpeaking> {
    // What is stored, which is what the charts draw.
    let observation = if vault.supports_observations() {
        let origin = Origin::transcript(transcript.id);
        let query = ObservationQuery { app: Some("meetings".into()), ..Default::default() };
        vault.observations(access, &query)?.into_iter().find(|o| o.origin == origin)
    } else {
        None
    };
    let rate_first = eloquence::held_back(transcript, vault.eloquence_trusted()?.as_deref());
    let mut observation = observation.filter(|_| !transcript.left_out);
    if rate_first && let Some(o) = &mut observation {
        o.values.retain(|key, _| !scores::ALL.contains(&key.as_str()));
    }
    let why_none = match &observation {
        Some(_) => None,
        None => Some(why_none(vault, transcript)),
    };
    let judged = transcript
        .eloquence
        .clone()
        .filter(|e| !rate_first && e.judged_from == eloquence::judged_from(transcript));
    Ok(MeetingSpeaking {
        observation,
        why_none,
        left_out: transcript.left_out,
        eloquence: judged,
        rate_first,
        scoring: vault.meeting_settings()?.eloquence.enabled,
    })
}

fn why_none(vault: &Vault, transcript: &Transcript) -> String {
    // A transcript from before parts were kept is waiting either for its
    // recording or for the pass over past meetings.
    let writing = transcript.parts.is_empty()
        && !transcript.left_out
        && transcript
            .recording_id
            .and_then(|id| vault.recording(id).ok())
            .is_some_and(|r| !matches!(r.stage, Stage::Done | Stage::Failed { .. }));
    let reason = if writing {
        Some("Its notes are still being written.".to_string())
    } else {
        speaking::why_none(transcript)
    };
    reason.unwrap_or_else(|| "It has not been worked out yet.".to_string())
}

/// The owner's own figures for a meeting; `None` when the note has no
/// transcript.
async fn meeting_speaking(
    svc: Arc<Service>,
    ctx: Ctx,
    args: OfMeeting,
) -> CommandResult<Option<MeetingSpeaking>> {
    let vault = svc.require()?;
    let access = ctx.access();
    blocking(move || {
        let Some(transcript) = vault.transcript_for_note(args.note_id)? else { return Ok(None) };
        Ok(Some(shown(&vault, &access, &transcript)?))
    })
    .await
}

/// The note a transcript is under, which a point of a chart is opened at;
/// `None` once it is gone.
async fn transcript_note(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: OfTranscript,
) -> CommandResult<Option<NoteId>> {
    svc.on_vault(move |vault| match vault.transcript(args.id) {
        Ok(transcript) => Ok(Some(transcript.note_id)),
        Err(e) if e.code() == "not_found" => Ok(None),
        Err(e) => Err(e),
    })
    .await
}

/// Keep a meeting out of every chart, tracker and experiment, or let it back.
async fn leave_meeting_out(
    svc: Arc<Service>,
    ctx: Ctx,
    args: LeaveOut,
) -> CommandResult<Option<MeetingSpeaking>> {
    let vault = svc.require()?;
    let access = ctx.access();
    let now = svc.now();
    let (answer, changed) = blocking(move || {
        let changed = vault.leave_meeting_out(args.note_id, args.out, now)?;
        let transcript = vault.transcript_for_note(args.note_id)?;
        let answer = match &transcript {
            Some(t) => Some(shown(&vault, &access, t)?),
            None => None,
        };
        Ok((answer, transcript.filter(|_| changed).map(|t| t.id)))
    })
    .await?;
    // A command announces one kind of record; the figures are a second.
    if let Some(id) = changed {
        svc.events().changed(Change {
            kind: Kind::Observation,
            op: Op::Updated,
            id: Some(id.to_string()),
            ids: Vec::new(),
            origin: ctx.origin(),
        });
    }
    Ok(answer)
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "meeting_speaking", scope: Meetings, effect: Read,
        args: OfMeeting, returns: "MeetingSpeaking | null",
        signature: &[("noteId", "NoteId", true)],
        run: meeting_speaking,
    },
    command! {
        name: "transcript_note", scope: Meetings, effect: Read,
        args: OfTranscript, returns: "NoteId | null",
        signature: &[("id", "TranscriptId", true)],
        run: transcript_note,
    },
    command! {
        name: "leave_meeting_out", scope: Meetings, effect: Write,
        change: Transcript / Updated,
        args: LeaveOut, returns: "MeetingSpeaking | null",
        signature: &[("noteId", "NoteId", true), ("out", "boolean", true)],
        run: leave_meeting_out,
    },
];
