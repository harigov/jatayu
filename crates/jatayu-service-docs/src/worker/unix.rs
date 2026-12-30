//! Documents, read in a worker of their own: where there are Unix sockets.

use crate::decks::Deck;
use crate::formats::{ParseError, READER_BUSY, READER_STOPPED, UNREADABLE};
use crate::infer::wire::Req;
use crate::infer::{Config, Kind, Limits, Pool, Reply};
use jatayu_core::authoring::Loaded;
use jatayu_core::documents::{DocFormat, DocText};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// What a failed call to the worker says to the person. See the module docs.
pub fn failure(error: crate::error::CommandError) -> ParseError {
    use crate::error::codes;
    ParseError(
        match error.code.as_str() {
            // The reader's own words.
            codes::INVALID => error.message.as_str(),
            // The worker stopped while it had this file.
            codes::INTERNAL => READER_STOPPED,
            codes::UNREACHABLE | codes::BUSY | codes::TIMED_OUT | codes::CANCELLED => READER_BUSY,
            _ => UNREADABLE,
        }
        .to_string(),
    )
}

static POOL: OnceLock<Pool> = OnceLock::new();

/// One file in the worker at a time: see the module docs.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The limits the parse pool runs with: a worker that dies of a hostile
/// file is started again at once, and many such files in a row (a folder
/// of them) do not stop documents being read for long.
pub fn limits() -> Limits {
    Limits {
        breaker_crashes: 25,
        breaker_pause: Duration::from_secs(60),
        backoff_base: Duration::from_millis(100),
        backoff_max: Duration::from_secs(2),
        ..Limits::default()
    }
}

/// Read documents in a worker of their own from now on: this program,
/// started again as `__infer`. Call once, early, in a program that answers
/// that argument (`jatayu` and the desktop app do). Starts nothing now.
/// `false` when it could not be turned on (the program's own path is not
/// known) or was already on.
pub fn enable_parse() -> bool {
    match Config::for_current_exe(PathBuf::new()) {
        Ok(mut config) => {
            config.limits = limits();
            POOL.set(Pool::new(config)).is_ok()
        }
        Err(e) => {
            tracing::warn!(error = %e, "documents are read here: no path to start a worker");
            false
        }
    }
}

/// Read `bytes` as `format` in the worker; `None` when documents are not
/// read in one here ([`enable_parse`] was not called).
///
/// Also `None` once the worker has turned out to be impossible to start
/// (the program's file is gone, or may not be run): documents are then
/// read here for the rest of the session, as they were before there was a
/// worker, rather than every one of them being "not ready" until a
/// restart. A worker that died of a file, or a machine-wide fault, is not
/// that: those are answered, never read around.
pub(crate) fn read(format: DocFormat, bytes: &[u8]) -> Option<Result<DocText, ParseError>> {
    if CANNOT_START.load(Ordering::Relaxed) {
        return None;
    }
    let pool = POOL.get()?;
    let answer = read_inner(pool, format, bytes);
    if answer.is_none() && !CANNOT_START.swap(true, Ordering::Relaxed) {
        tracing::warn!("the document reader could not be started: documents are read here");
    }
    answer
}

/// Set once a worker could not be started: see [`read`].
static CANNOT_START: AtomicBool = AtomicBool::new(false);

/// Read `bytes` as `format` in the worker into what it can be changed as
/// (`making::load`); `None` as for [`read`].
pub(crate) fn load(format: DocFormat, bytes: &[u8]) -> Option<Result<Loaded, ParseError>> {
    let reply = ask(&Req::Load { format }, bytes)?;
    Some(reply.and_then(|reply| {
        crate::making::from_wire(&reply.header, &reply.payload)
            .ok_or_else(|| ParseError(UNREADABLE.to_string()))
    }))
}

/// Read `bytes`, an Anki collection, in the worker into a deck; `None` as for
/// [`read`].
pub(crate) fn deck(bytes: &[u8]) -> Option<Result<Deck, ParseError>> {
    let reply = ask(&Req::Deck, bytes)?;
    Some(reply.and_then(|reply| {
        serde_json::from_slice(&reply.payload).map_err(|_| ParseError(UNREADABLE.to_string()))
    }))
}

/// Whether `bytes`, a file of `format`, says this app wrote it, asked of
/// the worker; `None` as for [`read`]. A worker that could not answer says
/// no, so the person is asked before the file is written over.
///
/// The confirmation gate asks this on the thread that runs the turn, so it
/// waits at most [`MADE_HERE_WAIT`] for a worker another document is
/// holding (indexing a long PDF, say) and then says no: the person is asked
/// rather than kept waiting.
pub(crate) fn made_here(format: DocFormat, bytes: &[u8]) -> Option<bool> {
    if CANNOT_START.load(Ordering::Relaxed) {
        return None;
    }
    let pool = POOL.get()?;
    let deadline = std::time::Instant::now() + MADE_HERE_WAIT;
    let _turn = loop {
        match ONE_AT_A_TIME.try_lock() {
            Ok(turn) => break turn,
            Err(std::sync::TryLockError::Poisoned(e)) => break e.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) if std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(std::sync::TryLockError::WouldBlock) => return Some(false),
        }
    };
    let reply = match ask_holding(pool, &Req::MadeHere { format }, bytes) {
        Some(reply) => reply,
        None => {
            if !CANNOT_START.swap(true, Ordering::Relaxed) {
                tracing::warn!("the document reader could not be started: documents are read here");
            }
            return None;
        }
    };
    Some(reply.is_ok_and(|reply| reply.header["made_here"] == true))
}

/// How long [`made_here`] waits for the worker.
const MADE_HERE_WAIT: Duration = Duration::from_secs(3);

/// `req` asked of the worker, one file at a time, with [`read`]'s answer to
/// a worker that cannot be started.
fn ask(req: &Req, bytes: &[u8]) -> Option<Result<Reply, ParseError>> {
    if CANNOT_START.load(Ordering::Relaxed) {
        return None;
    }
    let pool = POOL.get()?;
    let answer = ask_pool(pool, req, bytes);
    if answer.is_none() && !CANNOT_START.swap(true, Ordering::Relaxed) {
        tracing::warn!("the document reader could not be started: documents are read here");
    }
    answer
}

pub fn ask_pool(pool: &Pool, req: &Req, bytes: &[u8]) -> Option<Result<Reply, ParseError>> {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    ask_holding(pool, req, bytes)
}

/// [`ask_pool`] by a caller already holding [`ONE_AT_A_TIME`].
fn ask_holding(pool: &Pool, req: &Req, bytes: &[u8]) -> Option<Result<Reply, ParseError>> {
    match pool.call(Kind::Parse, req, bytes) {
        Ok(reply) => Some(Ok(reply)),
        Err(e) if could_not_start(&e) => None,
        Err(e) => Some(Err(failure(e))),
    }
}

/// [`read`], from a pool of the caller's.
#[cfg(any(test, feature = "test-support"))]
pub fn read_with(pool: &Pool, format: DocFormat, bytes: &[u8]) -> Result<DocText, ParseError> {
    read_inner(pool, format, bytes).unwrap_or_else(|| Err(ParseError(READER_BUSY.to_string())))
}

/// [`read_with`], but `None` when the worker could not be started.
fn read_inner(pool: &Pool, format: DocFormat, bytes: &[u8]) -> Option<Result<DocText, ParseError>> {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let reply = match pool.call(Kind::Parse, &Req::Parse { format }, bytes) {
        Ok(reply) => reply,
        Err(e) if could_not_start(&e) => return None,
        Err(e) => return Some(Err(failure(e))),
    };
    Some(
        serde_json::from_slice::<DocText>(&reply.payload)
            .map_err(|_| ParseError(UNREADABLE.to_string())),
    )
}

/// Whether `error` is the lane saying it could not start a worker at all,
/// as against a pause after crashes or a worker being started again
/// (which pass, and are `READER_BUSY` for now).
fn could_not_start(error: &crate::error::CommandError) -> bool {
    error.code == crate::error::codes::UNREACHABLE
        && error.message.starts_with("could not start the parse engine")
}
