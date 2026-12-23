//! Feedback -- see [`jatayu_core::agent::growth`] and `docs/plans/growth.md`.
//!
//! Scoped `Agent`, as the rest of the assistant's book is: the view About
//! you, the Home card and the hints draw, the person's answer to a note, what
//! they are working on, and how often feedback comes and where the assistant
//! may look -- a field of the assistant's settings with a save of its own. The
//! person's part in one meeting (`talk_stats`) and everybody's
//! (`meeting_voices`) are scoped `Meetings`, as its transcript is.

use std::sync::Arc;

use jatayu_core::AgentSettings;
use jatayu_core::NoteId;
use jatayu_core::agent::growth::{GrowthFocus, GrowthResponse, GrowthSettings, GrowthView};
use jatayu_core::measure::{Access, Circumstance, ObservationQuery, Origin, context, meetings};
use jatayu_core::meeting::speaking;
use jatayu_core::meeting::talk::{
    TalkStats, Voice, owner_level_db, talk_stats as count_talk, usual_level_db, voices,
};
use serde::Deserialize;

use super::Nothing;
use crate::command;
use crate::ctx::{Ctx, Scope};
use crate::error::CommandResult;
use crate::service::{Service, blocking};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RespondGrowthNote {
    pub id: String,
    pub response: GrowthResponse,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveGrowthFocus {
    pub focus: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveGrowthSettings {
    pub settings: GrowthSettings,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TalkStatsArgs {
    pub note_id: NoteId,
}

/// The owner's day now: it turns at four in the morning.
fn today(svc: &Service, vault: &jatayu_core::Vault) -> CommandResult<jiff::civil::Date> {
    let tz = vault.agent_settings()?.zone();
    Ok(jatayu_core::agent::proactive::owner_day(svc.now(), &tz))
}

/// `view` as `ctx` may see it. The view is scoped `Agent`, but the writing
/// review in it quotes the person's sent mail and what they said in meetings,
/// and lists promises made in both: a caller that may not reach mail (or
/// meetings) is given the patterns without those quotes and without those
/// promises, as `talk_stats` is scoped `Meetings` for the same reason.
fn for_caller(mut view: GrowthView, ctx: &Ctx) -> GrowthView {
    use jatayu_core::agent::growth::WritingChannel;
    let (mail, meetings) = (ctx.holds(Scope::Mail), ctx.holds(Scope::Meetings));
    let may = |c: &WritingChannel| match c {
        WritingChannel::Mail => mail,
        WritingChannel::Meetings => meetings,
        WritingChannel::Chat => true,
    };
    if let Some(review) = view.writing.as_mut() {
        for p in &mut review.patterns {
            if !p.channels.iter().all(may) {
                p.examples.clear();
            }
        }
        review.promises.retain(|p| may(&p.channel));
    }
    view
}

/// Feedback as the interface draws it.
async fn growth(svc: Arc<Service>, ctx: Ctx, _args: Nothing) -> CommandResult<GrowthView> {
    let vault = svc.require()?;
    let service = svc.clone();
    let view = blocking(move || Ok(vault.growth_view(today(&service, &vault)?)?)).await?;
    Ok(for_caller(view, &ctx))
}

/// The person's answer to a note, from its buttons.
async fn respond_growth_note(
    svc: Arc<Service>,
    ctx: Ctx,
    args: RespondGrowthNote,
) -> CommandResult<GrowthView> {
    let vault = svc.require()?;
    let service = svc.clone();
    let view = blocking(move || {
        let day = today(&service, &vault)?;
        Ok(vault.respond_growth(&args.id, args.response, day, service.now())?)
    })
    .await?;
    Ok(for_caller(view, &ctx))
}

/// Replace what the person is working on.
async fn save_growth_focus(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SaveGrowthFocus,
) -> CommandResult<Vec<GrowthFocus>> {
    let vault = svc.require()?;
    let service = svc.clone();
    blocking(move || {
        let day = today(&service, &vault)?;
        Ok(vault.save_growth_focus(&args.focus, day)?)
    })
    .await
}

/// How often feedback may come and where the assistant may look; answers
/// with the assistant's settings as stored. Its own command, so a whole
/// settings save from another window never puts back an older choice.
async fn save_growth_settings(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SaveGrowthSettings,
) -> CommandResult<AgentSettings> {
    svc.on_vault(move |vault| vault.save_growth_settings(args.settings)).await
}

/// The person's part in the meeting whose words are in note `note_id`;
/// nothing when it has no transcript or the transcript cannot tell them
/// apart.
async fn talk_stats(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: TalkStatsArgs,
) -> CommandResult<Option<TalkStats>> {
    let vault = svc.require()?;
    blocking(move || Ok(vault.transcript_for_note(args.note_id)?.as_ref().and_then(count_talk)))
        .await
}

/// The most earlier meetings the person's usual level is taken over.
const USUAL_MEETINGS: usize = 10;

/// How loud the person usually is on the microphone the meeting in note
/// `except` was recorded with, from their newest other meetings on it. `None`
/// when that microphone is not known or changed part way, with too few to
/// say, and when the vault cannot be read, as nothing that shows it should
/// fail for it. Blocking.
pub(crate) fn usual_level(vault: &jatayu_core::Vault, except: NoteId) -> Option<f32> {
    let transcript = vault.transcript_for_note(except).ok()??;
    let mic @ Circumstance::Text(_) = speaking::microphone(&transcript)? else { return None };
    let this = Origin::transcript(transcript.id);
    let query = ObservationQuery { app: Some("meetings".into()), ..Default::default() };
    // The owner's own loudness, for what already shows them this meeting.
    let observations = vault.observations(&Access::everything(), &query).ok()?;
    let levels: Vec<f32> = observations
        .iter()
        .rev()
        .filter(|o| o.origin != this && o.context.get(context::MIC) == Some(&mic))
        .filter_map(|o| o.values.get(meetings::LOUDNESS))
        .filter(|v| v.method == speaking::LOUDNESS_METHOD)
        .take(USUAL_MEETINGS)
        .map(|v| v.value as f32)
        .collect();
    usual_level_db(&levels)
}

/// Everybody's part in the meeting whose words are in note `note_id`, who
/// said most first; empty when it has no transcript or the voices cannot be
/// told apart.
async fn meeting_voices(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: TalkStatsArgs,
) -> CommandResult<Vec<Voice>> {
    let vault = svc.require()?;
    blocking(move || {
        let Some(transcript) = vault.transcript_for_note(args.note_id)? else {
            return Ok(Vec::new());
        };
        // Earlier meetings are only read when there is a level to set
        // against them.
        let usual = owner_level_db(&transcript).and_then(|_| usual_level(&vault, args.note_id));
        Ok(voices(&transcript, usual))
    })
    .await
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "growth", scope: Agent, effect: Read,
        args: Nothing, returns: "GrowthView", signature: &[],
        run: growth,
    },
    command! {
        name: "respond_growth_note", scope: Agent, effect: Write,
        change: AssistantBook / Updated,
        args: RespondGrowthNote, returns: "GrowthView",
        signature: &[("id", "string", true), ("response", "GrowthResponse", true)],
        run: respond_growth_note,
    },
    command! {
        name: "save_growth_focus", scope: Agent, effect: Write,
        change: AssistantBook / Updated,
        args: SaveGrowthFocus, returns: "GrowthFocus[]",
        signature: &[("focus", "string[]", true)],
        run: save_growth_focus,
    },
    command! {
        name: "save_growth_settings", scope: Agent, effect: Write,
        change: Settings / Updated,
        args: SaveGrowthSettings, returns: "AgentSettings",
        signature: &[("settings", "GrowthSettings", true)],
        run: save_growth_settings,
    },
    command! {
        name: "talk_stats", scope: Meetings, effect: Read,
        args: TalkStatsArgs, returns: "TalkStats | null",
        signature: &[("noteId", "NoteId", true)],
        run: talk_stats,
    },
    command! {
        name: "meeting_voices", scope: Meetings, effect: Read,
        args: TalkStatsArgs, returns: "Voice[]",
        signature: &[("noteId", "NoteId", true)],
        run: meeting_voices,
    },
];
