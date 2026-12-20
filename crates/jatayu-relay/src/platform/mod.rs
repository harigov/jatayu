//! The push services the relay passes notifications on to.
//!
//! Apple's is in `apple`: platform `ios` for alert pushes and `ios-voip` for
//! calls through PushKit. Google's FCM for Android is platform `android`, in `google`. To add
//! another: implement [`Platform`] in a file of its own here, and make it in
//! [`crate::config`] when its settings are there. Passes, limits, routes and
//! the protocol stay as they are.

pub mod apple;
pub mod google;

use std::future::Future;
use std::pin::Pin;

use serde::Deserialize;

use crate::pass::Address;

pub type Later<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// How much a notification may interrupt.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Urgency {
    /// No sound, and the screen stays dark.
    Quiet,
    #[default]
    Normal,
    /// Calls, and questions that cannot wait: through a Focus, where the
    /// person lets it.
    Urgent,
}

/// One notification, as a platform is given it.
#[derive(Debug, Clone)]
pub struct Push {
    /// The notification, sealed for the phone: base64url.
    pub sealed: String,
    pub urgency: Urgency,
    /// A newer notification with the same one replaces the older.
    pub collapse: Option<String>,
    /// How long to keep trying a phone that is off, in seconds.
    pub ttl: u32,
}

/// How a push went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The push service took it, which is not yet the phone having it.
    Sent,
    /// The app is no longer on that phone.
    Gone,
    /// The push service is not answering, or is busy: worth another try.
    Down(String),
    /// It will not take this, now or later: the relay's own setup, usually.
    Refused(String),
}

pub trait Platform: Send + Sync {
    /// What the protocol calls it, and what is sealed into its passes.
    fn name(&self) -> &'static str;

    /// `token` as this platform writes them, or `None` if it is not one.
    fn token(&self, token: &str) -> Option<String>;

    fn send<'a>(&'a self, to: &'a Address, push: &'a Push) -> Later<'a, Outcome>;

    /// Ask the push service whether it accepts the relay's key, without
    /// reaching any phone. [`Outcome::Sent`] is yes.
    fn check(&self) -> Later<'_, Outcome>;
}
