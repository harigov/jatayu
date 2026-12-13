//! The number on the application's icon: the Dock's badge on macOS, the
//! launcher's count on Linux, an overlay on the taskbar button on Windows.
//!
//! What it counts is the person's choice, made in Settings and off by
//! default -- `ui/src/lib/badge.svelte.ts` keeps the choice, and
//! `commands::set_badge` hands it here. Everything chosen is added up into
//! one number: an icon has room for one, and the question it answers is "how
//! much is waiting for me", not "how much of which kind".
//!
//! Counted by the service where the vault is (`jatayu_service::shellview`'s
//! `badge_count`, asked through the window's session, so a vault on another
//! computer shows the same number) rather than sent by the interface, for the
//! reason the tray's meeting line is (see `tray.rs`): the window can be hidden with the process
//! still resident, and mail arriving at three in the afternoon has to reach
//! the icon whether or not a webview is awake to count it. The same three
//! things keep it current as keep that line current: a change the service
//! announces (`events::WindowSink::changed`), a lock or an unlock
//! (`events::WindowSink::lock_state`), and `desktop.rs`'s once-a-minute timer --
//! which is also what notices "due today" rolling over at midnight, and mail
//! a background sync wrote without announcing it.
//!
//! # Each count is one already on screen
//!
//! A badge that disagreed with the app it opens would be worse than none, so
//! every source is defined as a number the interface already draws:
//!
//! - **Tasks due today**: `TaskStats::due_today`, beside "Today" in the todo
//!   sidebar -- open tasks due today or already overdue.
//! - **Every open task**: `TaskStats::open_tasks`, beside "All tasks".
//! - **Unread mail**: unread messages in each mail account's inbox, leaving
//!   out threads snoozed away from it -- the mail sidebar's Inbox rows. See
//!   `Service::unread_inbox_count`, which the top bar's counts share.
//! - **The assistant**: unseen runs plus unseen proposals, the number on the
//!   assistant's button in the app bar.
//!
//! # Three platforms, three mechanisms
//!
//! macOS has the real thing, `NSDockTile`'s badge, and Tauri's
//! `set_badge_count` drives it. Windows gives a desktop application no count
//! at all, only an overlay icon on its taskbar button, so the number is drawn
//! here into a small image (`overlay_icon`) -- the way chat clients on Windows
//! do it. Linux has the `com.canonical.Unity.LauncherEntry` D-Bus signal,
//! which Ubuntu's dock, Dash to Dock, KDE Plasma's task manager and Plank
//! listen for; see `launcher` for why this sends it itself rather than through
//! Tauri.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Manager};

#[cfg(any(target_os = "linux", test))]
mod launcher;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(any(target_os = "windows", test))]
mod overlay_icon;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as platform;
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
mod none;
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
use none as platform;

pub use jatayu_service::shellview::BadgeSources;
#[cfg(test)]
use jatayu_service::shellview::TaskCount;

/// The badge's choice of sources, and what it last put on the icon.
#[derive(Default)]
pub struct Badge {
    sources: Mutex<BadgeSources>,
    /// The number on the icon now, `None` before the first refresh.
    ///
    /// Held for the whole of [`Badge::refresh`], which is what stops two
    /// refreshes -- a scheduled one and a command's -- from interleaving and
    /// leaving the older count up.
    shown: Mutex<Option<u64>>,
    /// Put the number on the icon again even if it has not changed. Set by
    /// the minute's tick, so anything that lost the badge out from under us
    /// gets it back within a minute: a dock that restarted, or a Windows
    /// taskbar button rebuilt when a hidden window is shown again.
    reannounce: AtomicBool,
    /// Set while a [`Badge::schedule_refresh`] is queued and has not started,
    /// so a burst of changes -- a sync touching forty threads -- costs one
    /// recount rather than forty.
    refresh_queued: AtomicBool,
    /// What the system keeps for its badge between refreshes: on Linux the
    /// session bus connection, which has to outlive each signal; nothing
    /// elsewhere.
    native: platform::Native,
}

impl Badge {
    /// Replace what the badge counts, and show the result at once. The one
    /// caller is `commands::set_badge`, which runs this off the async
    /// runtime: it reads the vault.
    pub fn set_sources(&self, app: &AppHandle, sources: BadgeSources) {
        *self.sources.lock().unwrap() = sources;
        self.refresh(app);
    }

    /// Recount for a change the service announced, or a lock, off the
    /// caller's thread -- the event sink runs on the async runtime's
    /// workers -- and absorbed by a recount already queued.
    ///
    /// Nothing at all with no source chosen: the badge was cleared when the
    /// last one was switched off, and a lock has nothing to take off it.
    pub fn schedule_refresh(&self, app: &AppHandle) {
        if !self.sources.lock().unwrap().any() {
            return;
        }
        if self.refresh_queued.swap(true, Ordering::AcqRel) {
            return;
        }
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let badge = app.state::<Badge>();
            // Cleared before counting, so a change that lands mid-count
            // queues another rather than being lost.
            badge.refresh_queued.store(false, Ordering::Release);
            badge.refresh(&app);
        });
    }

    /// The minute's tick: recount, and put the number back on the icon even
    /// if it has not changed. See [`Badge::reannounce`].
    pub fn tick(&self, app: &AppHandle) {
        if !self.sources.lock().unwrap().any() {
            return;
        }
        self.reannounce.store(true, Ordering::Release);
        self.schedule_refresh(app);
    }

    fn refresh(&self, app: &AppHandle) {
        let mut shown = self.shown.lock().unwrap();
        let sources = *self.sources.lock().unwrap();
        // A vault that does not answer leaves the badge as it was: a number
        // that vanished for a network hiccup and came back is worse than one
        // a few seconds stale.
        let n = match app.try_state::<crate::state::AppState>() {
            Some(state) => match count(&state, sources) {
                Some(n) => n,
                None => return,
            },
            None => 0,
        };
        let again = self.reannounce.swap(false, Ordering::AcqRel);
        if *shown == Some(n) && !again {
            return;
        }
        self.apply(app, n);
        *shown = Some(n);
    }

    /// Put `count` on the icon, or take the badge off for zero.
    ///
    /// A failure is logged and otherwise ignored: the badge is a convenience,
    /// and nothing about the vault depends on it.
    fn apply(&self, app: &AppHandle, count: u64) {
        platform::apply(&self.native, app, count);
    }
}

/// What the badge should say: `sources` added up, or 0 -- no badge -- with
/// nothing chosen, no vault open, the vault locked, or a vault that did not
/// answer. Counted where the vault is (`jatayu_service::shellview`, the
/// `badge_count` command), so a window on a vault on another computer shows
/// the same number a local one does.
///
/// Waits for the answer, which is why this is called from a blocking thread;
/// and keeps the last number if the vault was slow, rather than flashing the
/// badge off for a network hiccup -- see [`Badge::refresh`].
fn count(state: &crate::state::AppState, sources: BadgeSources) -> Option<u64> {
    if !sources.any() {
        return Some(0);
    }
    let args = serde_json::json!({ "sources": sources });
    let value =
        crate::remote::call_blocking(state.session().as_session(), "badge_count", args, WAIT)?;
    serde_json::from_value(value).ok()
}

/// How long a recount waits for the vault's answer.
const WAIT: std::time::Duration = std::time::Duration::from_secs(5);

#[cfg(test)]
mod tests {
    use super::*;

    // ---- the choice, as Settings sends it ----------------------------------

    #[test]
    fn nothing_chosen_is_the_default_and_counts_nothing() {
        let sources: BadgeSources = serde_json::from_str("{}").unwrap();
        assert_eq!(sources, BadgeSources::default());
        assert!(!sources.any());
    }

    #[test]
    fn the_interfaces_shape_parses() {
        let sources: BadgeSources =
            serde_json::from_str(r#"{"tasks":"due","mail":true,"assistant":false}"#).unwrap();
        assert_eq!(sources, BadgeSources { tasks: TaskCount::Due, mail: true, assistant: false });
        assert!(sources.any());
    }
}
