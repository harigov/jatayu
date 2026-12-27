//! What the program hosting this service provides.
//!
//! The service runs in four hosts: the desktop app, the phone app, the
//! server (`jatayu serve`, the Docker image) and the command line. Most of
//! what differs between operating systems is a module per system, picked once
//! ("Platforms: the convention" in `docs/plans/architecture-review.md`). What
//! differs between *hosts* -- the Linux desktop and the Linux server are one
//! system and still differ -- is an interface the host hands in once, at
//! start, and these are they:
//!
//! - [`pages`]: drawing an HTML page as a picture and printing one as a PDF.
//!   Headless Chrome on a computer, the phone's own web view on a phone.
//! - [`reader`]: opening somebody else's page in a browser nobody sees, to
//!   read it. A phone's own web view; a computer uses the Chrome on it.
//! - [`network`]: whether what nobody asked for should wait for a network
//!   that isn't metered. A phone's.
//! - [`folders`]: a folder the person picked through the system, as a backup
//!   destination. Android's document tree.
//! - [`Capabilities`]: what this host can do at all.
//!
//! Each is process-wide, like [`crate::infer::enable_parse`], because each is
//! a fact about the program rather than about a vault. Each has a default,
//! which is what the desktop, the server and the command line always did, so
//! only the phone shell sets anything. See `docs/plans/phone-own-vault.md`.

pub mod folders;
pub mod network;
pub mod pages;
pub mod reader;

pub use jatayu_service_base::capabilities::*;
