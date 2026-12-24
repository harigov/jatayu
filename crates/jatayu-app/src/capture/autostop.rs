//! When a recording is stopped by itself. A pure decision.

use super::*;

// ---- auto-stop, a pure decision -----------------------------------------

/// What auto-stop should do right now. A pure function of the event's end,
/// the current time, and how long each track has been quiet -- no clock,
/// no audio device, so it is exercised directly in tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoStopDecision {
    /// Nothing to do: before the event's end, one of the tracks is still
    /// live, or the call is still on.
    Continue,
    /// Both tracks have been quiet for [`AUTO_STOP_QUIET`] since the event
    /// ended: stop.
    Stop,
    /// Past [`AUTO_STOP_ASK_AFTER`] since the event ended and still going:
    /// ask, rather than keep guessing.
    AskToContinue,
}

/// `mic_silent_ms`/`system_silent_ms`: how long each track has been
/// continuously quiet, as of `now`. `event_end`: the calendar event's end,
/// if this recording has one -- without it, auto-stop never acts, because
/// there is nothing to measure "past" against. Only quiet since then counts:
/// a lull before the scheduled end says nothing about a meeting that runs
/// over. `doubtful`: the quiet proves less than it should -- another
/// application still has the microphone, so the call is most likely not over
/// (its end is [`crate::offers::on_mic_ended`]'s to notice), or the system
/// track is not being heard -- and only [`AUTO_STOP_ASK_AFTER`] of it is
/// enough. `quiet`: how long both
/// tracks must stay silent before acting -- [`AUTO_STOP_QUIET`] in
/// production, threaded through explicitly rather than read from the
/// constant so a test can shorten it without changing production's own
/// value; see [`start`]'s `auto_stop_quiet` parameter.
pub fn auto_stop_decision(
    event_end: Option<Timestamp>,
    now: Timestamp,
    mic_silent_ms: u64,
    system_silent_ms: u64,
    doubtful: bool,
    quiet: Duration,
) -> AutoStopDecision {
    let Some(end) = event_end else { return AutoStopDecision::Continue };
    if now < end {
        return AutoStopDecision::Continue;
    }
    let quiet = quiet_needed(quiet, doubtful);
    if quiet_since_end(end, now, mic_silent_ms, system_silent_ms) >= quiet {
        return AutoStopDecision::Stop;
    }
    let ask_after = jiff::SignedDuration::new(AUTO_STOP_ASK_AFTER.as_secs() as i64, 0);
    if let Ok(threshold) = end.checked_add(ask_after)
        && now >= threshold
    {
        return AutoStopDecision::AskToContinue;
    }
    AutoStopDecision::Continue
}

/// How long both tracks must stay quiet: see [`auto_stop_decision`].
fn quiet_needed(quiet: Duration, doubtful: bool) -> Duration {
    if doubtful { quiet.max(AUTO_STOP_ASK_AFTER) } else { quiet }
}

/// How long both tracks have been quiet, counted from the event's `end` at
/// the earliest.
fn quiet_since_end(
    end: Timestamp,
    now: Timestamp,
    mic_silent_ms: u64,
    system_silent_ms: u64,
) -> Duration {
    let since_end = Duration::try_from(now.duration_since(end)).unwrap_or_default();
    Duration::from_millis(mic_silent_ms.min(system_silent_ms)).min(since_end)
}

/// When auto-stop *will* act, if both tracks are currently silent past the
/// event's end -- `CaptureStatus::auto_stop_at`. `None` unless armed: past
/// the event's end, and both tracks silent right now. `doubtful` and `quiet`:
/// see [`auto_stop_decision`].
pub fn auto_stop_at(
    event_end: Option<Timestamp>,
    now: Timestamp,
    mic_silent_ms: u64,
    system_silent_ms: u64,
    doubtful: bool,
    quiet: Duration,
) -> Option<Timestamp> {
    let end = event_end?;
    if now < end || mic_silent_ms == 0 || system_silent_ms == 0 {
        return None;
    }
    let so_far = quiet_since_end(end, now, mic_silent_ms, system_silent_ms);
    now.checked_sub(so_far).ok()?.checked_add(quiet_needed(quiet, doubtful)).ok()
}
