//! Where the service's remarks go in a desktop window.
//!
//! Three events, one per thing the service has to say. The interface listens
//! for all three; see `ui/src/lib/api.ts`.
//!
//! # Why this only emits
//!
//! Whether a notification should become a banner in the operating system or a
//! toast inside the window depends on whether the window is in front of the
//! user, on whether the notification carries a button, and on whether
//! permission was ever granted -- and the interface is the only side that knows
//! the first two. Answering that question in two places would mean answering it
//! differently within a release. So the shell states the *facts* and
//! `ui/src/lib/notify.svelte.ts` decides where they go, handing what should
//! leave the window back to [`crate::notice::post_notification`]. This side
//! never decides for itself -- with the two exceptions below.
//!
//! # The fourth event
//!
//! A meeting offer is not a fact this window merely states, unlike the
//! three above, and it does not go to the interface alone. It is handed to
//! [`crate::offers`], which owns every offer to take notes: this one, from
//! the calendar, and the ones [`crate::micwatch`] raises when another
//! application takes the microphone. For an automatic ("Always") offer that
//! is also where the shell decides to start capturing, before the interface
//! ever hears about it. For any other it is where the banner's event, the
//! tray's item and a desktop notification all come from -- the
//! notification raised by the shell itself ([`crate::notice`]) rather than
//! routed through `notify.svelte.ts`, because it carries buttons, and
//! whether to raise one at all is decided there from whether the window is
//! already in front. The service therefore sends no `Notification` beside
//! an offer. See [`crate::offers::on_calendar_offer`].
//!
//! # Notifications the panel answers
//!
//! The other exception is a notification that carries what it is about,
//! structured (`Notification::card`): one new message, or a meeting's notes
//! with the action items found in them. Those are offered to the panel first
//! -- [`crate::mailcard`], [`crate::notescard`] -- which shows them as cards
//! that can be answered where they are: a reply typed and sent, an
//! invitation accepted, an action item taken. A notification the panel takes
//! is not emitted here, so it does not become a banner as well; one it does
//! not (the person routed that kind to the desktop's notifications in
//! Settings → Notifications → Devices) goes to the interface as any other does. The mail card
//! hands its notification back to the window after all when the window
//! turns out to be in front, where a toast in it is the right answer.
//!
//! Both cards also give way to the desktop's Do Not Disturb
//! ([`desktop::desktop_quiet`]): a card floats over every window, a full-screen one
//! or a shared screen included, where the notification it stands in for
//! would have waited quietly in the desktop's list. So while the desktop is
//! holding notifications back, the notification goes on to the interface
//! as it would without the panel, and the desktop holds it. And a card that
//! goes by itself before the person did anything with it hands its
//! notification on then, so that what it announced is still in the list
//! when they come back to the computer.

use jatayu_service::events::{Change, EventSink, Kind, MeetingOffer, Notification};
use tauri::{AppHandle, Emitter};

// What differs between the desktop shell and the phone's, picked once. Each
// shell's file gives `WindowSink` the same hooks, called from its `EventSink`:
//
// * `offer_to_panel`, whether a notification was taken by the panel, a
//   desktop's cards over other windows (a phone has none, so what would be a
//   card there is a notification);
// * `refresh_furniture`, what a change means for the tray and the icon's
//   badge;
// * `furniture_lock_state`, what the vault locking or unlocking means for
//   them, and for what else a lock must take away;
// * `on_ring`, which window a call rings in;
// * `on_meeting_offer` and `on_meeting_brief`, the meetings the calendar
//   offers to take notes of and briefs for: a phone records nothing, so it is
//   never offered one. See `offers`.
#[cfg(desktop)]
mod desktop;
#[cfg(mobile)]
mod mobile;

#[cfg(desktop)]
pub(crate) use desktop::desktop_quiet;

/// A notification the interface should route. Its other half is
/// `onShellNotification` in `ui/src/lib/api.ts`.
pub const NOTIFY_EVENT: &str = "jatayu://notify";

/// A write that landed, so other windows can reload the list it was in.
pub const CHANGED_EVENT: &str = "jatayu://changed";

/// The vault locked or unlocked.
pub const LOCK_EVENT: &str = "jatayu://lock-state";

/// A call ringing the person's phone, or no longer ringing -- see
/// `jatayu_service::push::calls`. The window shows an Answer / Decline card.
pub const RING_EVENT: &str = "jatayu://ring";

/// How the stream to the computer holding the vault stands: `"up"`, `"down"`,
/// or `"missed"` -- back, with things said while it was away. Emitted by
/// `crate::remote` and heard as `onStream` in `ui/src/lib/api.ts`.
pub const STREAM_EVENT: &str = "jatayu://stream";

pub struct WindowSink {
    app: AppHandle,
}

impl WindowSink {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }

    /// Failing to emit is not worth failing whatever produced the event: the
    /// window may simply have gone during a background pass, and a calendar
    /// sync that returned its report should not turn into an error because the
    /// remark about it could not be delivered.
    fn emit<T: serde::Serialize + Clone>(&self, name: &str, payload: T) {
        if let Err(e) = self.app.emit(name, payload) {
            tracing::debug!(error = %e, event = name, "an event could not reach the interface");
        }
    }
}

impl EventSink for WindowSink {
    fn notify(&self, notification: Notification) {
        if self.offer_to_panel(&notification) {
            return;
        }
        self.emit(NOTIFY_EVENT, notification);
    }

    fn changed(&self, change: Change) {
        let kind = change.kind;
        self.emit(CHANGED_EVENT, change);
        // The rest is the tray and the icon's badge.
        self.refresh_furniture(kind);
    }

    fn lock_state(&self, locked: bool) {
        self.emit(LOCK_EVENT, locked);
        self.furniture_lock_state(locked);
    }

    fn ring(&self, ring: jatayu_service::events::Ring) {
        self.on_ring(ring);
    }

    fn meeting_offer(&self, offer: MeetingOffer) {
        self.on_meeting_offer(offer);
    }

    /// A phone never records a meeting by itself.
    fn recorders(&self) -> usize {
        usize::from(cfg!(desktop))
    }

    fn meeting_brief(&self, brief: jatayu_core::meeting::brief::MeetingBrief) {
        self.on_meeting_brief(brief);
    }
}

/// A change to something the icon's badge can count: a task done or added, a
/// project (and its tasks) deleted, a thread read or archived, an account's
/// mail switched off, a run or a proposal arriving or being looked at. See
/// `badge.rs` (and `phone::badge` on a phone).
fn badge_counts(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Task
            | Kind::Project
            | Kind::Thread
            | Kind::Mailbox
            | Kind::Account
            | Kind::RoutineRun
            | Kind::Proposal
    )
}
