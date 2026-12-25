//! Calls ringing this phone: the answers and endings from the system's call
//! screen, answered on the computer and carried on in voice mode here.
//!
//! The computer rings through Apple's VoIP service on an iPhone or Google's
//! FCM on Android (`jatayu_service::push::calls`). The native side shows the
//! full-screen call screen and sends `answer` or `end` through
//! `jatayu_phone::Phone::watch_calls`; one that woke the app is handed over
//! once by `take_call_action` at start. Answering asks the computer's
//! `answer_call`, opens voice mode in the conversation it answers in (with
//! no window, so it works with the screen locked), and tells the page
//! `phone-call`. Ending stops that conversation, declining a call still
//! ringing tells the computer (`decline_call`), and a conversation that ends
//! for any other reason closes the call screen too. The page can take the last event it missed with `phone_take_call`.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use jatayu_core::ConversationId;
use jatayu_phone::{CallAction, PhoneExt};
use jatayu_service::Ctx;
use jatayu_service::voice::VoiceEvent;
use serde::Deserialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use super::native::{NATIVE_LIMIT, ask};
use crate::remote::{Remote, Session};
use crate::state::{AppState, SessionHandle};
use crate::voice;

/// The event the page hears when a call is answered or ends.
const EVENT: &str = "phone-call";
/// What a natively answered call's voice session says, for the page.
const VOICE_EVENT: &str = "phone-call-voice";

/// The origin the computer sees these calls come from.
const ORIGIN: &str = "phone-call";

/// The longest answering on the computer may take.
const CALL_LIMIT: Duration = Duration::from_secs(30);

/// How long answering waits for the computer's connection to be up: an app
/// started by a ring may still be reconnecting while the person picks up.
const CONNECT_WAIT: Duration = Duration::from_secs(20);

fn ctx() -> Ctx {
    Ctx::window(ORIGIN)
}

/// A call answered natively whose voice conversation is running.
struct Active {
    call: String,
}

#[derive(Default)]
struct State {
    /// The last event emitted, until `phone_take_call` takes it.
    last: Option<Value>,
    /// A call being answered, before the voice conversation is open.
    starting: Option<String>,
    /// The call whose voice conversation is running.
    active: Option<Active>,
    /// A call that was ended while it was still being answered.
    abort: Option<String>,
}

static STATE: Mutex<State> =
    Mutex::new(State { last: None, starting: None, active: None, abort: None });

fn lock() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Remember `event` for [`phone_take_call`], and tell the page.
fn emit(app: &AppHandle, event: Value) {
    lock().last = Some(event.clone());
    if let Err(e) = app.emit(EVENT, event) {
        tracing::debug!(error = %e, "phone: the page was not told of the call");
    }
}

/// A call event as the native side sends it.
#[derive(Deserialize)]
struct Answered {
    conversation: Option<ConversationId>,
}

fn remote(app: &AppHandle) -> Option<Arc<Remote>> {
    match app.state::<AppState>().session() {
        SessionHandle::Remote(remote) => Some(remote),
        SessionHandle::Local(_) => None,
    }
}

/// The connected computer, waiting a little for a connection still coming
/// up at start.
async fn wait_remote(app: &AppHandle) -> Option<Arc<Remote>> {
    let until = tokio::time::Instant::now() + CONNECT_WAIT;
    loop {
        if let Some(remote) = remote(app) {
            return Some(remote);
        }
        if tokio::time::Instant::now() >= until {
            return None;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn finish_starting(call: &str) {
    let mut state = lock();
    if state.starting.as_deref() == Some(call) {
        state.starting = None;
    }
}

/// Whether the call was ended while it was being answered, clearing that.
fn take_abort(call: &str) -> bool {
    let mut state = lock();
    if state.abort.as_deref() == Some(call) {
        state.abort = None;
        state.starting = None;
        true
    } else {
        false
    }
}

/// Close the system's call screen for `call`, best effort.
async fn close_call_screen(app: &AppHandle, call: &str) {
    let ending = call.to_string();
    let closed =
        ask(app, Some(NATIVE_LIMIT), move |app| async move { app.phone().end_call(&ending).await })
            .await;
    if let Err(e) = closed {
        tracing::debug!(error = %e, "phone: the system call screen could not be closed");
    }
}

/// Watch the system's call screen and drain the action that may have started
/// the app, once the plugin is ready.
pub(crate) fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let watcher = app.clone();
        let watching = ask(&app, Some(NATIVE_LIMIT), move |app| async move {
            app.phone().watch_calls(move |action| heard(&watcher, action)).await
        })
        .await;
        if let Err(e) = watching {
            tracing::warn!(error = %e, "phone: call answers will not be heard live");
        }
        let pending =
            ask(
                &app,
                Some(NATIVE_LIMIT),
                |app| async move { app.phone().take_call_action().await },
            )
            .await;
        match pending {
            Ok(Some(action)) => heard(&app, action),
            Ok(None) => {}
            Err(e) => tracing::debug!(error = %e, "phone: no call answer was waiting"),
        }
    });
}

/// An answer or end from the native call screen.
fn heard(app: &AppHandle, action: CallAction) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let CallAction { action, call } = action;
        match action.as_str() {
            "answer" => answer(app, call).await,
            "end" => end(app, call).await,
            other => tracing::debug!(%other, "phone: an unknown call action"),
        }
    });
}

/// The conversation the call carries on in. `answer_call` says where; a call
/// belonging to no conversation opens the latest everyday one -- never a
/// pinned chat -- or a new one when there is none, as the assistant does when
/// it opens.
async fn conversation_of(session: &Session, answered: &Value) -> Result<ConversationId, String> {
    let answered: Answered = serde_json::from_value(answered.clone()).map_err(|e| e.to_string())?;
    if let Some(conversation) = answered.conversation {
        return Ok(conversation);
    }
    let listed =
        session.call(ctx(), "list_conversations", json!({ "limit": 1, "regular": true })).await;
    if let Ok(Value::Array(rows)) = listed
        && let Some(id) = rows
            .first()
            .and_then(|row| row.get("id"))
            .and_then(Value::as_str)
            .and_then(|id| ConversationId::parse(id).ok())
    {
        return Ok(id);
    }
    let fresh = session.call(ctx(), "new_conversation", json!({})).await.map_err(|e| e.message)?;
    let id = fresh
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| "the new conversation had no id".to_string())?;
    ConversationId::parse(id).map_err(|e| e.to_string())
}

async fn answer(app: AppHandle, call: String) {
    {
        let mut state = lock();
        if state.active.as_ref().is_some_and(|a| a.call == call)
            || state.starting.as_deref() == Some(call.as_str())
        {
            return;
        }
        state.starting = Some(call.clone());
    }
    let Some(remote) = wait_remote(&app).await else {
        tracing::warn!(%call, "phone: the call was answered, but the computer is not connected");
        finish_starting(&call);
        close_call_screen(&app, &call).await;
        emit(&app, json!({ "action": "ended", "call": &call }));
        return;
    };
    let session = Session::Remote(remote);
    let answer = tokio::time::timeout(
        CALL_LIMIT,
        session.call(ctx(), "answer_call", json!({ "call": &call })),
    )
    .await;
    let answer = match answer {
        Ok(Ok(answer)) => answer,
        Ok(Err(e)) => {
            tracing::info!(error = %e.message, "phone: the call could not be answered on the computer");
            finish_starting(&call);
            close_call_screen(&app, &call).await;
            emit(&app, json!({ "action": "ended", "call": &call }));
            return;
        }
        Err(_) => {
            tracing::info!("phone: the computer did not answer the call in time");
            finish_starting(&call);
            close_call_screen(&app, &call).await;
            emit(&app, json!({ "action": "ended", "call": &call }));
            return;
        }
    };
    if take_abort(&call) {
        emit(&app, json!({ "action": "ended", "call": &call }));
        return;
    }
    let conversation = match conversation_of(&session, &answer).await {
        Ok(conversation) => conversation,
        Err(error) => {
            tracing::warn!(%error, "phone: the call had no conversation to open");
            finish_starting(&call);
            close_call_screen(&app, &call).await;
            emit(&app, json!({ "action": "ended", "call": &call }));
            return;
        }
    };
    if take_abort(&call) {
        emit(&app, json!({ "action": "ended", "call": &call }));
        return;
    }
    let ended_app = app.clone();
    let ended_call = call.clone();
    // Everything the session says goes to the page too (`phone-call-voice`),
    // so a thread opened on the call fills as it is talked, the way one the
    // page started itself does: the page adopts the session (`voice.adopt`)
    // and hears it here instead of on a channel of its own.
    let events: voice::EventSink = Arc::new(move |event| {
        if let Err(e) = ended_app.emit(VOICE_EVENT, &event) {
            tracing::debug!(error = %e, "phone: could not hand a call's voice event to the page");
        }
        if matches!(event, VoiceEvent::Ended { .. }) {
            let app = ended_app.clone();
            let call = ended_call.clone();
            tauri::async_runtime::spawn(async move { voice_ended(app, call).await });
        }
        true
    });
    let shell = voice::Shell { events, microphone: None, typist: None, woken: false };
    if let Err(error) = voice::start_for_shell(&app, conversation, shell).await {
        tracing::info!(error = %error.message, "phone: the call could not start voice mode");
        finish_starting(&call);
        close_call_screen(&app, &call).await;
        emit(&app, json!({ "action": "ended", "call": &call }));
        return;
    }
    let aborted = {
        let mut state = lock();
        state.starting = None;
        if state.abort.as_deref() == Some(call.as_str()) {
            state.abort = None;
            true
        } else {
            state.active = Some(Active { call: call.clone() });
            false
        }
    };
    if aborted {
        voice::stop_shell(&app);
        emit(&app, json!({ "action": "ended", "call": &call }));
        return;
    }
    emit(&app, json!({ "action": "answered", "call": &call, "conversation": conversation }));
}

/// What ending a call on the system's call screen comes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ending {
    /// Its voice conversation was running: stop it.
    Hangup,
    /// It was being answered: that stops once the answer comes back.
    Abort,
    /// It was still ringing: the person declined it.
    Decline,
}

async fn end(app: AppHandle, call: String) {
    let ending = {
        let mut state = lock();
        if state.active.as_ref().is_some_and(|a| a.call == call) {
            state.active = None;
            Ending::Hangup
        } else if state.starting.as_deref() == Some(call.as_str()) {
            state.abort = Some(call.clone());
            Ending::Abort
        } else {
            Ending::Decline
        }
    };
    match ending {
        Ending::Hangup => {
            voice::stop_shell(&app);
        }
        Ending::Abort => return,
        Ending::Decline => decline(&app, &call).await,
    }
    emit(&app, json!({ "action": "ended", "call": &call }));
}

/// Tell the computer the person declined `call`, so it stops ringing and
/// hears "declined" at once instead of waiting the ring out. Best effort:
/// the ring ends by itself when this cannot reach the computer.
async fn decline(app: &AppHandle, call: &str) {
    let Some(remote) = wait_remote(app).await else {
        tracing::debug!(%call, "phone: a declined call could not be told to the computer");
        return;
    };
    let declined = tokio::time::timeout(
        CALL_LIMIT,
        Session::Remote(remote).call(ctx(), "decline_call", json!({ "call": call })),
    )
    .await;
    match declined {
        Ok(Ok(_)) => {}
        Ok(Err(e)) => {
            tracing::debug!(error = %e.message, "phone: the computer refused the decline")
        }
        Err(_) => tracing::debug!("phone: the computer did not take the decline in time"),
    }
}

/// The voice conversation of a call answered natively ended: close the
/// system's call screen and tell the page.
async fn voice_ended(app: AppHandle, call: String) {
    let ours = {
        let mut state = lock();
        if state.active.as_ref().is_some_and(|a| a.call == call) {
            state.active = None;
            true
        } else {
            false
        }
    };
    if !ours {
        return;
    }
    close_call_screen(&app, &call).await;
    emit(&app, json!({ "action": "ended", "call": &call }));
}

/// The last `phone-call` event the page may have missed, handed out once.
#[tauri::command]
pub fn phone_take_call() -> Option<Value> {
    lock().last.take()
}
