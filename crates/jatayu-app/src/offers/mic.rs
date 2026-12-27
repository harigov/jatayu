//! The microphone and the recording: a call starting and ending, a recording
//! starting and stopping, and the vault locking.

use super::*;

// ---- the microphone ---------------------------------------------------------

/// Another application has held the microphone long enough to look like a
/// call. `app_name` is its name, when the platform says. Called by
/// [`crate::micwatch`].
///
/// If something is already being recorded, that recording is now tied to
/// this call -- it will stop when the call does -- and nothing is offered.
/// Otherwise the service is asked ([`MeetingNow`]) whether to offer at all
/// and whether a calendar meeting is on, which decides between an offer
/// about that meeting and one about "a call". The service is asked rather
/// than the settings read here so that a remote vault and a local one are
/// treated alike, and so there is one definition of "a meeting is on now".
pub fn on_mic_started(app: &AppHandle, app_name: Option<String>) {
    offers(app).with(|o| o.mic_app = app_name.clone());
    if crate::meeting::state_already_recording(app) {
        // A call joined a few minutes after the notes were started (the
        // calendar's offer was taken, then the person clicked the link) is
        // that recording's call. One that turns up well into a recording is
        // something else -- a voice message sent during an in-room meeting
        // -- and its end must not end the meeting's notes.
        offers(app).with(|o| {
            if o.recording_started.is_some_and(|at| at.elapsed() <= LINK_WINDOW) {
                o.mic_linked = true;
            }
        });
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move { mic_started(&app, app_name).await });
}

/// The microphone stream of the call being recorded was replaced -- one
/// call left and the next joined, or the stream dropped and came back. Called
/// by [`crate::micwatch`].
///
/// `handover` is whether the streams before and after share none (see
/// [`crate::micwatch::MicEvent::Restarted`]); without one this does nothing.
///
/// Only the call's own recording is concerned. Whatever replaced the stream,
/// the recording is stopped, never discarded, and the next begun at once
/// (see [`Handover`] and [`after_handover`]): the person already chose to
/// take notes on this call. When [`should_roll_over`] says the calendar's
/// next meeting has begun that is its own note; when the program changed
/// the settings decide whether to begin or ask; and when it may be the same
/// call over again a new recording follows this one (`Carry::After`) and the
/// pipeline puts the two back together if they were one conversation.
pub fn on_mic_restarted(app: &AppHandle, app_name: Option<String>, handover: bool) {
    // A stream that dropped and came back as itself, or a program that
    // paused its capture, is the same call running over, not the next
    // one: with settings that ask first, rolling over would stop the
    // recording and lose the rest of it.
    if !handover {
        return;
    }
    let linked = offers(app).with(|o| o.mic_linked && o.running.is_some());
    if !linked || !crate::meeting::state_already_recording(app) {
        return;
    }
    // The call is on another program now, or still on this one: either way
    // that is whose call a recording begun next is taken on.
    offers(app).with(|o| o.mic_app = app_name.clone());
    let app = app.clone();
    tauri::async_runtime::spawn(async move { mic_restarted(&app, app_name).await });
}

/// The application whose call is on now, if a call is and the platform named
/// the program: what a recording begun now is taken on, and what the service
/// is told so it can leave out calendar meetings that cannot be a call on it.
pub(crate) fn call_app_now(app: &AppHandle) -> Option<String> {
    let in_call = app.try_state::<crate::micwatch::MicWatch>().is_some_and(|m| m.session_active());
    if !in_call {
        return None;
    }
    offers(app).with(|o| o.mic_app.clone())
}

async fn mic_restarted(app: &AppHandle, app_name: Option<String>) {
    let session = app.state::<AppState>().session().as_session();
    let now: MeetingNow =
        match session.call(Ctx::local(), "meeting_now", json!({ "app": app_name })).await {
            Ok(value) => match serde_json::from_value(value) {
                Ok(now) => now,
                Err(e) => {
                    tracing::debug!(error = %e, "meeting_now answered oddly");
                    return;
                }
            },
            Err(e) => {
                tracing::debug!(error = %e, "the next meeting could not be looked for");
                return;
            }
        };
    if !now.offers || !now.ready {
        return;
    }
    let Some(current) = offers(app).with(|o| o.running.clone()) else { return };
    // A resume hint beside a chosen meeting names a recording of that same
    // meeting: it was recorded and stopped lately, and is not begun again.
    let roll_over = now.event.as_ref().is_some_and(|next| {
        should_roll_over(
            &current,
            &event_key(next.calendar_id, &next.uid),
            next.start,
            now.resume.is_some(),
            jiff::Timestamp::now(),
        )
    });
    let handover = after_handover(&current, app_name.as_deref(), roll_over);
    // No titles in the journal: a meeting's name is the person's business.
    tracing::info!(from = %current.id, ?handover, "the call's microphone stream was replaced");
    if let Err(e) = crate::meeting::stop_because(app, false, StopCause::Rollover).await {
        tracing::warn!(error = %e, "could not stop the recording to begin the next one");
        return;
    }
    let next = now.event.as_ref();
    // Behind a locked screen nothing new is started unasked.
    let asks_first = crate::screenlock::locked().await
        || !(next.is_some_and(starts_automatically) || now.auto_record);
    // A call with no meeting is offered only to somebody who has not turned
    // the microphone's offers off; for them the notes simply go on, as for a
    // change of hands nobody can judge, rather than stop with nothing asked.
    let offer_it = next.is_some() || now.mic_offer;
    if handover == Handover::NewCall && asks_first && offer_it {
        // The person's settings ask first: the recording is over, and the
        // call that began is offered as a fresh one would be, told which
        // recording it follows. The call is on, so not the join card. The
        // calendar's meeting, if one fits the program, was offered before
        // and its card taken down when this recording began, so it is let
        // be offered again.
        let mut payload = match next {
            Some(next) => {
                offers(app)
                    .with(|o| o.book.forget_offered(&event_key(next.calendar_id, &next.uid)));
                calendar_payload(next, OfferSource::Microphone, app_name)
            }
            None => {
                let mut p = offers(app)
                    .with(|o| mic_payload(o.book.next_mic_number(), app_name, now.ready));
                p.auto_record = now.auto_record;
                p
            }
        };
        payload.follows = Some(current.id);
        match next {
            Some(next) => offer_event(app, payload, next.end, true, false),
            None => raise(app, payload, None, true),
        }
        return;
    }
    if handover == Handover::RollOver && asks_first {
        // As a roll-over always has: the next meeting's own offer, as the
        // calendar would raise it, and nothing carried on from this one.
        if let Some(next) = next {
            let payload = calendar_payload(next, OfferSource::Calendar, None);
            offers(app).with(|o| o.book.forget_offered(&event_key(next.calendar_id, &next.uid)));
            offer_event(app, payload, next.end, true, false);
        }
        return;
    }
    // What the next recording is filed under. A change of hands nobody can
    // judge is the same call until the pipeline says otherwise, so it keeps
    // the meeting this one was begun for -- never the one `meeting_now`
    // names, which is never the meeting being recorded and may be the next
    // one about to start. Another call, or the meeting that has begun, is
    // filed under the meeting on now (fitting its program).
    let (event_id, filed_under_next) = match handover {
        Handover::Unsure => (current.event_id, false),
        Handover::NewCall | Handover::RollOver => (next.map(|n| n.event_id), true),
    };
    // The calendar's own offer for it must not come as well.
    if filed_under_next && let Some(next) = next {
        offers(app).with(|o| {
            o.book.mark_offered(
                &event_key(next.calendar_id, &next.uid),
                next.end,
                jiff::Timestamp::now(),
            );
        });
    }
    // A meeting that has begun is its own note, and the earlier one is not
    // its business. Any other change of hands may be the same call, and the
    // person already chose to take notes on this one whatever the settings
    // say about asking: a new recording follows, and the pipeline decides.
    let carry = match handover {
        Handover::RollOver => Carry::Apart(current.id),
        Handover::NewCall | Handover::Unsure => Carry::After(current.id),
    };
    let began =
        crate::meeting::begin(app.clone(), Ctx::local(), event_id, None, None, true, carry).await;
    match began {
        Ok(_) => {
            let text = match (handover, next) {
                (Handover::RollOver, Some(next)) => rollover_text(&current.title, &next.title),
                _ => following_text(),
            };
            offers(app).with(|o| o.shown.push(CONTINUE_KEY.to_string()));
            raise_notice(app, CONTINUE_KEY, &text);
        }
        Err(e) => {
            report_failure(app, "", &e);
            // The call is not to go unrecorded with nothing to press: the
            // recording just stopped is offered back, to carry on.
            crate::recordcard::offer_resume(app, current.id, current.title.clone()).await;
        }
    }
}

async fn mic_started(app: &AppHandle, app_name: Option<String>) {
    let session = app.state::<AppState>().session().as_session();
    let asked = session.call(Ctx::local(), "meeting_now", json!({ "app": app_name })).await;
    let now: MeetingNow = match asked {
        Ok(value) => match serde_json::from_value(value) {
            Ok(now) => now,
            Err(e) => {
                tracing::debug!(error = %e, "meeting_now answered oddly");
                return;
            }
        },
        // Locked, no vault open, a remote that is away: no offer, and no
        // fuss -- the person has not asked for anything.
        // Logged at info, as is the settings' no below: the journal shows the
        // microphone being noticed, and an offer that then never comes has
        // to say why there too.
        Err(e) => {
            tracing::info!(error = %e, "no microphone offer: the service did not answer");
            return;
        }
    };
    if !now.offers || !now.mic_offer {
        tracing::info!(
            offers = now.offers,
            mic_offer = now.mic_offer,
            "no microphone offer: turned off in Settings, Meetings"
        );
        return;
    }
    // The answer took a moment, and the world moved: somebody may have
    // started a recording by hand, or the call may already be over.
    if crate::meeting::state_already_recording(app) {
        offers(app).with(|o| {
            if o.recording_started.is_some_and(|at| at.elapsed() <= LINK_WINDOW) {
                o.mic_linked = true;
            }
        });
        return;
    }
    let still_on = app.try_state::<crate::micwatch::MicWatch>().is_some_and(|m| m.session_active());
    if !still_on {
        return;
    }
    // A call that is back moments after a recording of it stopped is the
    // same meeting: carry its note on rather than start another -- by
    // itself only when it is clearly the same call, otherwise by asking.
    let event_now = now.event.as_ref().map(|e| event_key(e.calendar_id, &e.uid));
    let mut rejoin = offers(app).with(|o| {
        rejoin_for(
            o.last_stop.as_ref(),
            now.resume.as_ref(),
            o.last_stop_elapsed(),
            app_name.as_deref(),
            event_now.as_deref(),
            now.ready,
        )
    });
    let had_resume = now.resume.is_some();
    // Behind a locked screen nothing starts by itself: ask.
    if rejoin == Rejoin::Continue && crate::screenlock::locked().await {
        rejoin = Rejoin::Ask;
    }
    if let (Some(resume), Rejoin::Continue) = (now.resume.as_ref(), rejoin) {
        let event_id = now.event.as_ref().map(|e| e.event_id);
        // Back in the same calendar meeting, on the same program, having
        // dropped out of it: that is the meeting carried on, as it always
        // was. With no meeting to go by, two calls on one program -- a
        // WhatsApp call in the browser, then a Meet in it -- look just like
        // this, so the pipeline decides once the words are in.
        let sure = event_id.is_some();
        let (title, carry) = if sure {
            (Some(resume.title.clone()), Carry::On(resume.recording_id))
        } else {
            // Not the earlier note's title: if this turns out to be another
            // call it is a note of its own, and the service names it.
            (None, Carry::After(resume.recording_id))
        };
        let began =
            crate::meeting::begin(app.clone(), Ctx::local(), event_id, title, None, true, carry)
                .await;
        match began {
            Ok(_) => {
                let text = continuing_text(&resume.title, sure);
                offers(app).with(|o| o.shown.push(CONTINUE_KEY.to_string()));
                raise_notice(app, CONTINUE_KEY, &text);
                return;
            }
            Err(e) => {
                // The call is not to go unrecorded without a word: say so,
                // and ask instead. `last_stop` is still there for it.
                report_failure(app, "", &e);
                rejoin = Rejoin::Ask;
            }
        }
    }
    if let (Some(resume), Rejoin::Ask) = (now.resume.as_ref(), rejoin) {
        offers(app).with(|o| o.last_stop = None);
        let mut payload = match &now.event {
            Some(event) => calendar_payload(event, OfferSource::Microphone, app_name),
            None => {
                offers(app).with(|o| mic_payload(o.book.next_mic_number(), app_name, now.ready))
            }
        };
        payload.auto_record = now.auto_record;
        payload.automatic = false;
        payload.ready = now.ready;
        payload.title = format!("{CONTINUE_PREFIX}{}", resume.title);
        payload.continues = Some(resume.recording_id);
        let expires = now.event.as_ref().map(|e| e.end);
        // Replaces an earlier offer for the same event: this one
        // knows which note to carry on.
        raise(app, payload, expires, true);
        return;
    }
    match now.event {
        Some(event) => {
            let mut payload = calendar_payload(&event, OfferSource::Microphone, app_name);
            // A recording of this meeting ended lately and the shell lost
            // track of it (a restart, say): it may have been stopped on
            // purpose, so ask rather than start it again unasked.
            if had_resume {
                payload.automatic = false;
            }
            // The microphone going live is the join. A recording already
            // running holds the offer back, and that one is asked rather
            // than counted down the moment the previous recording stops.
            offer_event(app, payload, event.end, true, false);
        }
        None => {
            let mut payload =
                offers(app).with(|o| mic_payload(o.book.next_mic_number(), app_name, now.ready));
            payload.auto_record = now.auto_record;
            raise(app, payload, None, true);
        }
    }
}

/// The microphone has been free of other applications long enough that the
/// call is over. Called by [`crate::micwatch`].
///
/// Every offer that was made because of the call is withdrawn. A recording
/// that was started during it -- see [`on_recording_started`] -- is
/// stopped, if the person has "stop when the call ends" on
/// (`MeetingSettings::auto_stop`, read the way `meeting::read_auto_stop`
/// does at the start of a recording). Stopped, never discarded: the notes
/// of a call that has ended are exactly what was asked for.
pub fn on_mic_ended(app: &AppHandle) {
    let withdrawn: Vec<String> = offers(app).with(|o| {
        o.book
            .pending
            .iter()
            .filter(|p| p.payload.source == OfferSource::Microphone && p.payload.event_id.is_some())
            .map(|p| p.payload.key.clone())
            .collect()
    });
    settle_where(app, |p| p.payload.source == OfferSource::Microphone);
    offers(app).with(|o| withdrawn.iter().for_each(|key| o.book.forget_offered(key)));
    // A calendar meeting's card that began counting down, or asking, when the
    // call was joined goes back to asking to join: the call is over, and
    // nobody said to record an empty room.
    if let Some(payload) = offers(app).with(|o| o.joined(jiff::Timestamp::now())) {
        show_still(app, &payload.key, CardPhase::Join);
    }
    let (linked, name) = offers(app).with(|o| {
        // A recording begun before the call was joined learns whose call it
        // was only now; a rejoin is of that application's.
        if o.mic_linked
            && let Some(r) = o.running.as_mut()
            && r.app.is_none()
        {
            r.app = o.mic_app.clone();
        }
        (std::mem::take(&mut o.mic_linked), o.mic_app.take())
    });
    if !linked || !crate::meeting::state_already_recording(app) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let session = app.state::<AppState>().session().as_session();
        if !crate::meeting::read_auto_stop(&session).await {
            return;
        }
        let title = app
            .state::<AppState>()
            .capture()
            .lock()
            .unwrap()
            .as_ref()
            .and_then(crate::capture::CaptureSlot::handle)
            .and_then(|h| h.status())
            .map(|s| s.title);
        match crate::meeting::stop_because(&app, false, StopCause::CallEnded).await {
            Ok(()) => {
                let text = call_ended_text(title.as_deref().unwrap_or("the call"), name.as_deref());
                offers(&app).with(|o| o.shown.push(CALL_ENDED_KEY.to_string()));
                raise_notice(&app, CALL_ENDED_KEY, &text);
            }
            Err(e) => {
                tracing::warn!(error = %e, "could not stop the recording when the call ended")
            }
        }
    });
}

/// A recording has started, by any route. Called by
/// [`crate::meeting::begin`] once it succeeds.
///
/// Remembers whether a call is on, so [`on_mic_ended`] knows this recording
/// belongs to it; and withdraws every pending offer, since there is one
/// microphone and it is spoken for.
/// `event_id` is the event it was begun for, as [`crate::meeting::begin`]
/// asked; kept only when the recording did end up tied to an event.
pub(crate) fn on_recording_started(
    app: &AppHandle,
    recording: &Recording,
    event_id: Option<EventId>,
) {
    let in_call = app.try_state::<crate::micwatch::MicWatch>().is_some_and(|m| m.session_active());
    offers(app).with(|o| {
        o.mic_linked = in_call;
        o.recording_started = Some(std::time::Instant::now());
        o.running = Some(Running {
            id: recording.id,
            title: recording.title.clone(),
            key: recording.event.as_ref().map(|e| event_key(e.calendar_id, &e.uid)),
            event_start: recording.event.as_ref().map(|e| e.start),
            end: recording.event.as_ref().map(|e| e.end),
            started: recording.started_at,
            app: if in_call { o.mic_app.clone() } else { None },
            event_id: event_id.filter(|_| recording.event.is_some()),
        });
        // Whatever it was, it has been used or is not wanted now.
        o.last_stop = None;
    });
    settle_where(app, |_| true);
}

/// A recording has stopped, by any route: [`crate::meeting::stop`], or the
/// capture thread ending on its own (`capture/run.rs`'s `clear_stale_slot`).
/// `cause` is why, for [`mic_started`]'s rejoin.
///
/// "Taking notes for ..." comes down, since it is no longer true and its
/// Stop button would otherwise stop whatever is recorded next; and the
/// offers held back while this was recording -- see `Book::deferred` -- are
/// made now, if their meetings are not over.
pub(crate) fn on_recording_stopped(app: &AppHandle, cause: StopCause) {
    let (stale, deferred) = offers(app).with(|o| {
        o.mic_linked = false;
        o.recording_started = None;
        // Kept to carry on if the call is rejoined; see `mic_started`.
        let now = jiff::Timestamp::now();
        o.last_stop = o
            .running
            .take()
            .filter(|_| cause != StopCause::Rollover)
            .map(|r| LastStop::of(r, cause, now));
        let stale: Vec<String> = o.shown.iter().filter(|k| *k != CALL_ENDED_KEY).cloned().collect();
        o.shown.retain(|k| k == CALL_ENDED_KEY);
        (stale, o.book.take_deferred(jiff::Timestamp::now()))
    });
    for key in stale {
        crate::notice::withdraw(app, &key);
    }
    for p in deferred {
        // Asked, not counted down: a recording that begins the moment the
        // previous one stops was the thing `defer` exists to prevent.
        raise(app, p.payload, p.expires, false);
    }
}

/// The vault locked: every offer names a meeting, which is decrypted
/// contents of the vault, so every one goes -- pending, held back, on the
/// tray and in the notification centre -- the way a toast quoting a title
/// does in the window. So do the briefs, which say who was to be at them and
/// what was to be raised. The interface empties its own list on lock already.
pub(crate) fn on_locked(app: &AppHandle) {
    let shown = offers(app).with(|o| {
        o.book.deferred.clear();
        o.briefs.clear();
        o.countdown_gen = o.countdown_gen.wrapping_add(1);
        o.notice = None;
        std::mem::take(&mut o.shown)
    });
    crate::panel::dismiss_owner(app, crate::panel::Owner::Meeting);
    // The recording card's notes and answers are the meeting's words too.
    crate::recordcard::on_locked(app);
    emit(app, COUNTDOWN_EVENT, &json!({ "key": "", "seconds": null }));
    for key in shown {
        crate::notice::withdraw(app, &key);
    }
    settle_where(app, |_| true);
}
