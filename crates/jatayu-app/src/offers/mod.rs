//! Offers to take notes, held by the shell: one hub for every way a
//! meeting is noticed -- a calendar event starting
//! (`jatayu_service::meeting::watch`, by way of
//! [`crate::events::WindowSink`]) and another application taking the
//! microphone ([`crate::micwatch`]) -- and every way one is answered: the
//! in-window banner (`MeetingOfferBanner.svelte`), the desktop
//! notification's buttons ([`crate::notice`]) and the tray.
//!
//! # Why the shell holds them
//!
//! An offer used to be an event the window either heard or missed: raised
//! once by the service, shown as a banner, and gone from everywhere the
//! moment the banner was. That is fine for somebody looking at the window
//! and no use at all to somebody on a call, who is looking at the call. So
//! an offer is now a thing with a life -- raised, perhaps answered in one
//! place and moot in the others, perhaps withdrawn because the call ended
//! first -- and this module is where that life is kept. Every surface
//! (the banner, the notification, the tray item) is a view of the pending
//! set below, and every answer goes through [`answer`], so what one surface
//! does is what the others are told.
//!
//! # Keys
//!
//! `event:{calendarId}:{uid}` names anything tied to a calendar event,
//! however it was noticed -- the watcher saw it start, or the microphone
//! went live during it -- so the same meeting is never offered twice, once
//! by each. `mic:{n}` names a microphone offer with no event behind it.
//! Calendar and `uid` are what `dismiss_meeting_offer` is keyed by, not
//! `eventId`: see [`MeetingOffer`]'s own doc on why the latter does not
//! survive a feed resync.
//!
//! # One microphone, one call
//!
//! Once a recording runs ([`on_recording_started`]) every other pending
//! offer is moot and is withdrawn; and an offer made because the
//! microphone went live is withdrawn when it goes quiet again
//! ([`on_mic_ended`]), which is also what stops a recording that was
//! started during that call, when "stop when the call ends" is on.
//!
//! # The corner card
//!
//! An offer that is ready is a card in the corner of the screen -- the
//! panel ([`crate::panel`]) -- rather than a system notification, whether or
//! not recording starts by itself. Which face it wears depends on whether the
//! meeting has been joined. Before it is, the card offers to join and record,
//! which a press does at once. Once the call is joined some other way -- the
//! microphone goes live -- the card either counts down fifteen seconds and then
//! starts recording (with auto-record on), unless it is cancelled, the vault
//! locks, or the offer expires, or asks "Take notes" and waits (with it off:
//! nothing starts by itself). "Take notes" on the card starts recording
//! without the wait. The window only draws what it is told, so closing it
//! cannot start a recording.
//!
//! # The brief on the card
//!
//! The service prepares a brief a little before a meeting with other people
//! in it -- fifteen minutes, unless the person changed that -- and says so
//! (`jatayu_service::meeting::brief`, [`on_meeting_brief`]); it is kept
//! here by the offer's key, so the card that goes up when the meeting starts
//! already has it, and one that goes up without ([`fetch_brief`]) asks the
//! service once for a brief it has already prepared. A brief that arrives
//! while the card is up redraws it. The brief's
//! talking points are boxes on the card; ticking one completes its task
//! ([`on_panel_action`]). A brief is dropped with the offer it was kept for,
//! and all of them when the vault locks: they name people and say what is
//! being raised with them.

use std::collections::HashMap;
use std::sync::Mutex;

use jatayu_core::TaskStatus;
use jatayu_core::id::{CalendarId, EventId, RecordingId, TaskId};
use jatayu_core::meeting::Recording;
use jatayu_core::meeting::brief::{MeetingBrief, join_service};
use jatayu_service::Ctx;
use jatayu_service::domains::meetings::{MeetingNow, ResumeHint};
use jatayu_service::error::{CommandError, CommandResult};
use jatayu_service::events::MeetingOffer;
use jiff::tz::TimeZone;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_opener::OpenerExt;

use crate::meeting::Carry;
use crate::state::AppState;

/// Tauri event: an offer to show. Payload: [`OfferPayload`].
pub const OFFER_EVENT: &str = "meeting-offer";
/// Tauri event: an offer is over -- answered somewhere, withdrawn because
/// the call ended, or expired. Payload: `{ key }`.
pub const SETTLED_EVENT: &str = "meeting-offer-settled";
/// Tauri event: answering an offer from outside the window (the
/// notification, the tray) failed. Payload: `{ key, message }`.
pub const FAILED_EVENT: &str = "meeting-offer-failed";
/// Tauri event: the person asked to set meeting notes up from an offer
/// that was not `ready`. Payload: `{ key }`. The interface opens
/// Settings → Meetings.
pub const SETUP_EVENT: &str = "meeting-offer-setup";
/// Tauri event: the auto-record countdown, for the in-app banner.
/// Payload: `{ key, seconds }`. `seconds: null` clears it.
pub const COUNTDOWN_EVENT: &str = "meeting-countdown";

/// How long after joining before recording starts, unless cancelled.
const COUNTDOWN: std::time::Duration = std::time::Duration::from_secs(15);

/// The notification's key for "the call ended and the recording stopped
/// with it". Not an offer's key; there is only ever one of these up.
const CALL_ENDED_KEY: &str = "call-ended";

/// How long after a recording starts a call that begins can still be the
/// call it is recording -- see [`on_mic_started`].
const LINK_WINDOW: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// How close to the end of the meeting being recorded a call's microphone
/// stream can be replaced before the replacement may be the next meeting.
/// People join the next call a few minutes before the last one is over.
const ROLLOVER_LEAD: jiff::SignedDuration = jiff::SignedDuration::from_secs(5 * 60);

/// How close the next meeting must be, for a recording that is tied to no
/// meeting to be rolled over to it. Shorter than [`ROLLOVER_LEAD`]: there is
/// no meeting of this recording's own to be nearly over.
const ROLLOVER_NO_MEETING_LEAD: jiff::SignedDuration = jiff::SignedDuration::from_secs(2 * 60);

/// What the title of an offer to carry on an earlier recording starts with.
/// The recording itself keeps the earlier title; see [`continued_title`].
const CONTINUE_PREFIX: &str = "Continue notes for ";

/// The key of the notice that says notes carry on or move to the next
/// meeting. Raised after a recording starts, and taken down with the next
/// stop like the other notices about the running recording.
const CONTINUE_KEY: &str = "continue-notes";

mod answering;
mod auto;
mod book;
mod card;
mod decide;
mod mic;
mod raise;
mod words;

pub(crate) use answering::{
    new_note, on_notice_action, running_recording, separate, take_now, take_oldest,
};
pub(crate) use auto::on_recording_changed;
pub(crate) use book::Offers;
pub(crate) use card::{on_meeting_brief, on_panel_action};
pub(crate) use decide::StopCause;
pub(crate) use mic::{
    call_app_now, on_locked, on_mic_ended, on_mic_restarted, on_mic_started, on_recording_started,
    on_recording_stopped,
};
pub(crate) use raise::on_calendar_offer;

use answering::*;
use book::*;
use card::*;
use decide::*;
use raise::*;
use words::*;

/// Where an offer came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OfferSource {
    Calendar,
    Microphone,
}

/// Mirrors the TS `MeetingOfferPayload` in `ui/src/lib/api.ts`, field for
/// field.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfferPayload {
    /// `event:{calendarId}:{uid}` for an offer about a calendar event
    /// (whichever way it was noticed), `mic:{n}` for a microphone offer
    /// with no event.
    pub key: String,
    pub source: OfferSource,
    pub event_id: Option<EventId>,
    pub calendar_id: Option<CalendarId>,
    pub uid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series: Option<String>,
    pub title: String,
    pub start: Option<jiff::Timestamp>,
    pub end: Option<jiff::Timestamp>,
    pub calendar_name: Option<String>,
    /// The application using the microphone, for a microphone offer.
    pub app: Option<String>,
    pub join_url: Option<String>,
    pub ready: bool,
    pub automatic: bool,
    /// Recording starts by itself, after a countdown, once the call is
    /// joined: the setting is on and this offer is asking. Without it the
    /// card asks instead and nothing starts until it is answered.
    pub auto_record: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recording_id: Option<RecordingId>,
    /// An earlier recording of this same meeting, which taking notes now
    /// carries on instead of starting a second note: the person stopped
    /// notes by hand and is back in the call.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub continues: Option<RecordingId>,
    /// The recording whose call this one's took over from, when the shell
    /// cannot say whether it is the same conversation: a call on another
    /// program began as the last one ended, and the settings ask first.
    /// Taking notes begins with [`Carry::After`] -- nothing is carried on
    /// now, and the pipeline joins the two notes or keeps them apart once
    /// the words are in. Unlike `continues` the person has not said it is
    /// the same call, so the card does not either.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follows: Option<RecordingId>,
}

/// The corner card, when one is up: whose it is and which face it wears.
/// What it says is not kept: [`meeting_panel`] makes that from the offer, the
/// face and the brief each time it is drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Card {
    key: String,
    phase: CardPhase,
    /// Seconds left on the countdown. Unused on the other faces.
    seconds: u32,
}

/// An answer to an offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OfferAnswer {
    /// Start recording.
    Take,
    /// Start a new note, for an offer to carry on an earlier one: this is
    /// another meeting. The same as `Take` for any other offer.
    Fresh,
    /// Open the join link, then start recording.
    Join,
    /// Not this time.
    NotNow,
    /// Calendar: never for this meeting's series. Microphone: stop offering
    /// when the microphone turns on (`MeetingSettings::mic_offer = false`).
    Never,
}

// ---- settling ---------------------------------------------------------------

/// An offer is over: take it out of the pending set, and take down every
/// view of it. `false` if it was not pending (already answered somewhere,
/// or already withdrawn), in which case nothing is said -- a second
/// `settled` for a key the interface has forgotten is harmless but noise.
fn settle(app: &AppHandle, key: &str) -> bool {
    let removed = offers(app).with(|o| {
        o.briefs.remove(key);
        o.book.remove(key)
    });
    if removed.is_some() {
        announce_settled(app, key);
        drop_notice(app, key);
        refresh_tray(app);
    }
    removed.is_some()
}

/// Settle every pending offer `pick` chooses. One tray update for the lot.
fn settle_where(app: &AppHandle, pick: impl Fn(&Pending) -> bool) {
    let taken = offers(app).with(|o| {
        let taken = o.book.take_where(pick);
        for p in &taken {
            o.briefs.remove(&p.payload.key);
        }
        taken
    });
    if taken.is_empty() {
        return;
    }
    for p in &taken {
        announce_settled(app, &p.payload.key);
        drop_notice(app, &p.payload.key);
    }
    refresh_tray(app);
}

fn announce_settled(app: &AppHandle, key: &str) {
    crate::notice::withdraw(app, key);
    emit(app, SETTLED_EVENT, json!({ "key": key }));
}

/// Bring the tray's "Take notes for ..." item in line with the pending set.
/// On a blocking thread, for the reason [`crate::tray::Tray::schedule_refresh`]
/// gives: building a menu waits on the main thread, and callers here run on
/// the async runtime's own workers.
fn refresh_tray(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(tray) = app.try_state::<crate::tray::Tray>() else { return };
        let offers = offers(&app);
        let _gate = offers.tray.lock().unwrap();
        let title =
            offers.with(|o| o.book.oldest_ready(jiff::Timestamp::now()).map(|p| p.title.clone()));
        if let Err(e) = tray.set_offer(&app, title.as_deref()) {
            tracing::debug!(error = %e.message, "the tray's offer item could not be updated");
        }
    });
}

/// Answer an offer from the interface. `Some(recording)` once one started.
///
/// An error leaves the offer pending, so the banner can say what went wrong
/// and let the person try again. On success the offer is settled
/// everywhere: the interface hears `settled`, the notification comes down
/// and the tray item goes.
#[tauri::command]
pub async fn meeting_offer_answer(
    app: AppHandle,
    key: String,
    answer: OfferAnswer,
) -> CommandResult<Option<Recording>> {
    self::answer(&app, &key, answer).await
}

async fn answer(
    app: &AppHandle,
    key: &str,
    answer: OfferAnswer,
) -> CommandResult<Option<Recording>> {
    let pending = offers(app).with(|o| o.book.find(key, jiff::Timestamp::now()).cloned());
    let Some(Pending { payload, .. }) = pending else {
        return Err(CommandError::new("not_found", "that offer has already gone"));
    };
    let session = app.state::<AppState>().session().as_session();

    let recording = match answer {
        OfferAnswer::Take => start(app, &payload, false).await?,
        OfferAnswer::Fresh => start(app, &payload, true).await?,
        OfferAnswer::Join => {
            if let Some(url) = payload.join_url.clone()
                && let Err(e) = app.opener().open_url(url, None::<&str>)
            {
                // Not a reason to withhold the notes: the person pressed
                // "Join & take notes", and the second half still stands.
                tracing::warn!(error = %e, "could not open the meeting link");
            }
            start(app, &payload, false).await?
        }
        OfferAnswer::NotNow => {
            if let (Some(calendar_id), Some(uid)) = (payload.calendar_id, &payload.uid) {
                dismiss(&session, calendar_id, uid, payload.series.as_deref(), false).await?;
            }
            None
        }
        OfferAnswer::Never => {
            match (payload.source, payload.calendar_id, &payload.uid) {
                (OfferSource::Calendar, Some(calendar_id), Some(uid)) => {
                    dismiss(&session, calendar_id, uid, payload.series.as_deref(), true).await?;
                }
                _ => turn_mic_offers_off(&session).await?,
            }
            None
        }
    };
    // Being started by the other of a press and the countdown, which settles
    // it -- or, if starting fails, leaves it pending to be tried again.
    if recording.is_none()
        && matches!(answer, OfferAnswer::Take | OfferAnswer::Fresh | OfferAnswer::Join)
    {
        return Ok(None);
    }
    // After a recording starts `on_recording_started` has already settled
    // this offer, along with the rest; this finds nothing to do then.
    settle(app, key);
    Ok(recording)
}

/// Start recording now -- a press, or the countdown running out. The countdown
/// is only the time to cancel in when nobody has said anything, so a press
/// does not wait for it: the card goes at once, and its countdown with it,
/// which would otherwise start a second recording when it ran out.
///
/// `None` if this offer's recording is already being started: the other
/// start answers for both. If starting fails, the card comes back as the ask
/// -- the offer is still pending -- so it can be pressed again. `fresh`: a
/// new note, apart from the recording the offer would carry on.
async fn start(
    app: &AppHandle,
    payload: &OfferPayload,
    fresh: bool,
) -> CommandResult<Option<Recording>> {
    let key = &payload.key;
    if !offers(app).with(|o| o.claim_start(key)) {
        return Ok(None);
    }
    let had_card = drop_notice(app, key);
    let result = take(app, payload, fresh).await;
    offers(app).with(|o| o.release_start(key));
    if result.is_err()
        && let Some(face) = had_card
    {
        let pending = offers(app).with(|o| o.book.find(key, jiff::Timestamp::now()).is_some());
        if pending {
            show_still(app, key, face.asking());
        }
    }
    result.map(Some)
}

async fn take(app: &AppHandle, payload: &OfferPayload, fresh: bool) -> CommandResult<Recording> {
    // The person's own answer is definitive: "Continue" carries the earlier
    // note on, "New note" keeps it apart. An offer that only follows one
    // (another call began as the last ended) leaves the pipeline to decide.
    let carry = match (payload.continues, payload.follows, fresh) {
        (Some(earlier), _, true) => Carry::Apart(earlier),
        (Some(earlier), _, false) => Carry::On(earlier),
        (None, Some(earlier), _) => Carry::After(earlier),
        (None, None, _) => Carry::Auto,
    };
    // A new note is not the earlier one's: never the "Continue notes for
    // ..." of the offer, nor the earlier title under it. With a meeting the
    // service names it from that meeting -- or "Recording", when it is the
    // very meeting being kept apart from -- and without one it is the call.
    let title = match carry {
        Carry::Apart(_) if payload.event_id.is_some() => None,
        Carry::Apart(_) => Some(match &payload.app {
            Some(name) => format!("Call on {name}"),
            None => "Call".to_string(),
        }),
        // Another call may be the same one: the earlier title is not its,
        // and the service names it from its meeting, or the call.
        Carry::After(_) => None,
        _ => Some(continued_title(&payload.title).to_string()),
    };
    crate::meeting::begin(app.clone(), Ctx::local(), payload.event_id, title, None, false, carry)
        .await
}

async fn dismiss(
    session: &crate::remote::Session,
    calendar_id: CalendarId,
    uid: &str,
    series: Option<&str>,
    never: bool,
) -> CommandResult<()> {
    session
        .call(
            Ctx::local(),
            "dismiss_meeting_offer",
            json!({ "calendarId": calendar_id, "uid": uid, "series": series, "never": never }),
        )
        .await
        .map(|_| ())
}

/// "Never" on a microphone offer: stop offering when the microphone turns
/// on, for good -- `MeetingSettings::mic_offer`.
///
/// The settings are read, one field changed on the JSON as the service
/// sent it, and sent back whole, rather than decoded into a
/// `MeetingSettings` and re-encoded: a field this build does not know,
/// because the vault is a newer one's, would otherwise be saved away.
async fn turn_mic_offers_off(session: &crate::remote::Session) -> CommandResult<()> {
    let view = session.call(Ctx::local(), "meeting_settings", json!({})).await?;
    let mut settings = view
        .get("settings")
        .cloned()
        .ok_or_else(|| CommandError::new("invalid", "meeting_settings answered oddly"))?;
    let Some(map) = settings.as_object_mut() else {
        return Err(CommandError::new("invalid", "meeting_settings answered oddly"));
    };
    map.insert("micOffer".to_string(), Value::Bool(false));
    session.call(Ctx::local(), "save_meeting_settings", json!({ "settings": settings })).await?;
    Ok(())
}

/// Every offer still waiting for an answer, oldest first -- for an
/// interface that started after one was raised.
#[tauri::command]
pub async fn meeting_offers(app: AppHandle) -> CommandResult<Vec<OfferPayload>> {
    Ok(offers(&app).with(|o| o.book.payloads(jiff::Timestamp::now())))
}

#[cfg(test)]
mod tests;
