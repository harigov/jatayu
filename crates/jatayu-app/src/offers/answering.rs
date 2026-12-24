//! Answers given outside the window -- a notification, the tray, the
//! recording card -- and what the recording card asks of the hub.

use super::*;

// ---- answering --------------------------------------------------------------

/// A button pressed on a desktop notification raised by [`crate::notice`].
/// `action` is the action key the notice was raised with, or `"default"`
/// for a click on its body.
///
/// A press is answered exactly as the banner's would be; if that fails
/// there is no dialog to put the reason in, so the window is raised and told
/// ([`FAILED_EVENT`]), and the offer stays pending for another try.
pub fn on_notice_action(app: &AppHandle, key: &str, action: &str) {
    let answer = match action {
        "take" => OfferAnswer::Take,
        "fresh" => OfferAnswer::Fresh,
        "join" => OfferAnswer::Join,
        "notNow" => OfferAnswer::NotNow,
        "never" => OfferAnswer::Never,
        "setup" => {
            crate::tray::raise_window(app);
            emit(app, SETUP_EVENT, json!({ "key": key }));
            return;
        }
        "stop" => {
            crate::meeting::stop_from_tray(app.clone());
            return;
        }
        // A click on "there is a new version" goes to where it is installed.
        _ if key == crate::updates::NOTICE_KEY => {
            if let Err(e) = crate::windows::show_settings(app, "general") {
                tracing::warn!(error = %e.message, "could not show Settings");
            }
            return;
        }
        _ if key == crate::browserext::NOTICE_KEY => {
            if let Err(e) = crate::windows::show_settings(app, "connections") {
                tracing::warn!(error = %e.message, "could not show Settings");
            }
            return;
        }
        // "default", and anything a daemon invents: a click on the body.
        _ => {
            crate::tray::raise_window(app);
            return;
        }
    };
    let app = app.clone();
    let key = key.to_string();
    tauri::async_runtime::spawn(async move {
        match self::answer(&app, &key, answer).await {
            // Answered already -- by the countdown running out as the button
            // was pressed, or elsewhere. Nothing went wrong.
            Err(e) if e.code == "not_found" => {}
            Err(e) => report_failure(&app, &key, &e),
            Ok(_) => {}
        }
    });
}

/// Raise the window and tell it an answer given outside it failed. `key` is
/// empty for the tray's "Take notes now", which has no offer.
pub(super) fn report_failure(app: &AppHandle, key: &str, error: &CommandError) {
    tracing::warn!(error = %error, key, "answering a meeting offer failed");
    crate::tray::raise_window(app);
    emit(app, FAILED_EVENT, json!({ "key": key, "message": error.message }));
}

/// The tray's "Take notes for ..." item: answer the oldest pending offer
/// with "take". If it has gone since the menu was drawn, take notes of
/// whatever is happening, as "Take notes now" would.
pub(crate) fn take_oldest(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // The same pick `refresh_tray` named the item after, so the click
        // answers the meeting the menu showed.
        let oldest = offers(&app).with(|o| {
            let now = jiff::Timestamp::now();
            o.book.oldest_ready(now).or_else(|| o.book.oldest(now)).cloned()
        });
        let Some(oldest) = oldest else {
            take_now_inner(&app).await;
            return;
        };
        if !oldest.ready {
            // Taking notes would only fail; the thing to do is set it up.
            crate::tray::raise_window(&app);
            emit(&app, SETUP_EVENT, json!({ "key": oldest.key }));
            return;
        }
        if let Err(e) = answer(&app, &oldest.key, OfferAnswer::Take).await {
            report_failure(&app, &oldest.key, &e);
        }
    });
}

/// The tray's "Take notes now": a recording with no meeting behind it.
pub(crate) fn take_now(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move { take_now_inner(&app).await });
}

async fn take_now_inner(app: &AppHandle) {
    if let Err(e) =
        crate::meeting::begin(app.clone(), Ctx::local(), None, None, None, false, Carry::Auto).await
    {
        report_failure(app, "", &e);
    }
}

/// "New note", on the recording card or the tray: the recording `from` is
/// stopped -- kept, and written up -- and a new one begun at once, apart from
/// it (`Carry::Apart`): the person has moved on to another meeting, which the
/// shell did not see. The new note is of the calendar meeting on now, if
/// there is one other than `from`'s (asked before the stop: while `from` is
/// being captured its own meeting is not offered), else a call of its own.
///
/// What is on now is asked first, and a recording that is no longer `from`
/// by then is left alone. The recording card shows the stop under way; a
/// start that fails is said, as any other is.
pub(crate) async fn new_note(app: &AppHandle, from: RecordingId) {
    let session = app.state::<AppState>().session().as_session();
    let call_app = offers(app)
        .with(|o| o.running.as_ref().and_then(|r| r.app.clone()).or_else(|| o.mic_app.clone()));
    let next = match session.call(Ctx::local(), "meeting_now", json!({ "app": call_app })).await {
        Ok(value) => serde_json::from_value::<MeetingNow>(value).ok().and_then(|n| n.event),
        Err(e) => {
            tracing::debug!(error = %e, "no meeting looked for to begin a new note for");
            None
        }
    };
    let current = offers(app).with(|o| o.running.clone());
    let Some(current) = current.filter(|r| r.id == from) else { return };
    let next =
        next.filter(|n| current.key.as_deref() != Some(event_key(n.calendar_id, &n.uid).as_str()));
    let title = match &next {
        Some(_) => None,
        None => Some(call_title(app)),
    };
    if let Err(e) = crate::meeting::stop_because(app, false, StopCause::Rollover).await {
        report_failure(app, "", &e);
        return;
    }
    if let Some(next) = &next {
        // The calendar's own offer for it must not come as well.
        let key = event_key(next.calendar_id, &next.uid);
        offers(app).with(|o| o.book.mark_offered(&key, next.end, jiff::Timestamp::now()));
    }
    let event_id = next.map(|n| n.event_id);
    let began = crate::meeting::begin(
        app.clone(),
        Ctx::local(),
        event_id,
        title,
        None,
        false,
        Carry::Apart(from),
    )
    .await;
    if let Err(e) = began {
        report_failure(app, "", &e);
        // The call is not to go unrecorded with nothing to press: the
        // recording just stopped is offered back, to carry on.
        crate::recordcard::offer_resume(app, from, current.title.clone()).await;
    }
}

/// "Separate note", on the card of a recording that carries on an earlier
/// one: it was not a rejoin, and becomes a note of its own while it goes on
/// (`separate_recording`). `Ok` with the recording as it is now.
pub(crate) async fn separate(app: &AppHandle, id: RecordingId) -> CommandResult<Recording> {
    let session = app.state::<AppState>().session().as_session();
    let title = call_title(app);
    let value = session
        .call(Ctx::local(), "separate_recording", json!({ "id": id, "title": title }))
        .await?;
    let recording: Recording = serde_json::from_value(value).map_err(|e| {
        CommandError::new("invalid", format!("separate_recording answered oddly: {e}"))
    })?;
    offers(app).with(|o| {
        if let Some(r) = o.running.as_mut().filter(|r| r.id == recording.id) {
            r.title = recording.title.clone();
            r.key = recording.event.as_ref().map(|e| event_key(e.calendar_id, &e.uid));
            r.event_start = recording.event.as_ref().map(|e| e.start);
            r.end = recording.event.as_ref().map(|e| e.end);
        }
    });
    if let Some(tray) = app.try_state::<crate::tray::Tray>() {
        let _ = tray.set_recording(app, Some(&recording.title));
    }
    Ok(recording)
}

/// What a recording of the call going on is called when it has no meeting:
/// "Call on Zoom", or "Call" when the application was not named.
fn call_title(app: &AppHandle) -> String {
    let name = offers(app)
        .with(|o| o.running.as_ref().and_then(|r| r.app.clone()).or_else(|| o.mic_app.clone()));
    match name {
        Some(name) => format!("Call on {name}"),
        None => "Call".to_string(),
    }
}

/// The recording being made, if the hub knows of one.
pub(crate) fn running_recording(app: &AppHandle) -> Option<RecordingId> {
    offers(app).with(|o| o.running.as_ref().map(|r| r.id))
}
