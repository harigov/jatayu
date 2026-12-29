//! Saying, on every device of a person's, that something about who can reach
//! their data changed by a way that is not the computer in front of them: the
//! password reset from a browser, or where data is sent changed from a phone
//! or a browser of a server holding several people.

use std::sync::Arc;

use jatayu_core::notice::{Channel, Urgency};

use crate::ctx::Ctx;
use crate::events::{Level, Notification};
use crate::notices::{channels, sink};
use crate::service::Service;

/// The password was reset from a browser with the recovery code.
pub fn say_password_reset(service: &Arc<Service>) {
    tell_every_device(
        service,
        "security:password",
        "Your password was changed from a browser with your recovery code.",
        "If this wasn’t you, change your password and your recovery code.",
    );
}

/// After a change to where data or a key goes: said when `ctx` had to
/// step up to make it (see [`Ctx::stepped_up`]), and not otherwise.
pub(crate) fn say_destination_changed(service: &Arc<Service>, ctx: &Ctx) {
    if ctx.stepped_up() {
        tell_every_device(
            service,
            "security:destination",
            "Where your data is sent was changed from a phone or browser.",
            "A model, backup, account or connection was pointed somewhere else, or given a \
             key. If this wasn’t you, change your password.",
        );
    }
}

/// The desktop, and every phone and browser with notifications on. On a
/// task of its own: the change is made, and a push service that is slow
/// to answer holds nothing up.
fn tell_every_device(
    service: &Arc<Service>,
    key: &'static str,
    title: &'static str,
    body: &'static str,
) {
    let service = service.clone();
    tokio::spawn(async move {
        let notification = Notification::new(Level::Warning, title)
            .nothing_failed()
            .body(body)
            .for_user()
            .key(key)
            .opens("/?settings=security".to_string());
        let mut notice = sink::notice_of(&notification, service.now());
        notice.urgency = Urgency::High;
        // Recorded as having gone to the phones before the desktop's is
        // raised, so the two are one notice and it is pushed once.
        let took = Box::pin(channels::push_once(&service, &notice, false, Vec::new())).await;
        if took.is_ok_and(|n| n > 0) {
            service.notice_delivered(notice, &[Channel::Push]);
        }
        service.events().notify(notification);
    });
}
