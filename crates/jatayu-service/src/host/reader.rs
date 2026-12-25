//! Opening somebody else's page in a real browser nobody sees, to read it.
//!
//! What a site shows a browser and refuses a plain request
//! ([`crate::webpage::attempt`]) is read by opening it in one. A computer has
//! the Chrome already on it ([`crate::browser::reader`]); a phone has only
//! its own web view, which its shell hands in here as a [`PageReader`], the
//! way it hands in what draws a page ([`super::pages`]).
//!
//! What is the same everywhere is done by the caller, once: the address is
//! checked, the page can reach only the open internet (every connection goes
//! through [`crate::browser::proxy`]), and what comes back is cut to size.

use std::net::SocketAddr;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use futures::future::BoxFuture;

use crate::error::CommandResult;

/// A page to open and read.
#[derive(Debug, Clone)]
pub struct Opening {
    /// `http` or `https`, already checked not to name a private address.
    pub url: String,
    /// The one way out: an HTTP CONNECT proxy on this device that refuses
    /// every private address. A reader that cannot send all of a page's
    /// traffic through it must refuse rather than go round it.
    pub proxy: SocketAddr,
    /// A JavaScript expression, asked of the page again and again once it has
    /// started to load. It answers an empty string until the page is worth
    /// reading, and then what was read, as one string.
    pub ready: String,
    /// The same, for the last time of asking: it never answers empty for a
    /// page that has a document at all.
    pub last: String,
    /// How long the page has from start to finish.
    pub within: Duration,
}

/// What was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    /// Where the page really was, from the web view itself and never from
    /// the page.
    pub url: String,
    /// What [`Opening::ready`] or [`Opening::last`] answered.
    pub answer: String,
    /// The status the site answered with, where the page cannot say it of
    /// itself: WebKit tells its web view and not the page.
    pub status: Option<u16>,
}

/// What opens a page and reads it on this host. See the module doc.
///
/// An implementation keeps nothing between pages -- no cookies, no storage,
/// nobody signed in -- and says what the web view says it is: it never
/// pretends to be another browser.
pub trait PageReader: Send + Sync + 'static {
    /// For logs: "webkit", "android-webview".
    fn name(&self) -> &'static str;

    /// Whether this device can do it at all.
    fn available(&self) -> bool;

    /// Open the page, wait for it, and read it.
    fn open(&self, page: Opening) -> BoxFuture<'static, CommandResult<Opened>>;
}

static READER: RwLock<Option<Arc<dyn PageReader>>> = RwLock::new(None);

/// Hand in this host's reader. Called once by the host, at start.
pub fn set_reader(reader: Arc<dyn PageReader>) {
    *READER.write().unwrap_or_else(|e| e.into_inner()) = Some(reader);
}

/// This host's reader, if it handed one in: a phone's.
pub fn reader() -> Option<Arc<dyn PageReader>> {
    READER.read().unwrap_or_else(|e| e.into_inner()).clone().filter(|reader| reader.available())
}
