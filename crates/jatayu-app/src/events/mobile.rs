//! A phone's windows: no panel, no tray, and its own badge.

use jatayu_core::meeting::brief::MeetingBrief;
use jatayu_service::events::{Kind, MeetingOffer, Notification};

use super::{WindowSink, badge_counts};

impl WindowSink {
    pub(super) fn offer_to_panel(&self, _notification: &Notification) -> bool {
        false
    }

    /// A phone has no tray, and its badge is its own (`phone::badge`).
    pub(super) fn refresh_furniture(&self, kind: Kind) {
        if badge_counts(kind) {
            crate::phone::badge::schedule_refresh(&self.app);
        }
    }

    /// A locked vault counts nothing, an unlocked one its own number.
    pub(super) fn furniture_lock_state(&self, _locked: bool) {
        crate::phone::badge::schedule_refresh(&self.app);
    }

    /// A phone is never offered to take notes: it records nothing. See
    /// `offers`.
    pub(super) fn on_meeting_offer(&self, _offer: MeetingOffer) {}

    pub(super) fn on_meeting_brief(&self, _brief: MeetingBrief) {}
}
