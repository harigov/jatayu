//! Documents, read in a process of their own.
//!
//! [`crate::formats`] turns a file's bytes into a document; this is
//! where it asks a [`Kind::Parse`] worker to do that instead of doing it
//! itself, so that a file which makes a parser run away with memory, loop
//! for ever or overflow its stack costs one worker and one file -- not the
//! process that holds the vault's key. See the module docs of `jatayu_service::infer`.
//!
//! # One pool, one file at a time
//!
//! The pool is its own, not the engines': it is there on every Unix
//! installation once [`enable_parse`] has been called (the command line and
//! the desktop app call it first thing), and its worker is started by the
//! first document read. Files go to it one at a time. That is on purpose: a
//! worker that dies has died of exactly one file, so the file can be named
//! and not tried again, instead of every file that happened to be in the
//! worker at the time being blamed. Reading is a matter of seconds, so the
//! person opening a book waits at most for the file the indexer is on.
//!
//! # What a failure says
//!
//! An answer from the worker -- the reader's own words for a file it cannot
//! read -- is passed on as it is. A worker that died or was killed for taking
//! too long says [`READER_STOPPED`], and that is recorded against the file
//! like any other unreadable one. A worker that could not be started, or is
//! being started again, says [`READER_BUSY`], which is *not* recorded
//! (`jatayu_service::documents::task` tries the file again at the next pass).

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as platform;
#[cfg(not(unix))]
mod none;
#[cfg(not(unix))]
use none as platform;

pub use platform::enable_parse;
// For the service's tests of the pool, which run this program's own worker.
#[cfg(all(unix, any(test, feature = "test-support")))]
pub use platform::{ask_pool, failure, limits, read_with};
pub(crate) use platform::{deck, load, made_here, read};
