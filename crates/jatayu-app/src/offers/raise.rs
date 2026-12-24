//! Raising an offer: everywhere it is shown, its expiry, the face its card
//! wears and the countdown.

use super::*;

// ---- raising ----------------------------------------------------------------

/// A calendar offer from the service. Called by
/// [`crate::events::WindowSink`].
///
/// For "Always" (`automatic`, and `ready`), the offer is not a question:
/// the call has already been recorded without asking on every other window
/// watching this vault, so this one starts capturing too -- through
/// [`crate::meeting::start_automatic`], the same hook a press of "Take
/// notes" goes through -- and the event is forwarded so
/// `meetings.svelte.ts` can show its toast and refresh the recordings list.
/// `recordingId` is left empty either way: `start_automatic` begins the
/// microphone on its own task rather than blocking this call on it, and
/// the interface re-polls `active_recording` instead, which is how the pill
/// finds the recording that resulted.
///
/// Anything else is a question, and is asked everywhere the person might
/// be: the banner, a notification and the tray. Unless a recording is
/// already running -- one microphone, one call -- in which case there is
/// nothing to ask.
pub fn on_calendar_offer(app: &AppHandle, offer: MeetingOffer) {
    let payload = calendar_payload(&offer, OfferSource::Calendar, None);
    // Already in the call: the countdown or the ask to take notes, not the
    // join card.
    offer_event(app, payload, offer.end, mic_live(app));
}

/// The part [`on_calendar_offer`] and a microphone offer tied to an event
/// share: not twice, automatically or as a question.
pub(super) fn offer_event(
    app: &AppHandle,
    payload: OfferPayload,
    end: jiff::Timestamp,
    joined: bool,
) {
    let now = jiff::Timestamp::now();
    let first = offers(app).with(|o| o.book.mark_offered(&payload.key, end, now));
    if !first {
        if joined {
            note_joined(app, &payload.key);
        }
        return;
    }
    if end <= now {
        // Over before it was heard about.
        return;
    }
    if crate::meeting::state_already_recording(app) {
        // Held back until the recording ends -- see `Book::deferred` -- and
        // then asked, never started on its own: a recording that begins
        // the moment another stops, unasked, is not what "Always" meant.
        let mut payload = payload;
        payload.automatic = false;
        offers(app).with(|o| o.book.defer(payload, Some(end)));
        return;
    }
    if payload.automatic
        && let Some(event_id) = payload.event_id
    {
        crate::meeting::start_automatic(app.clone(), event_id);
        emit(app, OFFER_EVENT, &payload);
        let brief = offers(app).with(|o| o.briefs.get(&payload.key).cloned());
        let text = automatic_notice_text(&payload, brief.as_ref());
        offers(app).with(|o| o.shown.push(payload.key.clone()));
        raise_notice(app, &payload.key, &text);
        return;
    }
    raise(app, payload, Some(end), joined);
}

/// Put an offer up everywhere: pending, the interface, a notification
/// unless the window is in front already, and the tray.
pub(super) fn raise(
    app: &AppHandle,
    payload: OfferPayload,
    expires: Option<jiff::Timestamp>,
    joined: bool,
) {
    let key = payload.key.clone();
    offers(app).with(|o| o.book.push(payload.clone(), expires));
    emit(app, OFFER_EVENT, &payload);
    refresh_tray(app);
    if let Some(end) = expires {
        schedule_expiry(app, key, end);
    }
    // The corner card replaces the system notification for this offer. One
    // that is not ready keeps the notification: it is a prompt to set notes
    // up, which a card with a button to start recording would be no use for.
    let phase = card_phase(payload.auto_record, payload.ready, joined);
    match phase {
        Some(CardPhase::Countdown) => arm_countdown(app, &payload.key),
        Some(phase) => show_still(app, &payload.key, phase),
        None => {
            let brief = offers(app).with(|o| o.briefs.get(&payload.key).cloned());
            raise_notice(app, &payload.key, &notice_text(&payload, brief.as_ref()));
        }
    }
    if phase.is_some() {
        fetch_brief(app, &payload);
    }
}

/// Withdraw an offer at `end`, if nobody has answered it by then: a
/// meeting that is over is not worth taking notes of.
fn schedule_expiry(app: &AppHandle, key: String, end: jiff::Timestamp) {
    let wait = (end.as_second() - jiff::Timestamp::now().as_second()).max(0) as u64;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
        settle(&app, &key);
    });
}

/// Which face the corner card wears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CardPhase {
    /// Before the meeting is joined: join it and record.
    Join,
    /// Joined, with auto-record on: recording starts when the countdown ends.
    Countdown,
    /// Joined, with auto-record off: take notes? Nothing starts by itself.
    Ask,
}

impl CardPhase {
    /// The face the card goes back to after an attempt to record failed:
    /// still asking, never counting down again -- a countdown that failed
    /// would only fail again in fifteen seconds. A meeting that was joined
    /// stays joined, so the ask does not offer to join it a second time.
    pub(super) fn asking(self) -> CardPhase {
        match self {
            CardPhase::Join => CardPhase::Join,
            CardPhase::Countdown | CardPhase::Ask => CardPhase::Ask,
        }
    }
}

/// `None` keeps the system notification: the offer is not one recording could
/// start from. Otherwise it is a card, and `joined` -- the call is on -- says
/// which face: the ask before it, and after it either the countdown, with
/// auto-record on, or the ask to take notes, with it off. A deferred offer is
/// raised with `joined` false, so that a countdown does not begin the moment
/// another recording stops.
pub(super) fn card_phase(auto_record: bool, ready: bool, joined: bool) -> Option<CardPhase> {
    if !ready {
        return None;
    }
    Some(match (joined, auto_record) {
        (false, _) => CardPhase::Join,
        (true, true) => CardPhase::Countdown,
        (true, false) => CardPhase::Ask,
    })
}

fn mic_live(app: &AppHandle) -> bool {
    app.try_state::<crate::micwatch::MicWatch>().is_some_and(|m| m.session_active())
}

/// Put `key`'s card up, or change it where it is, wearing `phase`. Does
/// nothing if the offer is no longer pending: a card with no offer behind it
/// would have buttons that answer nothing.
///
/// A card that was another offer's goes down first, and the interface's
/// banner hears the countdown, or that there is none.
fn show_card(app: &AppHandle, key: &str, phase: CardPhase, seconds: u32) {
    let (now, zone) = (jiff::Timestamp::now(), TimeZone::system());
    let shown = offers(app).with(|o| {
        o.book.find(key, now)?;
        let gone = o.notice.replace(Card { key: key.to_string(), phase, seconds }).map(|c| c.key);
        o.panel(key, now, &zone).map(|panel| (gone, panel))
    });
    let Some((gone, panel)) = shown else { return };
    emit(
        app,
        COUNTDOWN_EVENT,
        &json!({ "key": key, "seconds": (phase == CardPhase::Countdown).then_some(seconds) }),
    );
    if let Some(gone) = gone.filter(|g| g != key) {
        crate::panel::dismiss(app, &gone);
    }
    crate::panel::show(app, panel);
}

/// Draw `key`'s card again from what is kept -- the same face, with whatever
/// its brief says now. Nothing if the card is not up, and it is never put up
/// by this: a brief arriving a moment after the card was answered must not
/// bring it back.
pub(super) fn redraw(app: &AppHandle, key: &str) {
    let (now, zone) = (jiff::Timestamp::now(), TimeZone::system());
    if let Some(panel) = offers(app).with(|o| o.panel(key, now, &zone)) {
        crate::panel::update(app, key, |shown| *shown = panel);
    }
}

/// A card on a face that does not count down: the ask to join, or the ask to
/// take notes.
pub(super) fn show_still(app: &AppHandle, key: &str, phase: CardPhase) {
    let generation = offers(app).with(|o| {
        o.countdown_gen = o.countdown_gen.wrapping_add(1);
        o.countdown_gen
    });
    show_card(app, key, phase, 0);
    spawn_clock(app, key.to_string(), generation);
}

/// How often a card that does not count down is drawn again, for the "in 2
/// min" in its kicker.
const CLOCK: std::time::Duration = std::time::Duration::from_secs(20);

/// Keep a still card's kicker true -- "in 2 min" does not stay true while the
/// card sits there -- until anything changes the card, which is what
/// `generation` is for.
pub(super) fn spawn_clock(app: &AppHandle, key: String, generation: u64) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(CLOCK).await;
            if !offers(&app).with(|o| o.countdown_gen == generation) {
                return;
            }
            redraw(&app, &key);
        }
    });
}

/// The meeting the card asks to join has been joined from the meeting
/// itself -- the microphone went live -- so the card moves on to the joined
/// face: the countdown with auto-record on, the ask to take notes without it.
fn note_joined(app: &AppHandle, key: &str) {
    let Some(payload) = offers(app).with(|o| o.asking(key, jiff::Timestamp::now())) else {
        return;
    };
    match card_phase(payload.auto_record, payload.ready, true) {
        Some(CardPhase::Countdown) => arm_countdown(app, key),
        Some(phase) => show_still(app, key, phase),
        None => {}
    }
}

fn arm_countdown(app: &AppHandle, key: &str) {
    let generation = offers(app).with(|o| {
        o.countdown_gen = o.countdown_gen.wrapping_add(1);
        o.countdown_gen
    });
    let deadline = std::time::Instant::now() + COUNTDOWN;
    show_card(app, key, CardPhase::Countdown, seconds_left(deadline));
    let app = app.clone();
    let key = key.to_string();
    tauri::async_runtime::spawn(async move {
        let zone = TimeZone::system();
        loop {
            let left = seconds_left(deadline);
            if left == 0 {
                break;
            }
            // Drawn from the brief kept, never fetched: this is five times a
            // second, and a card that has been replaced or cancelled stops
            // the count.
            if !tick_card(&app, &key, generation, left, &zone) {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        if !countdown_live(&app, &key, generation) {
            return;
        }
        if let Err(e) = answer(&app, &key, OfferAnswer::Take).await {
            // Cancel, lock and expiry settle the offer while this is
            // deciding to start. That is not a failure to tell anyone about.
            if e.code == "not_found" {
                return;
            }
            // `answer` has put the card back up, as the ask.
            report_failure(&app, &key, &e);
        }
    });
}

fn seconds_left(deadline: std::time::Instant) -> u32 {
    let ms = deadline.saturating_duration_since(std::time::Instant::now()).as_millis();
    u32::try_from(ms.div_ceil(1000)).unwrap_or(u32::MAX)
}

fn countdown_live(app: &AppHandle, key: &str, generation: u64) -> bool {
    offers(app).with(|o| {
        o.countdown_gen == generation && o.book.find(key, jiff::Timestamp::now()).is_some()
    })
}

/// One tick of `key`'s countdown, drawn in place. `false` if the card is no
/// longer the one `generation` is counting for -- cancelled, answered,
/// replaced -- which ends the count. Only ever changes a card that is up: a
/// tick landing as the card is answered must not put it back.
fn tick_card(app: &AppHandle, key: &str, generation: u64, seconds: u32, zone: &TimeZone) -> bool {
    let now = jiff::Timestamp::now();
    let Some(panel) = offers(app).with(|o| o.tick(key, generation, seconds, now, zone)) else {
        return false;
    };
    emit(app, COUNTDOWN_EVENT, &json!({ "key": key, "seconds": seconds }));
    crate::panel::update(app, key, |shown| *shown = panel);
    true
}

/// Take the card down if it is `key`'s, stopping its countdown. The face it
/// wore, if it was up.
pub(super) fn drop_notice(app: &AppHandle, key: &str) -> Option<CardPhase> {
    let was = offers(app).with(|o| {
        if o.notice.as_ref().is_none_or(|n| n.key != key) {
            return None;
        }
        o.countdown_gen = o.countdown_gen.wrapping_add(1);
        o.notice.take().map(|n| n.phase)
    })?;
    crate::panel::dismiss(app, key);
    emit(app, COUNTDOWN_EVENT, &json!({ "key": key, "seconds": null }));
    Some(was)
}

/// A notification, unless the window is in front of the person already --
/// visible and focused -- in which case the banner is, and a second
/// announcement of the same thing is noise.
///
/// Asking the window whether it is in front waits on the main thread, and
/// this is reached from the service's event sink in the middle of the
/// meeting watcher's tick, so the asking happens on a blocking thread of its
/// own rather than holding that tick up.
pub(super) fn raise_notice(app: &AppHandle, key: &str, text: &NoticeText) {
    let (app, key, text) = (app.clone(), key.to_string(), text.clone());
    tauri::async_runtime::spawn_blocking(move || {
        if window_in_front(&app) {
            return;
        }
        crate::notice::show(&app, &key, &text.summary, &text.body, &text.actions);
    });
}

fn window_in_front(app: &AppHandle) -> bool {
    app.get_webview_window(crate::MAIN_WINDOW)
        .is_some_and(|w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false))
}

pub(super) fn emit<S: serde::Serialize + Clone>(app: &AppHandle, event: &str, payload: S) {
    if let Err(e) = app.emit(event, payload) {
        tracing::debug!(error = %e, event, "a meeting offer event could not reach the interface");
    }
}
