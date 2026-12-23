//! The parse pool against this program's own worker: the pool is in
//! `jatayu-service-docs`, and what a worker runs is here.

use super::parse::{ask_pool, failure, limits, read_with};
use crate::documents::formats::{READER_BUSY, READER_STOPPED};
use crate::error::codes;
use crate::infer::wire::Req;
use crate::infer::{Config, Kind, Limits, Pool};
use jatayu_core::documents::DocFormat;
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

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
    config.args =
        ["--exact", "infer::parse_tests::worker_entry", "--nocapture", "--test-threads=1"]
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
    assert!(there.blocks.iter().any(|b| b.text.contains("another process")), "{:?}", there.blocks);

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
