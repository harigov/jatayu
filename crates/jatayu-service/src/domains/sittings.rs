//! The commands for sessions done step by step (`jatayu_core::sitting`): what
//! there is to start, starting one, what is pressed while it is under way, the
//! lists saved to be done again, and the two things a model is asked
//! ([`crate::session_asks`]).
//!
//! Starting and finishing write more than the command names: saved sessions, a
//! workout, a task, time on the calendar. Each of those is announced when it
//! happened, by [`announce_written`].

use std::sync::Arc;

use jatayu_core::agent::LinkCard;
use jatayu_core::record::RecordKind;
use jatayu_core::sitting::{
    Act, SavedSession, SessionLook, SessionsOverview, Sitting, SittingFrom, StampedAct, TodayChange,
};
use jatayu_core::websearch::video_book::how_key;
use jatayu_core::{SavedSessionId, SittingId, Vault};
use serde::Deserialize;

use super::Nothing;
use super::writing::said_as_it_is;
use crate::command;
use crate::ctx::{Ctx, Scope};
use crate::error::CommandResult;
use crate::events::{Change, Kind, Op};
use crate::how_to::{self, HowTo};
use crate::service::{Service, blocking};
use crate::session_asks::{self, DraftedSession, SuggestedChange};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewSitting {
    pub from: SittingFrom,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartSitting {
    pub from: SittingFrom,
    #[serde(default)]
    pub change: Option<TodayChange>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SittingRef {
    pub id: SittingId,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActOnSitting {
    pub id: SittingId,
    pub acts: Vec<StampedAct>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewSavedSession {
    pub name: String,
    pub look: SessionLook,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSavedSession {
    pub session: SavedSession,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedSessionRef {
    pub id: SavedSessionId,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftSession {
    pub text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestToday {
    pub text: String,
    #[serde(default)]
    pub from: Option<SittingFrom>,
    #[serde(default)]
    pub id: Option<SittingId>,
}

/// How a step is done. `exercise` is its id where it is an exercise, which can
/// be empty, and nothing for any other step.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HowToDo {
    pub what: String,
    #[serde(default)]
    pub exercise: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HowToVideo {
    pub what: String,
    #[serde(default)]
    pub exercise: Option<String>,
    /// Not the one there is.
    #[serde(default)]
    pub another: bool,
}

// ---- what else was written --------------------------------------------------

/// Run what may start or finish a session, and say whether it changed Health's
/// settings, where saved workouts and their weights are. They are no record, so
/// nothing else would notice. They are only read when `lifting`.
pub(crate) fn watching_settings<T>(
    vault: &Vault,
    lifting: bool,
    run: impl FnOnce() -> jatayu_core::Result<T>,
) -> jatayu_core::Result<(T, bool)> {
    let settings = || lifting.then(|| vault.health_settings().ok()).flatten();
    let before = settings();
    let out = run()?;
    Ok((out, before != settings()))
}

/// Announce what starting or finishing a session wrote besides the session.
/// Each kind only when `touched` has one, and Health's settings when `settings`.
/// With no origin: the window that pressed Finish did not write the workout or
/// the block itself, and has to read them like any other.
pub(crate) fn announce_written(svc: &Service, touched: &[(RecordKind, String)], settings: bool) {
    const WRITTEN: &[Kind] = &[
        Kind::SavedSession,
        Kind::Workout,
        Kind::Task,
        Kind::Block,
        Kind::Journal,
        Kind::Entry,
        Kind::Reading,
        Kind::Goal,
    ];
    let sink = svc.events();
    for &kind in WRITTEN {
        crate::events::emit_touched(sink.as_ref(), None, touched, kind, Op::Updated);
    }
    if settings {
        sink.changed(Change::new(Kind::Settings, Op::Updated));
    }
}

// ---- sittings ---------------------------------------------------------------

async fn sessions_overview(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<SessionsOverview> {
    let now = svc.now();
    svc.on_vault(move |vault| vault.sessions_overview(now)).await
}

async fn preview_sitting(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: PreviewSitting,
) -> CommandResult<Sitting> {
    let vault = svc.require()?;
    let now = svc.now();
    blocking(move || vault.preview_sitting(&args.from, now).map_err(said_as_it_is)).await
}

async fn start_sitting(svc: Arc<Service>, _ctx: Ctx, args: StartSitting) -> CommandResult<Sitting> {
    let vault = svc.require()?;
    let now = svc.now();
    let (sitting, settings) = blocking(move || {
        // Only a ready-made one is kept as it is started.
        let kit = matches!(args.from, SittingFrom::Kit { .. });
        watching_settings(&vault, kit, || {
            vault.start_sitting(&args.from, args.change.as_ref(), now)
        })
        .map_err(said_as_it_is)
    })
    .await?;
    announce_written(&svc, &crate::touched::current(), settings);
    how_to::ahead::look_up(&svc, sitting.to_show());
    Ok(sitting)
}

async fn sitting(svc: Arc<Service>, _ctx: Ctx, args: SittingRef) -> CommandResult<Sitting> {
    svc.on_vault(move |vault| vault.sitting(args.id)).await
}

async fn act_on_sitting(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ActOnSitting,
) -> CommandResult<Sitting> {
    let vault = svc.require()?;
    let now = svc.now();
    let changed = args.acts.iter().any(|a| matches!(a.act, Act::Change { .. }));
    let (sitting, settings) = blocking(move || {
        let lifting = !vault.sitting(args.id)?.exercises.is_empty();
        watching_settings(&vault, lifting, || vault.act_on_sitting(args.id, &args.acts, now))
            .map_err(said_as_it_is)
    })
    .await?;
    announce_written(&svc, &crate::touched::current(), settings);
    if changed {
        how_to::ahead::look_up(&svc, sitting.to_show());
    }
    Ok(sitting)
}

// ---- saved sessions ---------------------------------------------------------

async fn saved_sessions(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<Vec<SavedSession>> {
    svc.on_vault_listing(|vault| vault.saved_sessions()).await
}

/// A blank one, saved nowhere until `save_saved_session`.
async fn new_saved_session(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: NewSavedSession,
) -> CommandResult<SavedSession> {
    Ok(SavedSession::new(args.name, args.look, svc.now()))
}

async fn save_saved_session(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SaveSavedSession,
) -> CommandResult<SavedSession> {
    let vault = svc.require()?;
    let mut session = args.session;
    session.updated_at = svc.now();
    let session =
        blocking(move || vault.save_saved_session(&session).map_err(said_as_it_is)).await?;
    how_to::ahead::look_up_saved(&svc, &session);
    Ok(session)
}

async fn delete_saved_session(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SavedSessionRef,
) -> CommandResult<()> {
    svc.on_vault(move |vault| vault.delete_saved_session(args.id)).await
}

// ---- asked of a model -------------------------------------------------------

async fn draft_session(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: DraftSession,
) -> CommandResult<DraftedSession> {
    session_asks::draft(&svc, &args.text).await
}

async fn suggest_today(
    svc: Arc<Service>,
    ctx: Ctx,
    args: SuggestToday,
) -> CommandResult<SuggestedChange> {
    let health = ctx.holds(Scope::Health);
    session_asks::suggest(&svc, health, &args.text, args.from, args.id).await
}

// ---- how a step is done -----------------------------------------------------

/// What is known of how a step is done, and the video found for it before.
/// Nobody is asked anything.
async fn how_to(svc: Arc<Service>, ctx: Ctx, args: HowToDo) -> CommandResult<HowTo> {
    let health = ctx.holds(Scope::Health);
    // Before reading: what is found in between is read, or asked for again.
    let key = how_key(args.exercise.as_deref().unwrap_or_default(), &args.what);
    let looking = svc.state.how_to.is_looking(&key);
    svc.on_vault(move |vault| {
        let known = how_to::how_it_is_done(vault, health, args.exercise.as_deref(), &args.what)?;
        Ok(HowTo { looking, ..known })
    })
    .await
}

/// A video of how a step is done, looked for on YouTube when none is kept or
/// `another` is wanted.
async fn how_to_video(svc: Arc<Service>, _ctx: Ctx, args: HowToVideo) -> CommandResult<LinkCard> {
    // Not from the lock screen, for `web_search`'s reason.
    let vault = svc.require_unlocked()?;
    how_to::find_video(&vault, args.exercise.as_deref(), &args.what, args.another).await
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "sessions_overview", scope: All, effect: Read,
        args: Nothing, returns: "SessionsOverview", signature: &[],
        run: sessions_overview,
    },
    command! {
        name: "preview_sitting", scope: All, effect: Read,
        args: PreviewSitting, returns: "Sitting",
        signature: &[("from", "SittingFrom", true)],
        run: preview_sitting,
    },
    command! {
        name: "start_sitting", scope: All, effect: Write,
        change: Sitting / Updated,
        args: StartSitting, returns: "Sitting",
        signature: &[("from", "SittingFrom", true), ("change", "TodayChange | null", false)],
        run: start_sitting,
    },
    command! {
        name: "sitting", scope: All, effect: Read,
        // Polled while a clock runs, which is not somebody at the keyboard.
        idle: true,
        args: SittingRef, returns: "Sitting",
        signature: &[("id", "SittingId", true)],
        run: sitting,
    },
    command! {
        name: "act_on_sitting", scope: All, effect: Write,
        change: Sitting / Updated,
        id: |a: &ActOnSitting| Some(a.id.to_string()),
        args: ActOnSitting, returns: "Sitting",
        signature: &[("id", "SittingId", true), ("acts", "StampedAct[]", true)],
        run: act_on_sitting,
    },
    command! {
        name: "saved_sessions", scope: All, effect: Read,
        args: Nothing, returns: "SavedSession[]", signature: &[],
        run: saved_sessions,
    },
    command! {
        name: "new_saved_session", scope: All, effect: Read,
        args: NewSavedSession, returns: "SavedSession",
        signature: &[("name", "string", true), ("look", "SessionLook", true)],
        run: new_saved_session,
    },
    command! {
        name: "save_saved_session", scope: All, effect: Write,
        change: SavedSession / Updated,
        id: |a: &SaveSavedSession| Some(a.session.id.to_string()),
        records: Saves("a saved session", "saved sessions", SavedSession),
        args: SaveSavedSession, returns: "SavedSession",
        signature: &[("session", "SavedSession", true)],
        run: save_saved_session,
    },
    command! {
        name: "delete_saved_session", scope: All, effect: Destructive,
        change: SavedSession / Deleted,
        id: |a: &SavedSessionRef| Some(a.id.to_string()),
        records: Deletes("a saved session", "saved sessions", SavedSession),
        args: SavedSessionRef, returns: "void",
        signature: &[("id", "SavedSessionId", true)],
        run: delete_saved_session,
    },
    command! {
        name: "draft_session", scope: All, effect: Read,
        args: DraftSession, returns: "DraftedSession",
        signature: &[("text", "string", true)],
        run: draft_session,
    },
    command! {
        name: "suggest_today", scope: All, effect: Read,
        args: SuggestToday, returns: "SuggestedChange",
        signature: &[
            ("text", "string", true),
            ("from", "SittingFrom | null", false),
            ("id", "SittingId | null", false),
        ],
        run: suggest_today,
    },
    command! {
        name: "how_to", scope: All, effect: Read,
        args: HowToDo, returns: "HowTo",
        signature: &[("what", "string", true), ("exercise", "string | null", false)],
        run: how_to,
    },
    command! {
        name: "how_to_video", scope: Web, effect: Write,
        // Keeps which video it is. Whoever asked is answered with it.
        unannounced: true,
        args: HowToVideo, returns: "LinkCard",
        signature: &[
            ("what", "string", true),
            ("exercise", "string | null", false),
            ("another", "boolean", false),
        ],
        run: how_to_video,
    },
];
