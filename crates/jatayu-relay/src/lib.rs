//! The push relay: the one small server of the project's own.
//!
//! Apple and Google take a notification for an app only from its developer,
//! so a person's computer cannot push to the phone app by itself, and the
//! developers' keys cannot be shipped inside an open-source app. The relay
//! holds those keys and passes notifications on:
//!
//! ```text
//! the person's computer -> relay -> Apple or Google -> their phone
//! ```
//!
//! # Decided here
//!
//! - **It cannot read a notification.** The computer seals each one for the
//!   phone; a push has no field for readable words ([`routes`]), and what
//!   Apple is given to show is one fixed sentence.
//! - **It keeps nothing.** A phone is given a [`pass`]: its own push address,
//!   sealed with the relay's secret. The computer sends the pass back with
//!   every push, so there is no database to run, back up or lose.
//! - **A platform is one implementation of [`platform::Platform`].** Apple's
//!   alert and VoIP pushes and Google's FCM are the three. Nothing outside
//!   `platform/` and `config` knows which exist.
//! - **Nothing about a person is logged**: no address, pass or IP address.
//!
//! The protocol, and how to deploy it, are in `docs/relay.md`.

pub mod config;
pub mod limit;
pub mod pass;
pub mod platform;
pub mod routes;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How long a push service may take over one request.
const PLATFORM_TIMEOUT: Duration = Duration::from_secs(10);

/// Seconds since 1970.
pub(crate) fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// The client every push service is reached with.
pub fn http_client() -> Result<reqwest::Client, String> {
    // An error means one is installed already, which will do.
    let _ = rustls::crypto::ring::default_provider().install_default();
    reqwest::Client::builder()
        .timeout(PLATFORM_TIMEOUT)
        .connect_timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        // Apple asks for connections to be kept, not made for every push.
        .pool_idle_timeout(Duration::from_secs(60 * 60))
        .http2_keep_alive_interval(Duration::from_secs(60))
        .http2_keep_alive_while_idle(true)
        .build()
        .map_err(|e| format!("could not start the HTTP client: {e}"))
}
