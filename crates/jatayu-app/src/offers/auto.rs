//! A recording that starts by itself: when it may, and what it says.
//!
//! Every computer on a vault is offered the same meeting, so each waits
//! according to how likely somebody is to be at it (`automatic_start_after`)
//! and then claims the meeting from the service, which lets one through.
//! Nothing says "Recording" until the microphone is open.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use jatayu_core::meeting::automatic_start_after;
use jatayu_service::error::codes;

use super::*;

/// Counts the changes to recordings heard of, so that a start being held
/// asks who is recording only when there may be a new answer.
static RECORDINGS_CHANGED: AtomicU64 = AtomicU64::new(0);

/// A recording was begun, changed or removed, on this computer or another.
pub(crate) fn on_recording_changed() {
    RECORDINGS_CHANGED.fetch_add(1, Ordering::Relaxed);
}

/// How often a start that is being held looks again.
const HELD: Duration = Duration::from_secs(10);

/// What a start that was refused does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Refused {
    /// Recorded already, here or elsewhere: nothing to say or to ask.
    Taken,
    /// The vault locked: the offer went with it.
    Locked,
    /// The computer holding the vault is not answering: try again.
    Away,
    /// Something else is being recorded, or the microphone is spoken for.
    Busy,
    /// Anything else, which the person is told.
    Failed,
}

pub(super) fn refused(code: &str) -> Refused {
    match code {
        codes::TAKEN => Refused::Taken,
        codes::LOCKED => Refused::Locked,
        "network" | "unreachable" => Refused::Away,
        codes::CONFLICT => Refused::Busy,
        _ => Refused::Failed,
    }
}

/// Start recording `payload`'s meeting by itself, when and if this computer
/// should. Where it must not -- the screen is locked, or nobody is here and
/// another computer could -- the offer is asked instead, and the start still
/// happens if somebody comes back before the meeting ends.
pub(super) fn start(
    app: &AppHandle,
    payload: OfferPayload,
    end: jiff::Timestamp,
    joined: bool,
    alone: bool,
) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let key = payload.key.clone();
        let mut asked = false;
        let mut looked = None;
        // Names the claim, so that asking again after a lost answer is known
        // for the same asking.
        let request = RecordingId::new().to_string();
        // The claim may have been granted without our hearing: only asking
        // again tells that recording from another computer's.
        let mut unanswered = false;
        loop {
            let now = jiff::Timestamp::now();
            if now >= end {
                return;
            }
            if asked && answered(&app, &key) {
                return;
            }
            if crate::meeting::state_already_recording(&app) {
                defer(&app, &payload, end);
                return;
            }
            let changes = RECORDINGS_CHANGED.load(Ordering::Relaxed);
            if !unanswered && looked != Some(changes) {
                looked = Some(changes);
                if recorded_elsewhere(&app, &payload).await {
                    settle(&app, &key);
                    return;
                }
            }
            let attendance = crate::presence::attendance(&app, alone).await;
            let Some(wait) = automatic_start_after(&attendance) else {
                if !asked {
                    asked = true;
                    ask(&app, &payload, end, joined);
                }
                tokio::time::sleep(HELD).await;
                continue;
            };
            if !wait.is_zero() {
                tokio::time::sleep(wait).await;
                let attendance = crate::presence::attendance(&app, alone).await;
                if automatic_start_after(&attendance).is_none() {
                    continue;
                }
                if asked && answered(&app, &key) {
                    return;
                }
            }
            // A press is answering this offer right now: see how it goes.
            if !offers(&app).with(|o| o.claim_start(&key)) {
                tokio::time::sleep(HELD).await;
                continue;
            }
            let brief = offers(&app).with(|o| o.briefs.get(&key).cloned());
            drop_notice(&app, &key);
            let began = crate::meeting::begin(
                app.clone(),
                Ctx::local().with_request_id(Some(request.clone())),
                payload.event_id,
                None,
                None,
                true,
                Carry::Claim,
            )
            .await;
            offers(&app).with(|o| o.release_start(&key));
            let error = match began {
                Ok(_) => {
                    emit(&app, OFFER_EVENT, &payload);
                    let text = automatic_notice_text(&payload, brief.as_ref());
                    offers(&app).with(|o| o.shown.push(key.clone()));
                    raise_notice(&app, &key, &text);
                    return;
                }
                Err(error) => error,
            };
            match refused(&error.code) {
                Refused::Taken => {
                    settle(&app, &key);
                    return;
                }
                Refused::Locked => return,
                Refused::Away => {
                    unanswered = true;
                    tracing::debug!(error = %error, "automatic recording will be tried again");
                    tokio::time::sleep(HELD).await;
                }
                Refused::Busy => {
                    tracing::info!(error = %error, "automatic recording is held back");
                    if crate::meeting::state_already_recording(&app) {
                        defer(&app, &payload, end);
                    } else {
                        ask(&app, &payload, end, joined);
                    }
                    return;
                }
                Refused::Failed => {
                    ask(&app, &payload, end, joined);
                    report_failure(&app, &key, &error);
                    return;
                }
            }
        }
    });
}

/// Whether the card that was put up while a start waited has been answered, or
/// taken down.
fn answered(app: &AppHandle, key: &str) -> bool {
    offers(app).with(|o| o.book.find(key, jiff::Timestamp::now()).is_none())
}

/// `payload` as a question: nothing about it starts by itself, not the
/// card's countdown either.
fn as_question(payload: &OfferPayload) -> OfferPayload {
    OfferPayload { automatic: false, auto_record: false, ..payload.clone() }
}

fn ask(app: &AppHandle, payload: &OfferPayload, end: jiff::Timestamp, joined: bool) {
    raise(app, as_question(payload), Some(end), joined);
}

/// Held back until this computer's recording ends, and then asked: see
/// `Book::deferred`.
fn defer(app: &AppHandle, payload: &OfferPayload, end: jiff::Timestamp) {
    settle(app, &payload.key);
    offers(app).with(|o| o.book.defer(as_question(payload), Some(end)));
}

/// Whether the recording being made on the vault is of this meeting.
async fn recorded_elsewhere(app: &AppHandle, payload: &OfferPayload) -> bool {
    let session = app.state::<AppState>().session().as_session();
    let Ok(value) = session.call(Ctx::local(), "active_recording", json!({})).await else {
        return false;
    };
    let Ok(Some(recording)) = serde_json::from_value::<Option<Recording>>(value) else {
        return false;
    };
    recording.event.is_some_and(|event| {
        Some(event.calendar_id) == payload.calendar_id
            && Some(&event.uid) == payload.uid.as_ref()
            && Some(event.start) == payload.start
    })
}
