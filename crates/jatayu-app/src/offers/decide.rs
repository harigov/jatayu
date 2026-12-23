//! What to do about a recording and a call: whether one carries on, rolls
//! over or changes hands. No window and no clock of its own.

use super::*;

/// Why a recording stopped, as far as the offers hub is concerned: whether a
/// call that is rejoined moments later carries on the same note by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StopCause {
    /// The call application let go of the microphone ([`on_mic_ended`]).
    CallEnded,
    /// A person stopped it: the command, the tray, the card, a notice.
    Manual,
    /// The capture thread ended it by itself: past the event's end and
    /// quiet, or the audio could not be kept going.
    Automatic,
    /// Stopped to begin the next meeting's recording ([`on_mic_restarted`]).
    /// Nothing is carried on from it.
    Rollover,
}

/// The recording that is running, as far as the hub needs to know it.
#[derive(Debug, Clone)]
pub(super) struct Running {
    pub(super) id: RecordingId,
    pub(super) title: String,
    /// The calendar event it is tied to, as [`event_key`] spells it.
    pub(super) key: Option<String>,
    /// When that event starts.
    pub(super) event_start: Option<jiff::Timestamp>,
    /// When that event ends.
    pub(super) end: Option<jiff::Timestamp>,
    /// When this recording began: a meeting that started before it is not
    /// the next one.
    pub(super) started: jiff::Timestamp,
    /// The application whose call it is being taken on, when the platform
    /// named one: what tells a rejoin of this call from some other call.
    pub(super) app: Option<String>,
    /// The calendar event it was begun for, by id, when it was begun with
    /// one: what a recording that follows it on the same call is begun for
    /// too. `meeting_now` never names it while it is being recorded.
    pub(super) event_id: Option<EventId>,
}

/// The recording that stopped last, kept for [`REJOIN_WINDOW_MS`] so a call
/// that is rejoined can carry it on.
#[derive(Debug, Clone)]
pub(super) struct LastStop {
    pub(super) id: RecordingId,
    pub(super) at: std::time::Instant,
    pub(super) cause: StopCause,
    /// The calendar event it was tied to, as [`event_key`] spells it.
    pub(super) key: Option<String>,
    /// The call application it was taken on, if one was named.
    pub(super) app: Option<String>,
    /// It stopped within [`ROLLOVER_LEAD`] of its meeting's end, or after
    /// it: the person may well have left for the next meeting rather than
    /// dropped out of this one, so a call that starts now is not carried on
    /// without asking.
    pub(super) near_end: bool,
}

impl LastStop {
    /// The last stop of `running`, for `cause`, at `now`.
    pub(super) fn of(running: Running, cause: StopCause, now: jiff::Timestamp) -> LastStop {
        let near_end = running
            .end
            .is_some_and(|end| end.checked_sub(ROLLOVER_LEAD).is_ok_and(|from| now >= from));
        LastStop {
            id: running.id,
            at: std::time::Instant::now(),
            cause,
            key: running.key,
            app: running.app,
            near_end,
        }
    }
}

/// What to do about a call that starts while a recording of the same
/// meeting stopped moments ago.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rejoin {
    /// Nothing to carry on: the ordinary offer.
    No,
    /// The call ended and is back: carry on without asking.
    Continue,
    /// A person stopped it: ask, and carry on if they say take.
    Ask,
}

/// Decide a [`Rejoin`] from what the hub remembers of the last stop and what
/// the service says a call starting now would carry on. Both must name the
/// same recording, and the stop must be within [`REJOIN_WINDOW_MS`] -- the
/// service has its own clock and this the hub's, so each is checked.
///
/// The service's hint only says a recording ended lately, not that this is
/// its call: any application taking the microphone within the window would
/// otherwise be folded into the earlier note. So carrying on without asking
/// needs the call to have ended by itself, the new session to be of the same
/// application (both named, compared without regard to case), the speech
/// models to be ready, the meeting chosen now, if one is, to be the one
/// that was recorded, and the stop not to have come at or near the end of
/// its meeting -- leaving then and joining a call is how the next meeting
/// starts, and the calendar may still say the first is on. When only the
/// application or only the meeting matches it asks; when neither does the
/// hint is ignored. The ask offers a new note as well as carrying on.
pub(super) fn rejoin_for(
    last: Option<&LastStop>,
    resume: Option<&ResumeHint>,
    elapsed: std::time::Duration,
    app: Option<&str>,
    event: Option<&str>,
    ready: bool,
) -> Rejoin {
    let (Some(last), Some(resume)) = (last, resume) else { return Rejoin::No };
    let within = i64::try_from(elapsed.as_millis())
        .is_ok_and(|ms| ms <= jatayu_core::meeting::REJOIN_WINDOW_MS);
    if last.id != resume.recording_id || !within || last.cause == StopCause::Rollover {
        return Rejoin::No;
    }
    let same_app = matches!((last.app.as_deref(), app),
        (Some(a), Some(b)) if a.to_lowercase() == b.to_lowercase());
    let same_event = event.is_some() && event == last.key.as_deref();
    let event_fits = event.is_none() || same_event;
    if last.cause == StopCause::CallEnded && same_app && ready && event_fits && !last.near_end {
        Rejoin::Continue
    } else if same_app || same_event {
        Rejoin::Ask
    } else {
        Rejoin::No
    }
}

/// The title the recording that continues is given: an offer's own title
/// without the words that say it continues.
pub(super) fn continued_title(offer_title: &str) -> &str {
    offer_title.strip_prefix(CONTINUE_PREFIX).unwrap_or(offer_title)
}

/// Whether the call's microphone stream being replaced means the next
/// meeting has begun, and so the running recording should end and another
/// begin. `current_key` and `current_end` are the running recording's
/// calendar event, if it has one; `next_key` and `next_start` are the
/// meeting the service says is on now; `recorded` is that the service
/// found a recording of that same meeting that ended lately -- it was just
/// recorded and stopped, and is not to be recorded again over this one.
///
/// A different meeting is not enough, since a meeting that overlaps this
/// one is not this one ending: the recording rolls over when the current
/// meeting is over or within [`ROLLOVER_LEAD`] of being so. One with no
/// meeting of its own rolls over only when the next has started or is
/// within [`ROLLOVER_NO_MEETING_LEAD`] of it, so a stream that blips in
/// an ad hoc call does not cut it off for a meeting that is minutes away.
/// The same rule Screenpipe uses -- split only when the microphone is taken
/// again after the bound event ended and the calendar selects another.
///
/// The next meeting must also start after the running recording did, and
/// after the current event's start when there is one. The service can name
/// a long meeting that is on now but began earlier (an all-day-ish
/// "Offsite"), and near the current meeting's end any restart would
/// otherwise roll into it.
pub(super) fn should_roll_over(
    current: &Running,
    next_key: &str,
    next_start: jiff::Timestamp,
    recorded: bool,
    now: jiff::Timestamp,
) -> bool {
    let (current_key, current_end) = (current.key.as_deref(), current.end);
    if recorded || current_key == Some(next_key) {
        return false;
    }
    if next_start <= current.started || current.event_start.is_some_and(|s| next_start <= s) {
        return false;
    }
    match (current_key, current_end) {
        (Some(_), Some(end)) => end.checked_sub(ROLLOVER_LEAD).is_ok_and(|from| now >= from),
        // Tied to a meeting whose end is not known: leave it be.
        (Some(_), None) => false,
        (None, _) => next_start.checked_sub(ROLLOVER_NO_MEETING_LEAD).is_ok_and(|from| now >= from),
    }
}

/// What the call's microphone stream being replaced (every stream id gone)
/// means for the recording that is running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Handover {
    /// The calendar's next meeting has begun: the existing roll-over, which
    /// keeps the two notes apart (`Carry::Apart`).
    RollOver,
    /// Two different known programs -- a Slack huddle, then Chrome -- so
    /// definitely another call. What follows is taken or offered as a fresh
    /// call would be, and told it follows this one.
    NewCall,
    /// The same program, or one unnamed: it may be the next call or the
    /// same one over again. Notes go on in a new recording that follows
    /// this one, whatever the settings ask, and the pipeline decides.
    Unsure,
}

/// Decide a [`Handover`]: `roll_over` is [`should_roll_over`]'s answer for
/// the meeting the service says is on now; `new_app` is the application the
/// platform now names. The calendar's say comes first, then the programs:
/// only when both are named and differ is it surely another call.
pub(super) fn after_handover(
    current: &Running,
    new_app: Option<&str>,
    roll_over: bool,
) -> Handover {
    if roll_over {
        Handover::RollOver
    } else if jatayu_core::meeting::calls::same_app(current.app.as_deref(), new_app) == Some(false)
    {
        Handover::NewCall
    } else {
        Handover::Unsure
    }
}
