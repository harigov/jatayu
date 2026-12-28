//! The event sink the router wraps around the service's own, so every
//! desktop notification passes through it.
//!
//! Inline and synchronous by design: a notification is recorded in memory
//! and handed to the inner sink at once, unchanged, exactly as before --
//! tests read the inner sink straight after the call that notified, and a
//! mail notice goes out mid-sync with its thread's change just before it.
//! Anything the person asked for besides (a standing request, being away) is
//! queued for the router's own loop, which never holds a caller up.
//!
//! The router's own desktop deliveries (key `notice:{id}`) pass through here
//! too, on their way out: they are a notice already in the log, so they are
//! handed on and not recorded a second time.

use std::sync::Arc;

use jatayu_core::notice::{Channel, Notice, Urgency, address_for_key, source_for_key, with_from};

use super::Shared;
use crate::events::{EventSink, Level, MeetingOffer, Notification, Reach};

/// The key prefix of the router's own desktop notifications.
pub(crate) const OWN_KEY_PREFIX: &str = "notice:";

/// The service's event sink, as the router wraps it.
pub(crate) struct NoticeSink {
    inner: Arc<dyn EventSink>,
    shared: Arc<Shared>,
}

impl NoticeSink {
    pub(crate) fn new(inner: Arc<dyn EventSink>, shared: Arc<Shared>) -> Self {
        Self { inner, shared }
    }
}

impl NoticeSink {
    /// Whether the person switched `app` off.
    fn off(&self, app: &str) -> bool {
        super::lock(&self.shared.apps_off).iter().any(|off| off == app)
    }
}

impl EventSink for NoticeSink {
    fn notify(&self, mut notification: Notification) {
        // About an app the person switched off: not shown, and not kept in
        // the log either, which "what needs me?" reads back.
        if switched_off(&notification, &super::lock(&self.shared.apps_off)) {
            return;
        }
        // The notice a tap came from, for the page to say why it opened.
        let mut from = None;
        if !is_own(&notification) {
            let now = self.shared.now();
            let mut notice = notice_of(&notification, now);
            let channels = legacy_channels(&notification);
            for channel in &channels {
                notice.delivered(*channel, true, "", now);
            }
            // The id kept, which may be a twin's this was merged into.
            from = Some(self.shared.record_notification(notice, &channels));
        }
        // Said once here, where the domain is still known: whoever shows it
        // has only the key to go by, which does not always say.
        if notification.opens.is_none() {
            let domain = notification.domain.map(|d| d.as_str());
            notification.opens = address_for_key(notification.key.as_deref(), domain);
        }
        if let Some(id) = from {
            notification.opens = notification.opens.map(|address| with_from(&address, id));
        }
        notification.private = notification.body.is_some()
            && !super::channels::may_show_words(notification.domain.map(|d| d.as_str()));
        self.inner.notify(notification);
    }

    fn changed(&self, change: crate::events::Change) {
        self.inner.changed(change);
    }

    fn lock_state(&self, locked: bool) {
        if locked {
            self.shared.forget();
        } else {
            // Whatever was looked at while it was locked, the saved log is
            // read again now, before anything is written over it.
            self.shared.unlocked();
        }
        self.inner.lock_state(locked);
    }

    fn recorders(&self) -> usize {
        self.inner.recorders()
    }

    fn meeting_offer(&self, offer: MeetingOffer) {
        // Meeting notes live in the Notes app: none offered while it is off.
        if !self.off("notes") {
            self.inner.meeting_offer(offer);
        }
    }

    fn meeting_brief(&self, brief: jatayu_core::meeting::brief::MeetingBrief) {
        // A brief before a meeting is the calendar's.
        if !self.off("calendar") {
            self.inner.meeting_brief(brief);
        }
    }

    fn ring(&self, ring: crate::events::Ring) {
        self.inner.ring(ring);
    }

    fn notice_router(&self) -> Option<usize> {
        Some(self.shared.address())
    }
}

/// Whether `notification` is about an app in `apps_off` -- see
/// [`jatayu_core::notice::app_for_key`]. One the router raised itself is
/// judged when it is recorded, not again here.
pub(crate) fn switched_off(notification: &Notification, apps_off: &[String]) -> bool {
    if apps_off.is_empty() || is_own(notification) {
        return false;
    }
    let domain = notification.domain.map(|scope| scope.as_str());
    jatayu_core::notice::app_for_key(notification.key.as_deref(), domain)
        .is_some_and(|app| apps_off.iter().any(|off| off == app))
}

/// Whether `notification` is one the router raised itself for a notice it
/// already holds.
pub(crate) fn is_own(notification: &Notification) -> bool {
    notification.key.as_deref().is_some_and(|key| key.starts_with(OWN_KEY_PREFIX))
}

/// Where today's path sends a notification: the desktop (and the panel,
/// for one with a card the panel may take).
pub(crate) fn legacy_channels(notification: &Notification) -> Vec<Channel> {
    if notification.card.is_some() {
        vec![Channel::Desktop, Channel::Panel]
    } else {
        vec![Channel::Desktop]
    }
}

/// The notice a desktop notification is, for the log: its source read from
/// its key (see [`source_for_key`]), its title and body as they were, its
/// key kept so a newer one replaces it, its domain kept so a reader without
/// that scope is never shown it.
pub(crate) fn notice_of(notification: &Notification, now: jiff::Timestamp) -> Notice {
    let domain = notification.domain.map(|scope| scope.as_str());
    let source = if matches!(notification.reach, Reach::App) {
        "app"
    } else {
        source_for_key(notification.key.as_deref(), domain)
    };
    let urgency = match notification.level {
        Level::Error => Urgency::High,
        _ => jatayu_core::notice::source(source).map(|s| s.urgency).unwrap_or_default(),
    };
    let text = notification.body.clone().unwrap_or_else(|| notification.title.clone());
    let mut notice = Notice::new(source, notification.title.clone(), text, urgency, now)
        .with_domain(Some(domain.unwrap_or("all")));
    if let Some(key) = &notification.key {
        notice = notice.with_key(key.clone());
    }
    if let Some(opens) = &notification.opens {
        notice = notice.with_opens(opens.clone());
    }
    notice.job = notification.job;
    notice.run = notification.run;
    notice.failed = tells_of_a_failure(notification);
    notice
}

/// Whether it says something went wrong. A warning does, all but the two that
/// are one for their weight: a deadline that cannot move, and word of a
/// setting that decides who can get in.
fn tells_of_a_failure(notification: &Notification) -> bool {
    let key = notification.key.as_deref().unwrap_or_default();
    match notification.level {
        Level::Error => true,
        Level::Warning => !key.starts_with("deadline:") && !key.starts_with("security:"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notification_about_an_app_switched_off_is_held_back_and_the_rest_are_not() {
        let off = vec!["mail".to_string(), "health".to_string()];
        let mail = Notification::new(Level::Info, "New mail").key("mail-new:1");
        let dose = Notification::new(Level::Info, "Time for a dose").key("dose:1");
        let event = Notification::new(Level::Info, "Lunch in 10 minutes").key("event-soon:1");
        let job = Notification::new(Level::Info, "Research done").key("job:1");
        assert!(switched_off(&mail, &off));
        assert!(switched_off(&dose, &off));
        assert!(!switched_off(&event, &off), "the calendar is on");
        assert!(!switched_off(&job, &off), "about no one app");
        assert!(!switched_off(&mail, &[]), "nothing switched off");
        let own = Notification::new(Level::Info, "New mail").key(format!("{OWN_KEY_PREFIX}1"));
        assert!(!switched_off(&own, &off), "the router's own are judged when recorded");
    }
}
