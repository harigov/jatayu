//! A desktop's windows: a panel that answers what it can, a tray, the icon's
//! badge, and offers to take notes.

use jatayu_core::meeting::brief::MeetingBrief;
use jatayu_service::events::{Kind, MeetingOffer, NoticeCard, Notification, Ring};
use tauri::{Emitter, Manager};

use super::{RING_EVENT, WindowSink, badge_counts};

/// Whether the desktop is holding notifications back just now -- its Do Not
/// Disturb -- so that nothing should float over what the person is doing.
/// Asked by the panel's mail and notes cards before one goes up; see the
/// module docs' "notifications the panel answers".
///
/// On Linux this is GNOME's switch, read where `desk::linux::settings` reads
/// it: `show-banners` in `org.gnome.desktop.notifications`, off meaning Do Not
/// Disturb is on. Only under GNOME, and only where the key is installed --
/// GSettings ends the process when asked for a schema that is not, see
/// [`crate::gnome`] -- and no otherwise.
///
/// Windows answers for itself. A Mac has no public way to ask whether a Focus
/// is on, so it answers no: there, the person who shares a screen routes mail
/// and notes to the desktop's notifications in Settings → Notifications → Devices.
///
/// Blocking: GSettings waits on the settings daemon, so this is asked from a
/// thread that may wait, never from the service's event sink itself.
pub(crate) fn desktop_quiet() -> bool {
    platform::desktop_quiet()
}

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;
#[cfg(not(any(target_os = "linux", windows)))]
mod none;
#[cfg(not(any(target_os = "linux", windows)))]
use none as platform;

impl WindowSink {
    /// Hand a notification that says what it is about to the panel's owner
    /// for that kind. True if it took it: the notification then goes no
    /// further. See the module docs' "notifications the panel answers".
    /// Never waits -- the owners decide what they can without a window and
    /// do the rest on threads of their own.
    pub(super) fn offer_to_panel(&self, notification: &Notification) -> bool {
        match &notification.card {
            Some(NoticeCard::Mail(_)) => crate::mailcard::offer(&self.app, notification),
            Some(NoticeCard::MeetingNotes(_)) => crate::notescard::offer(&self.app, notification),
            _ => false,
        }
    }

    pub(super) fn refresh_furniture(&self, kind: Kind) {
        // A recording waiting to start by itself looks again.
        if kind == Kind::Recording {
            crate::offers::on_recording_changed();
        }
        // A calendar sync can change what the tray's optional meeting line
        // should say -- a new event landed, one moved, one was cancelled --
        // and nothing else would notice before the next minute's tick. See
        // `tray::Tray::refresh` and `tray::meeting_line`.
        if matches!(kind, Kind::Calendar | Kind::Event)
            && let Some(tray) = self.app.try_state::<crate::tray::Tray>()
        {
            tray.schedule_refresh(&self.app);
        }
        // Anything the icon's badge can count: a task done or added, a
        // project (and its tasks) deleted, a thread read or archived, an
        // account's mail switched off, a run or a proposal arriving or being
        // looked at. See `badge.rs`.
        if badge_counts(kind)
            && let Some(badge) = self.app.try_state::<crate::badge::Badge>()
        {
            badge.schedule_refresh(&self.app);
        }
    }

    pub(super) fn furniture_lock_state(&self, locked: bool) {
        // A conversation from the talk key ends with the lock, and its models
        // are held ready only while the vault is open. See `talk`.
        crate::talk::on_lock_state(&self.app, locked);
        // Locking must take a decrypted meeting title off the tray at once,
        // not on the next tick -- `tray::meeting_line` already answers
        // `None` once `vault.is_unlocked()` is false, so this call is what
        // actually acts on that rather than leaving the old one up to stale
        // for up to a minute. Unlocking is refreshed here too, for the
        // symmetric reason: a vault that just became readable should not
        // wait a minute to say what it is, either.
        if let Some(tray) = self.app.try_state::<crate::tray::Tray>() {
            tray.schedule_refresh(&self.app);
        }
        // The badge, for the same pair of reasons: a locked vault has no
        // count to show (`badge::count` answers 0), and an unlocked one
        // should not wait a minute to show its own.
        if let Some(badge) = self.app.try_state::<crate::badge::Badge>() {
            badge.schedule_refresh(&self.app);
        }
        // Offers to take notes name meetings, so they go with the key too:
        // pending and held-back ones, the tray's item, the notifications.
        // So do the panel's cards that show what the vault holds: a message
        // and its first words, a meeting's notes and its action items, the
        // assistant's questions (which go unanswered).
        // Each owner of a card says for itself: see `panel/owners.rs`.
        if locked {
            for owner in crate::panel::Owner::ALL {
                owner.locked(&self.app);
            }
        }
    }

    /// A call rings in one window; that it has stopped is told to all of
    /// them, since the one it rang in may not be the one now showing it.
    pub(super) fn on_ring(&self, ring: Ring) {
        if !ring.ringing {
            self.emit(RING_EVENT, ring);
            return;
        }
        let label = crate::windows::ring_window(&self.app);
        if let Err(e) = self.app.emit_to(label.as_str(), RING_EVENT, ring) {
            tracing::debug!(error = %e, "a call could not reach the interface");
        }
    }

    pub(super) fn on_meeting_offer(&self, offer: MeetingOffer) {
        crate::offers::on_calendar_offer(&self.app, offer);
    }

    pub(super) fn on_meeting_brief(&self, brief: MeetingBrief) {
        crate::offers::on_meeting_brief(&self.app, brief);
    }
}
