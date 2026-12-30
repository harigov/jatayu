//! Documents: what reads each format, what writes it, and where the reading
//! is done.
//!
//! What belongs here: a reader or a writer of a file format (`formats`), the
//! reader of a deck of cards (`decks`), the
//! door the assistant's tools make and change files through (`making`), the
//! sealed cache of what was parsed (`cache`) and the parse worker a file is
//! read in (`worker`). Each takes bytes, or a source, and gives back a
//! document or words for why it could not. Each depends on `jatayu-core`,
//! `jatayu-service-base` and `jatayu-service-infer` and on nothing above.
//!
//! What must never be here: `Service`, a command, the documents' index and
//! the task that fills it, or anything that asks a model to read a file
//! (`extract`, in `jatayu-service`). What needs the host -- printing a PDF
//! takes a browser -- is handed in: see [`PdfPrinter`].
//!
//! `jatayu-service` re-exports all of it under the paths it had there
//! (`jatayu_service::documents::formats`, `jatayu_service::infer::parse`),
//! so nothing outside names this crate. Its name starts with `jatayu_service`
//! so that the app's log filter, which matches targets by prefix, still keeps
//! its warnings.

use jatayu_service_base::imaging;
// What only the parse worker names, and there is one only on Unix.
#[cfg(unix)]
use jatayu_service_base::error;
#[cfg(unix)]
use jatayu_service_infer as infer;

pub mod cache;
pub mod decks;
pub mod formats;
pub mod making;
pub mod worker;

/// How a page is printed as a PDF when it says nothing itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Print {
    /// The sheet's width and height in millimetres, as it is printed (a
    /// slide is wider than it is tall).
    pub paper_mm: (f64, f64),
    /// The margin on every side, in millimetres. A page's own CSS `@page`
    /// rule wins over this and over `paper_mm`.
    pub margin_mm: f64,
    /// Number the pages at the foot of each: "3 / 12".
    pub page_numbers: bool,
}

/// What prints a page as a PDF. Nothing here can: the host's page renderer
/// does (`jatayu_service::host::pages`), and is handed to [`making::write`].
pub trait PdfPrinter: Send + Sync {
    /// `page`, a whole HTML document, printed; else why not, in words for the
    /// person.
    fn print<'a>(
        &'a self,
        page: &'a str,
        print: &'a Print,
    ) -> futures::future::BoxFuture<'a, Result<Vec<u8>, String>>;
}
