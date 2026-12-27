//! Audio that had not reached the vault when its recording ended.
//!
//! It is held in memory and sent from a thread of its own, for as long as the
//! app runs and stays connected where it was recording to, and whatever
//! becomes of it is said.

use std::sync::PoisonError;

use jatayu_service::events::Notification;

use super::*;

/// The waits between tries: doubled from the first up to the longest.
const FIRST_WAIT: Duration = Duration::from_secs(5);
const LONGEST_WAIT: Duration = Duration::from_secs(60);
/// How long it is tried for.
const GIVE_UP_AFTER: Duration = Duration::from_secs(12 * 60 * 60);
/// The key every notice about it shares, so the latest replaces the last.
const NOTICE_KEY: &str = "recording:unsent";

/// What is still waiting to be sent: each recording's title and where to.
static WAITING: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// Carry on sending what `sink` holds, on a thread of its own.
pub(super) fn keep(sink: Box<dyn ChunkSink>, events: Option<Arc<dyn EventSink>>, title: String) {
    let spawned = std::thread::Builder::new()
        .name("recording-outbox".into())
        .spawn(move || send(sink, events.as_deref(), &title, std::thread::sleep));
    if let Err(e) = spawned {
        tracing::error!(error = %e, "the rest of a recording could not be kept to send");
    }
}

/// Finish `sink`, however long it takes, and say how it went.
pub(super) fn send(
    mut sink: Box<dyn ChunkSink>,
    events: Option<&dyn EventSink>,
    title: &str,
    mut wait: impl FnMut(Duration),
) {
    let computer = sink.computer().unwrap_or_else(|| "your vault".into());
    let say = |notice: Notification, body: String| {
        if let Some(events) = events {
            events.notify(
                notice
                    .body(body)
                    .domain(jatayu_service::Scope::Meetings)
                    .for_user()
                    .key(NOTICE_KEY),
            );
        }
    };
    say(
        Notification::warning("Recording not all sent yet"),
        format!("Not all of “{title}” has reached {computer}. Keep Jatayu open."),
    );
    let entry = (title.to_string(), computer.clone());
    waiting().push(entry.clone());

    let (mut delay, mut waited) = (FIRST_WAIT, Duration::ZERO);
    let sent = loop {
        // In seconds, so that a session that has been left is let go of at
        // once rather than a minute later.
        let mut left = delay;
        while !left.is_zero() && !sink.over() {
            let step = left.min(Duration::from_secs(1));
            wait(step);
            left -= step;
        }
        waited += delay;
        if sink.over() {
            break false;
        }
        match sink.finish() {
            Ok(()) => break true,
            Err(e) => tracing::debug!(error = %e, "the rest of a recording is still unsent"),
        }
        if sink.refused() || waited >= GIVE_UP_AFTER {
            break false;
        }
        delay = (delay * 2).min(LONGEST_WAIT);
    };

    let mut left_over = waiting();
    if let Some(at) = left_over.iter().position(|e| *e == entry) {
        left_over.remove(at);
    }
    drop(left_over);
    if sent {
        say(
            Notification::new(jatayu_service::Level::Success, "Recording sent"),
            format!("“{title}” has reached {computer}."),
        );
    } else if sink.refused() {
        say(
            Notification::warning("Recording not all sent"),
            format!("The last part of “{title}” couldn’t be added."),
        );
    } else {
        say(Notification::warning("Recording not all sent"), not_sent(title, &computer));
    }
}

fn waiting() -> std::sync::MutexGuard<'static, Vec<(String, String)>> {
    WAITING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn not_sent(title: &str, computer: &str) -> String {
    format!("The end of “{title}” was not sent to {computer}.")
}

/// Jatayu is quitting: say what has not been sent, which goes with it.
pub(crate) fn say_unsent(app: &AppHandle) {
    let unsent = waiting().clone();
    for (title, computer) in &unsent {
        crate::notice::show(
            app,
            NOTICE_KEY,
            "Recording not all sent",
            &not_sent(title, computer),
            &[],
        );
    }
    if !unsent.is_empty() {
        // The notification is handed over on another thread.
        std::thread::sleep(Duration::from_millis(500));
    }
}
