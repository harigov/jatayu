//! A phone's windows: no panel, no tray, and its own badge.

use jatayu_core::meeting::brief::MeetingBrief;
use jatayu_service::events::{Kind, MeetingOffer, Notification, Reach, Ring};
use tauri::Manager;

use super::{RING_EVENT, WindowSink, badge_counts};

impl WindowSink {
    /// A phone has no panel. But a notice for the person, raised while the
    /// app is behind on a vault this phone keeps, is posted here: the page
    /// that would post it may not be running (a background pass). It is
    /// still sent to the page, which shows it in its own list.
    pub(super) fn offer_to_panel(&self, notification: &Notification) -> bool {
        let local = self.app.state::<crate::state::AppState>().local_service().is_some();
        if local
            && matches!(notification.reach, Reach::User)
            && !crate::phone::background::in_front()
        {
            let app = self.app.clone();
            let notice = notification.clone();
            tauri::async_runtime::spawn(async move {
                let body = notice.body.clone().unwrap_or_default();
                crate::notice::post_from_shell(
                    &app,
                    notice.key.as_deref(),
                    &notice.title,
                    &body,
                    notice.private,
                    notice.opens.as_deref(),
                    notice.at,
                )
                .await;
            });
        }
        false
    }

    /// A phone has no tray, and its badge is its own (`phone::badge`).
    pub(super) fn refresh_furniture(&self, kind: Kind) {
        if badge_counts(kind) {
            crate::phone::badge::schedule_refresh(&self.app);
        }
    }

    /// A locked vault counts nothing, an unlocked one its own number.
    pub(super) fn furniture_lock_state(&self, locked: bool) {
        // What was written out to be shared is in the clear.
        if locked {
            crate::handoff::sweep(std::time::Duration::ZERO);
        }
        crate::phone::badge::schedule_refresh(&self.app);
    }

    /// A phone has one window.
    pub(super) fn on_ring(&self, ring: Ring) {
        self.emit(RING_EVENT, ring);
    }

    /// A phone is never offered to take notes: it records nothing. See
    /// `offers`.
    pub(super) fn on_meeting_offer(&self, _offer: MeetingOffer) {}

    pub(super) fn on_meeting_brief(&self, _brief: MeetingBrief) {}
}
