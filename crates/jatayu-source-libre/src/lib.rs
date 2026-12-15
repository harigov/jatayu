//! FreeStyle Libre, as a Jatayu source.
//!
//! Two ways in, both writing blood glucose:
//!
//! - [`linkup`]: LibreLinkUp, the follower app's API, signed in to once and
//!   fetched on a timer ([`jatayu_sources::Fetch`]).
//! - [`libreview`]: LibreView's "Download glucose data" CSV, which reaches
//!   back further than LibreLinkUp's twelve hours, chosen by hand
//!   ([`jatayu_sources::Import`]).
//!
//! Both end as readings with the seconds dropped, so a reading seen by both
//! is one reading. The network is reached only through the
//! [`jatayu_sources::Net`] a call is handed.
#![forbid(unsafe_code)]

pub mod libreview;
pub mod linkup;
mod read;

pub use read::DEVICE;
