//! Documents, read in a worker of their own: where there are Unix sockets.

use crate::documents::formats::{ParseError, READER_BUSY, READER_STOPPED, UNREADABLE};
use crate::infer::wire::Req;
use crate::infer::{Config, Kind, Limits, Pool, Reply};
use jatayu_core::authoring::Loaded;
use jatayu_core::documents::{DocFormat, DocText};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// What a failed call to the worker says to the person. See the module docs.
fn failure(error: crate::error::CommandError) -> ParseError {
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
fn limits() -> Limits {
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
/// (`documents::making::load`); `None` as for [`read`].
pub(crate) fn load(format: DocFormat, bytes: &[u8]) -> Option<Result<Loaded, ParseError>> {
    let reply = ask(&Req::Load { format }, bytes)?;
    Some(reply.and_then(|reply| {
        crate::documents::making::from_wire(&reply.header, &reply.payload)
            .ok_or_else(|| ParseError(UNREADABLE.to_string()))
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

fn ask_pool(pool: &Pool, req: &Req, bytes: &[u8]) -> Option<Result<Reply, ParseError>> {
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
#[cfg(test)]
pub(crate) fn read_with(
    pool: &Pool,
    format: DocFormat,
    bytes: &[u8],
) -> Result<DocText, ParseError> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::codes;
    use std::ffi::OsString;

    const WORKER_VAR: &str = "JATAYU_PARSE_TEST_WORKER";

    /// When this test binary is started as a worker, this is the one
    /// test it runs, and it never comes back. In an ordinary run it
    /// passes at once.
    #[test]
    fn worker_entry() {
        if std::env::var_os(WORKER_VAR).is_none() {
            return;
        }
        let _ = crate::infer::worker::main();
        std::process::exit(0);
    }

    fn pool() -> Pool {
        let exe = std::env::current_exe().expect("the test binary has a path");
        let mut config = Config::new(exe, PathBuf::new());
        config.args = [
            "--exact",
            "infer::parse::unix::tests::worker_entry",
            "--nocapture",
            "--test-threads=1",
        ]
        .into_iter()
        .map(OsString::from)
        .collect();
        config.env = vec![
            (OsString::from("JATAYU_INFER_FAKE"), OsString::from("1")),
            (OsString::from(WORKER_VAR), OsString::from("1")),
        ];
        config.limits = Limits {
            tick: Duration::from_millis(50),
            backoff_base: Duration::from_millis(20),
            backoff_max: Duration::from_millis(200),
            ..limits()
        };
        Pool::new(config)
    }

    /// One page of Helvetica saying `line`, made by hand.
    fn tiny_pdf(line: &str) -> Vec<u8> {
        use lopdf::content::{Content, Operation};
        use lopdf::{Dictionary, Document, Object, Stream};
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let content = Content {
            operations: vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 12.into()]),
                Operation::new("Td", vec![72.into(), 700.into()]),
                Operation::new("Tj", vec![Object::string_literal(line)]),
                Operation::new("ET", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(Dictionary::new(), content.encode().unwrap()));
        let mut font = Dictionary::new();
        font.set("Type", "Font");
        font.set("Subtype", "Type1");
        font.set("BaseFont", "Helvetica");
        let mut fonts = Dictionary::new();
        fonts.set("F1", font);
        let mut resources = Dictionary::new();
        resources.set("Font", fonts);
        let mut page = Dictionary::new();
        page.set("Type", "Page");
        page.set("Parent", pages_id);
        page.set("Contents", content_id);
        page.set("Resources", resources);
        page.set("MediaBox", vec![0.into(), 0.into(), 612.into(), 792.into()]);
        let page_id = doc.add_object(page);
        let mut pages = Dictionary::new();
        pages.set("Type", "Pages");
        pages.set("Kids", vec![Object::Reference(page_id)]);
        pages.set("Count", 1);
        doc.objects.insert(pages_id, Object::Dictionary(pages));
        let mut catalog = Dictionary::new();
        catalog.set("Type", "Catalog");
        catalog.set("Pages", pages_id);
        let catalog_id = doc.add_object(catalog);
        doc.trailer.set("Root", catalog_id);
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn a_pdf_and_some_markdown_are_read_in_the_worker_as_they_are_here() {
        let pool = pool();
        let pdf = tiny_pdf("Words read in another process.");
        let there = read_with(&pool, DocFormat::Pdf, &pdf).unwrap();
        let here = crate::documents::formats::parse_within(
            DocFormat::Pdf,
            &pdf,
            crate::documents::formats::MAX_DOCUMENT_BYTES,
        )
        .unwrap();
        assert_eq!(there, here);
        assert!(
            there.blocks.iter().any(|b| b.text.contains("another process")),
            "{:?}",
            there.blocks
        );

        let md = b"# A heading\n\nSome words in a paragraph.\n";
        let there = read_with(&pool, DocFormat::Markdown, md).unwrap();
        assert!(there.blocks.iter().any(|b| b.text.contains("A heading")));
        assert!(pool.running(Kind::Parse));
        assert!(!pool.running(Kind::Onnx), "only the parse worker was started");
    }

    #[test]
    fn a_file_to_change_is_loaded_in_the_worker_as_it_is_here() {
        use jatayu_core::authoring::{Paper, Source, TextBody, TextDoc};
        let pool = pool();
        let doc = Source::Text(TextDoc {
            title: "Plan".into(),
            body: TextBody::Markdown("# Plan\n\n- one\n- **two**\n".into()),
            paper: Paper::A4,
        });
        let pictures = jatayu_core::authoring::Pictures::new();
        let docx = crate::documents::making::write(&doc, &pictures, DocFormat::Docx).unwrap();
        let reply = ask_pool(&pool, &Req::Load { format: DocFormat::Docx }, &docx).unwrap();
        let reply = reply.unwrap();
        let there = crate::documents::making::from_wire(&reply.header, &reply.payload).unwrap();
        let here = crate::documents::making::load_in_process(DocFormat::Docx, &docx).unwrap();
        assert_eq!(there, here);
        assert!(there.made_here);

        let made = ask_pool(&pool, &Req::MadeHere { format: DocFormat::Docx }, &docx).unwrap();
        assert_eq!(made.unwrap().header["made_here"], true);
        let theirs = ask_pool(&pool, &Req::MadeHere { format: DocFormat::Pdf }, b"%PDF-1.4 x");
        assert_eq!(theirs.unwrap().unwrap().header["made_here"], false);
        let broken = ask_pool(&pool, &Req::Load { format: DocFormat::Pptx }, b"not a zip");
        assert!(broken.unwrap().is_err());
        assert!(!pool.running(Kind::Onnx), "only the parse worker was started");
    }

    #[test]
    fn a_file_the_reader_cannot_read_comes_back_in_the_readers_words() {
        let pool = pool();
        let error = read_with(&pool, DocFormat::Pdf, b"%PDF-1.4 not really").unwrap_err();
        assert!(!error.0.is_empty());
        assert_ne!(error.0, READER_STOPPED);
        assert_ne!(error.0, READER_BUSY);
        // The worker is still there for the next file.
        assert!(read_with(&pool, DocFormat::Text, b"hello").is_ok());
        assert_eq!(pool.parse_health().crashes_total, 0);
    }

    #[test]
    fn a_worker_that_dies_on_a_file_says_so_and_the_next_file_is_read() {
        let pool = pool();
        assert!(read_with(&pool, DocFormat::Text, b"before").is_ok());
        // The test operations stand in for a file that kills the reader.
        let error = pool.call(Kind::Parse, &Req::Abort, &[]).map_err(failure).unwrap_err();
        assert_eq!(error.0, READER_STOPPED);
        let after = read_with(&pool, DocFormat::Markdown, b"# after\n").unwrap();
        assert!(!after.blocks.is_empty());
        assert_eq!(pool.parse_health().crashes_total, 1);
    }

    #[test]
    fn a_worker_asked_for_an_engine_refuses() {
        let pool = pool();
        let reply = pool.call(Kind::Parse, &Req::KitVad, &[]);
        assert_eq!(reply.unwrap_err().code, codes::UNSUPPORTED);
    }

    #[test]
    fn what_could_not_be_tried_is_not_said_to_be_unreadable() {
        use crate::error::CommandError;
        let busy = failure(CommandError::new(codes::UNREACHABLE, "the engine is starting"));
        assert_eq!(busy.0, READER_BUSY);
        let died = failure(CommandError::new(codes::INTERNAL, "stopped on this"));
        assert_eq!(died.0, READER_STOPPED);
        let words = failure(CommandError::new(codes::INVALID, "Nothing to read."));
        assert_eq!(words.0, "Nothing to read.");
    }
}
