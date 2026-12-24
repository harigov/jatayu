//! Real prints of a PDF, which take this host's browser: the writer itself is
//! `jatayu-service-docs`'s and is handed one.

use jatayu_core::authoring::{Deck, Layout, Paper, Pictures, Slide, Source, TextBody, TextDoc};
use lopdf::Document;

use super::formats;
use super::formats::pdf::make::{load, made_here, write};
use crate::host::pages::HostPrinter;

fn text_source() -> Source {
    Source::Text(TextDoc {
        title: "Plan".into(),
        body: TextBody::Markdown("# Plan\n\nWords with \"quotes\" and <tags>.".into()),
        paper: Paper::Letter,
    })
}

fn words_of(pdf: &[u8]) -> String {
    let read = formats::pdf::parse(pdf).unwrap();
    read.blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>().join(" ")
}

/// A real print in a real browser, when this computer has one: a deck of
/// two slides is two pages, the words are in them, and the source comes
/// back out. Headless only; no window opens.
#[tokio::test]
async fn a_deck_is_printed_a_page_a_slide_and_can_be_loaded_again() {
    if !crate::host::pages::available() {
        eprintln!("no Chrome or Chromium here; skipping");
        return;
    }
    let source = Source::Slides(Deck {
        title: "Printed".into(),
        slides: vec![
            Slide {
                layout: Layout::Title,
                title: "Opening".into(),
                subtitle: "Words".into(),
                ..Slide::default()
            },
            Slide { layout: Layout::Section, title: "Second".into(), ..Slide::default() },
        ],
        ..Deck::default()
    });
    let pdf = write(&source, &Pictures::new(), &HostPrinter).await.unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    let doc = Document::load_mem(&pdf).unwrap();
    assert_eq!(doc.get_pages().len(), 2);
    assert!(made_here(&pdf));
    assert_eq!(load(&pdf).unwrap().source, source);
    let words = words_of(&pdf);
    assert!(words.contains("Opening"), "{words}");
    assert!(words.contains("Second"), "{words}");
}

/// The same for a Markdown document: its words are in the PDF.
#[tokio::test]
async fn a_markdown_document_is_printed_with_its_words() {
    if !crate::host::pages::available() {
        eprintln!("no Chrome or Chromium here; skipping");
        return;
    }
    let source = text_source();
    let pdf = write(&source, &Pictures::new(), &HostPrinter).await.unwrap();
    assert_eq!(load(&pdf).unwrap().source, source);
    let words = words_of(&pdf);
    assert!(words.contains("quotes"), "{words}");
}
