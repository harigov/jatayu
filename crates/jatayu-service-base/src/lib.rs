//! The bottom of the command surface: what every other part of
//! `jatayu-service` stands on.
//!
//! What belongs here: the error a command answers with, who is calling and
//! what they may do, the events raised without being asked, the supervisor of
//! long-lived tasks and the retry schedule, the one HTTP client and its guard
//! against private addresses, running vault work off the async runtime, where
//! decrypted working copies go and when they are deleted, what the host can do
//! at all, and the picture handling several features share.
//! Each depends on `jatayu-core` and on nothing above.
//!
//! What must never be here: `Service`, a command, or anything about one
//! domain (mail, news, meetings, the assistant). A file that needs one of
//! those belongs in `jatayu-service`.
//!
//! `jatayu-service` re-exports all of it under the paths it had there
//! (`jatayu_service::http`, `jatayu_service::error`), so nothing outside
//! names this crate. Its name starts with `jatayu_service` so that the app's
//! log filter, which matches targets by prefix, still keeps its warnings.

mod blocking;
pub mod capabilities;
pub mod ctx;
pub mod decision;
pub mod error;
pub mod events;
pub mod http;
pub mod imaging;
pub mod retry;
pub mod scratch;
pub mod speech;
pub mod supervisor;
pub mod touched;

pub use blocking::blocking;
