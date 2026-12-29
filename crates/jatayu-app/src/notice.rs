//! A desktop notification, with buttons when it is an offer to take notes.
//!
//! Every notification this application raises goes through here, because
//! `tauri-plugin-notification` cannot deliver one on Linux: its `show` spawns
//! a task on the tokio runtime and calls `notify_rust`'s blocking `show` from
//! inside it, which is `zbus::block_on`, and with zbus's `tokio` feature on
//! (`ashpd` switches it on, and features are per build, not per crate) that
//! panics with "Cannot start a runtime from within a runtime". Tokio catches
//! the panic, the plugin reports success, and nothing arrives. So
//! `notify.svelte.ts` still decides *whether* something leaves the window, and
//! [`post_notification`] is how it goes.
//!
//! An offer that only ever shows inside the window is no offer to somebody
//! who is in another application -- which, for a call starting, is exactly
//! where they are. The service used to send a plain `Notification` beside
//! the offer; the interface's `notify.svelte.ts` turned that into an
//! operating-system banner when the window was out of sight, and a banner
//! with no buttons can only say "a meeting is starting", never ask the
//! question. This module is the shell raising the notification itself, so
//! it can carry "Take notes" and "Not now" and hear which was pressed. See
//! [`crate::offers`] for what is said and when.
//!
//! # A click, and buttons
//!
//! The XDG notification service reports a button press and a click as signals
//! on the session bus, which a process can simply listen for. Windows reports a
//! click to a callback on the toast, which `tauri-plugin-notification` does not
//! surface, so `windows` posts it itself and falls back to the plugin. Both
//! hand the click to [`clicked`], which opens what the notification is about.
//! On a Mac this is the plugin's plain title-and-body notification: a click
//! brings the application forward and says nothing of which one it was.
//!
//! Buttons are Linux-only. Elsewhere the in-window banner
//! (`MeetingOfferBanner.svelte`) has them, and so does the tray's "Take notes
//! for ..." item; the notification is the reminder, not the only way to answer.
//!
//! # Why one worker, not a task per call
//!
//! A notification raised and then withdrawn a moment later -- the call ended
//! before anyone looked -- must arrive at the daemon in that order. Two
//! tasks spawned one after the other on a multi-threaded runtime make no
//! such promise, and a withdrawal that overtakes its own notification
//! leaves the notification up for good. So on Linux every call is a
//! message to one worker, which owns the connection, runs them in the order
//! they were sent, and is also the one place the daemon's `ActionInvoked`
//! and `NotificationClosed` signals are read.

use std::sync::atomic::{AtomicU64, Ordering};

use jatayu_service::error::{CommandError, CommandResult, codes};
use tauri::AppHandle;

/// A plain notification the interface has decided should leave the window.
///
/// `key` is the notification's identity, so a condition that recurs replaces
/// its own banner. One with no identity gets one of its own, because the same
/// map is what stops two notifications being taken for the same one.
///
/// `url` is where a tap or a click on the notification goes: `/?notice=<id>`;
/// without one, a click on a desktop only raises the window. `private`, that its body is not for a lock screen its person wants careful.
///
/// `at` is the moment a timed reminder was set for, by which a phone knows the
/// ones it shows by itself.
///
/// Answers once the desktop has, and with an error if it would not take it --
/// a session with no notification service is an ordinary one -- because
/// `notify.svelte.ts` puts up a toast instead, and that is the difference
/// between the message being late and being lost.
#[tauri::command]
pub async fn post_notification(
    app: AppHandle,
    title: String,
    body: Option<String>,
    key: Option<String>,
    url: Option<String>,
    private: Option<bool>,
    at: Option<jiff::Timestamp>,
) -> CommandResult<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let key = key.unwrap_or_else(|| format!("plain:{}", NEXT.fetch_add(1, Ordering::Relaxed)));
    let body = body.unwrap_or_default();
    let private = private.unwrap_or_default();
    if deliver(&app, &key, &title, &body, url.as_deref(), private, at).await {
        Ok(())
    } else {
        Err(CommandError::new(codes::UNSUPPORTED, "the desktop didn’t take the notification"))
    }
}

/// [`show`] with no buttons, answering whether the desktop took it. On a
/// phone it is the system's own notification centre. `url` is where a tap or a
/// click on it goes in the app.
async fn deliver(
    app: &AppHandle,
    key: &str,
    summary: &str,
    body: &str,
    url: Option<&str>,
    private: bool,
    at: Option<jiff::Timestamp>,
) -> bool {
    // This phone is showing that reminder by itself.
    #[cfg(mobile)]
    if crate::phone::notify_shell::holds(app, key, at)
        && crate::phone::notify_shell::may_post(app).await
    {
        return true;
    }
    #[cfg(desktop)]
    let _ = at;
    platform::deliver(app, key, summary, body, url, private).await
}

/// A notice raised while the app is behind, on a vault this phone keeps:
/// posted by the shell, since the page's script may not be running to do it
/// (`docs/plans/phone-own-vault.md`). The same identity as the page would
/// give it, so a page that does post it too replaces this one. `opens` is
/// where a tap goes, when the notice says.
#[cfg(mobile)]
pub(crate) async fn post_from_shell(
    app: &AppHandle,
    key: Option<&str>,
    title: &str,
    body: &str,
    private: bool,
    opens: Option<&str>,
    at: Option<jiff::Timestamp>,
) -> bool {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let key = key
        .map(str::to_owned)
        .unwrap_or_else(|| format!("shell:{}", NEXT.fetch_add(1, Ordering::Relaxed)));
    let url = crate::phone::notify::tap_address(opens, &key);
    deliver(app, &key, title, body, Some(&url), private, at).await
}

/// Its other half is `onNotificationOpened` in `ui/src/lib/api.ts`.
#[cfg(desktop)]
const OPENED_EVENT: &str = "jatayu://notification-opened";

/// A notification was clicked: bring a window forward and, when the notice
/// said where it goes, have the page go there -- the window of the app the
/// address names, if it is open, else the main one. `token` is the desktop's
/// proof of the click, which is what lets a window take focus on Wayland.
#[cfg(desktop)]
pub(crate) fn clicked(app: &AppHandle, address: Option<&str>, token: Option<String>) {
    use tauri::Emitter;

    let section = address.and_then(jatayu_core::notice::app_of_address);
    let label = crate::windows::window_for(app, section);
    crate::windows::front::bring(app, &label, token);
    if let Some(address) = address
        && let Err(e) = app.emit_to(label.as_str(), OPENED_EVENT, address)
    {
        tracing::debug!(error = %e, "a notification’s subject could not be opened");
    }
}

#[cfg(desktop)]
/// Show (or replace) the notification for offer `key`. `actions` are
/// `(action key, label)` pairs; a press comes back through
/// [`crate::offers::on_notice_action`].
///
/// Returns at once: the notification is raised on a worker. Failures --
/// no notification daemon, a refused call -- are logged and otherwise
/// silent, because the offer is also in the window and the tray, and a
/// desktop with no daemon has nowhere to put this at all.
pub fn show(app: &AppHandle, key: &str, summary: &str, body: &str, actions: &[(&str, &str)]) {
    platform::show(app, key, summary, body, actions);
}

#[cfg(desktop)]
/// [`show`] for something that has to be noticed -- a timer that has run out
/// -- rather than something that may be: on Linux the notification is
/// critical, so it stays up until it is dismissed and is shown through Do Not
/// Disturb, and it asks the shell to play the alarm sound (see
/// `freedesktop::Alert`).
///
/// No buttons: the press that matters is dismissing it. Elsewhere this is
/// the plain notification [`show`] raises, which the platform decides the
/// manners of.
pub fn alarm(app: &AppHandle, key: &str, summary: &str, body: &str) {
    platform::alarm(app, key, summary, body);
}

#[cfg(desktop)]
/// Take the notification for `key` down, if it is up. A no-op off Linux,
/// where the plain notification this module raises cannot be recalled.
pub fn withdraw(app: &AppHandle, key: &str) {
    platform::withdraw(app, key);
}

/// The system's side: Linux posts to the session bus itself, Windows posts its
/// own toast so that a click is heard, a Mac goes through the plugin, and a
/// phone through its own plugin. What only the freedesktop service has -- how
/// loudly to ask, the markup it reads -- is in `freedesktop`, which `linux`
/// uses and which is tested everywhere. Which desktop file launched Jatayu is
/// there too, for the portals and the badge as well.
#[cfg(any(target_os = "linux", test))]
pub(crate) mod freedesktop;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(mobile)]
mod phone;
#[cfg(mobile)]
use phone as platform;
#[cfg(all(desktop, not(target_os = "linux")))]
mod plugin;
#[cfg(all(desktop, not(any(target_os = "linux", target_os = "windows"))))]
use plugin as platform;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as platform;

#[cfg(test)]
mod tests {
    /// Posting to the phone's notification centre is this file's and the
    /// phone's: it must pass the switch and the permission first.
    #[test]
    fn nothing_else_posts_to_the_phones_notification_centre() {
        fn walk(dir: &std::path::Path, offenders: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, offenders);
                } else if path.extension().is_some_and(|e| e == "rs")
                    && path.file_name().is_some_and(|n| n != "notice.rs")
                    && !path.ends_with("notice/phone.rs")
                    && std::fs::read_to_string(&path).unwrap().contains(".post_notification(")
                {
                    offenders.push(path.display().to_string());
                }
            }
        }
        let mut offenders = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut offenders);
        assert_eq!(offenders, Vec::<String>::new(), "use `notice::show`");
    }

    /// Nothing but this file may ask the plugin to post: on Linux that reports
    /// success and delivers nothing, and the only sign of it is a panic line in
    /// the log, which is how every notification went missing for two weeks
    /// without a test noticing. See the module docs.
    #[test]
    fn nothing_else_posts_through_the_plugin() {
        fn walk(dir: &std::path::Path, offenders: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, offenders);
                } else if path.extension().is_some_and(|e| e == "rs")
                    && path.file_name().is_some_and(|n| n != "notice.rs")
                    && !path.ends_with("notice/plugin.rs")
                    && std::fs::read_to_string(&path).unwrap().contains(".notification()")
                {
                    offenders.push(path.display().to_string());
                }
            }
        }
        let mut offenders = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut offenders);
        assert_eq!(offenders, Vec::<String>::new(), "use `notice::show`");
    }
}
