//! Making a PDF, and changing one this app made.
//!
//! # Printed by the host's page renderer
//!
//! A PDF is the one format nothing here lays out itself: the locked-down page
//! renderer that draws illustrations prints it ([`crate::host::pages::print`])
//! -- a headless Chrome on a computer, the web view on a phone. A Markdown document goes through
//! the same web page [`html::make`](crate::documents::formats::html::make)
//! writes for a `.html` file, on its paper with page numbers; a page the model
//! designed is made safe first and printed as its own CSS says; a deck is
//! printed from [`deck`]'s slide pages, one 16:9 page a slide. Headings
//! become the PDF's bookmarks.
//!
//! # The source goes inside
//!
//! A PDF cannot be read back into the words it was made from, so the source is
//! kept in it: a compressed stream holding `{"v":1,"source":...}`, referenced
//! from the catalog as `/JatayuSource`, which no PDF reader looks at and every
//! one carries along. A PDF with it can be changed -- the source is loaded,
//! changed, and printed again. A PDF made elsewhere has no such thing, and
//! cannot be changed: it is read with the reader and a new one is made.
//!
//! What comes back out of a PDF is a file's own word, so it is read under a
//! cap: at most [`MAX_SOURCE_BYTES`] unpacked, whatever the stream says.

mod deck;

use std::io::{Read, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use jatayu_core::authoring::{GENERATOR, Loaded, MAX_SLIDES, Pictures, Source, TextBody};
use lopdf::{Dictionary, Document, Object, Stream, text_string};
use serde_json::{Value, json};

use crate::documents::formats::html::make as html_make;
use crate::documents::formats::markdown;
use crate::documents::formats::{ParseError, WriteError};
use crate::host::pages::Print;

/// The most a kept source may be once unpacked.
const MAX_SOURCE_BYTES: u64 = 16 * 1024 * 1024;

/// The catalog's key for the kept source.
const KEY: &[u8] = b"JatayuSource";

/// The margin of a printed text page, in millimetres.
const MARGIN_MM: f64 = 20.0;

/// A slide's page, in millimetres: 13.333 by 7.5 inches.
const SLIDE_MM: (f64, f64) = (338.658, 190.5);

const NOT_HERE: &str = "This PDF was not made here, so it cannot be changed. Read it with \
                        read_document and make a new one.";

/// `source` -- a text document or a deck -- printed as a PDF, with the
/// source kept inside it so that it can be changed later.
pub async fn write(source: &Source, pictures: &Pictures) -> Result<Vec<u8>, WriteError> {
    let (page, print, title) = match source {
        Source::Text(doc) => match &doc.body {
            TextBody::Markdown(text) => {
                let blocks = markdown::parse(text);
                let page = html_make::write(doc, &blocks, pictures)?;
                let print = Print {
                    paper_mm: doc.paper.size_mm(),
                    margin_mm: MARGIN_MM,
                    page_numbers: true,
                };
                (page, print, doc.title.as_str())
            }
            TextBody::Html(html) => {
                let page = html_make::sanitize(html, &doc.title, pictures)?;
                // Its own CSS decides the numbers; a page with no `@page`
                // rule still gets a margin to sit inside.
                let print = Print {
                    paper_mm: doc.paper.size_mm(),
                    margin_mm: MARGIN_MM,
                    page_numbers: false,
                };
                (page, print, doc.title.as_str())
            }
        },
        Source::Slides(deck) => {
            if deck.slides.len() > MAX_SLIDES {
                return Err(WriteError(format!(
                    "a deck can have at most {MAX_SLIDES} slides, and this one has {}",
                    deck.slides.len()
                )));
            }
            let print = Print { paper_mm: SLIDE_MM, margin_mm: 0.0, page_numbers: false };
            (deck::page(deck, pictures), print, deck.title.as_str())
        }
        Source::Sheets(_) => {
            return Err(WriteError("a spreadsheet cannot be written as a PDF".into()));
        }
    };
    let printed =
        crate::host::pages::print(&page, &print).await.map_err(|e| WriteError(e.message))?;
    keep_source(&printed, source, title)
}

/// `printed` with `source` kept inside it, and the properties saying what
/// wrote it. The PDF is read and written again by `lopdf`, which is not
/// trusted not to panic on what a browser made.
fn keep_source(printed: &[u8], source: &Source, title: &str) -> Result<Vec<u8>, WriteError> {
    let failed = || WriteError("the PDF could not be finished".into());
    let kept = serde_json::to_vec(&json!({ "v": 1, "source": source }))
        .map_err(|e| WriteError(format!("the source could not be kept in the PDF: {e}")))?;
    if kept.len() as u64 > MAX_SOURCE_BYTES {
        return Err(WriteError("that is too much to keep inside a PDF".into()));
    }
    let packed = {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&kept).map_err(|_| failed())?;
        encoder.finish().map_err(|_| failed())?
    };
    catch_unwind(AssertUnwindSafe(|| {
        let mut doc = Document::load_mem(printed).map_err(|_| failed())?;
        let mut dict = Dictionary::new();
        dict.set("Filter", "FlateDecode");
        let id = doc.add_object(Stream::new(dict, packed).with_compression(false));
        doc.catalog_mut().map_err(|_| failed())?.set(KEY.to_vec(), Object::Reference(id));

        let existing = doc
            .trailer
            .get(b"Info")
            .ok()
            .and_then(|info| info.as_reference().ok())
            .filter(|id| doc.get_dictionary(*id).is_ok());
        let info_id = match existing {
            Some(id) => id,
            None => {
                let id = doc.add_object(Dictionary::new());
                doc.trailer.set("Info", Object::Reference(id));
                id
            }
        };
        let info = doc.get_dictionary_mut(info_id).map_err(|_| failed())?;
        info.set("Producer", text_string(GENERATOR));
        info.set("Creator", text_string(GENERATOR));
        if !title.trim().is_empty() {
            info.set("Title", text_string(title.trim()));
        }
        let mut out = Vec::new();
        doc.save_to(&mut out).map_err(|_| failed())?;
        Ok(out)
    }))
    .unwrap_or_else(|_| Err(failed()))
}

/// A PDF this app made, read back into the source kept inside it.
pub fn load(bytes: &[u8]) -> Result<Loaded, ParseError> {
    let source = kept_source(bytes).ok_or_else(|| ParseError(NOT_HERE.into()))?;
    Ok(Loaded { source, pictures: Pictures::new(), made_here: true, left_out: Vec::new() })
}

/// Whether a PDF holds the source this app keeps in the PDFs it makes.
pub fn made_here(bytes: &[u8]) -> bool {
    kept_source(bytes).is_some()
}

/// The source kept in `bytes`, if there is one that reads.
fn kept_source(bytes: &[u8]) -> Option<Source> {
    // A way out that costs nothing for the PDFs made elsewhere: this app
    // writes the catalog as plain text, so a file that never says the key
    // does not have it.
    if !bytes.windows(KEY.len()).any(|w| w == KEY) {
        return None;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let doc = Document::load_mem(bytes).ok()?;
        let reference = doc.catalog().ok()?.get(KEY).ok()?.as_reference().ok()?;
        let stream = doc.get_object(reference).ok()?.as_stream().ok()?;
        let json = unpack(stream)?;
        let value: Value = serde_json::from_slice(&json).ok()?;
        if value.get("v").and_then(Value::as_u64) != Some(1) {
            return None;
        }
        serde_json::from_value(value.get("source")?.clone()).ok()
    }))
    .ok()
    .flatten()
}

/// A stream's bytes, unpacked if they are Flate-encoded, and nothing past
/// [`MAX_SOURCE_BYTES`].
fn unpack(stream: &Stream) -> Option<Vec<u8>> {
    let filters = stream.filters().unwrap_or_default();
    let mut out = Vec::new();
    match filters.as_slice() {
        [] => {
            if stream.content.len() as u64 > MAX_SOURCE_BYTES {
                return None;
            }
            out.extend_from_slice(&stream.content);
        }
        [b"FlateDecode"] => {
            ZlibDecoder::new(stream.content.as_slice())
                .take(MAX_SOURCE_BYTES + 1)
                .read_to_end(&mut out)
                .ok()?;
            if out.len() as u64 > MAX_SOURCE_BYTES {
                return None;
            }
        }
        _ => return None,
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use jatayu_core::authoring::{Deck, Layout, Paper, Slide, TextDoc};

    use super::*;

    /// A one-page PDF with nothing on it, made with `lopdf`: what a browser
    /// would hand over, without the browser.
    fn blank_pdf() -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let mut page = Dictionary::new();
        page.set("Type", "Page");
        page.set("Parent", pages_id);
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
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    }

    fn text_source() -> Source {
        Source::Text(TextDoc {
            title: "Plan".into(),
            body: TextBody::Markdown("# Plan\n\nWords with \"quotes\" and <tags>.".into()),
            paper: Paper::Letter,
        })
    }

    fn deck_source() -> Source {
        Source::Slides(Deck {
            title: "Deck".into(),
            slides: vec![Slide {
                layout: Layout::Title,
                title: "Opening".into(),
                subtitle: "Words".into(),
                ..Slide::default()
            }],
            ..Deck::default()
        })
    }

    #[test]
    fn the_source_kept_in_a_pdf_comes_back_exactly() {
        for source in [text_source(), deck_source()] {
            let kept = keep_source(&blank_pdf(), &source, "A title").unwrap();
            assert!(made_here(&kept));
            let loaded = load(&kept).unwrap();
            assert_eq!(loaded.source, source);
            assert!(loaded.made_here);
            assert!(loaded.left_out.is_empty());
            assert!(loaded.pictures.is_empty());
        }
    }

    #[test]
    fn a_kept_pdf_is_still_a_pdf_that_says_who_made_it() {
        let kept = keep_source(&blank_pdf(), &text_source(), "Plan").unwrap();
        let doc = Document::load_mem(&kept).unwrap();
        assert_eq!(doc.get_pages().len(), 1);
        let info = doc.trailer.get(b"Info").unwrap().as_reference().unwrap();
        let info = doc.get_dictionary(info).unwrap();
        let producer = info.get(b"Producer").unwrap();
        assert_eq!(lopdf::decode_text_string(producer).unwrap(), GENERATOR);
        let title = info.get(b"Title").unwrap();
        assert_eq!(lopdf::decode_text_string(title).unwrap(), "Plan");
        // Kept again, still one source and still the same.
        let again = keep_source(&kept, &deck_source(), "").unwrap();
        assert_eq!(load(&again).unwrap().source, deck_source());
    }

    #[test]
    fn a_pdf_made_elsewhere_cannot_be_changed() {
        let plain = blank_pdf();
        assert!(!made_here(&plain));
        let refused = load(&plain).unwrap_err();
        assert!(refused.0.contains("not made here"), "{}", refused.0);
        assert!(refused.0.contains("read_document"));
        assert!(!made_here(b"not a pdf at all"));
        assert!(load(b"").is_err());
    }

    #[test]
    fn a_kept_source_that_does_not_read_is_not_taken_for_one() {
        let packed = |bytes: &[u8]| {
            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(bytes).unwrap();
            encoder.finish().unwrap()
        };
        let with = |content: Vec<u8>| {
            let mut doc = Document::load_mem(&blank_pdf()).unwrap();
            let mut dict = Dictionary::new();
            dict.set("Filter", "FlateDecode");
            let id = doc.add_object(Stream::new(dict, content).with_compression(false));
            doc.catalog_mut().unwrap().set(KEY.to_vec(), Object::Reference(id));
            let mut out = Vec::new();
            doc.save_to(&mut out).unwrap();
            out
        };
        assert!(!made_here(&with(packed(b"not json"))));
        assert!(!made_here(&with(packed(br#"{"v":2,"source":{}}"#))));
        assert!(!made_here(&with(b"not even zlib".to_vec())));
        // More unpacked than is ever kept: refused, not unpacked into memory.
        let huge = vec![b' '; (MAX_SOURCE_BYTES + 1) as usize];
        assert!(!made_here(&with(packed(&huge))));
    }

    #[tokio::test]
    async fn a_spreadsheet_is_not_printed() {
        let sheets = Source::Sheets(jatayu_core::authoring::Workbook::default());
        assert!(write(&sheets, &Pictures::new()).await.is_err());
    }

    #[tokio::test]
    async fn a_deck_with_too_many_slides_is_refused() {
        let deck = Deck { slides: vec![Slide::default(); MAX_SLIDES + 1], ..Deck::default() };
        let refused = write(&Source::Slides(deck), &Pictures::new()).await.unwrap_err();
        assert!(refused.0.contains("at most"), "{}", refused.0);
    }

    fn words_of(pdf: &[u8]) -> String {
        let read = crate::documents::formats::pdf::parse(pdf).unwrap();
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
        let pdf = write(&source, &Pictures::new()).await.unwrap();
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
        let pdf = write(&source, &Pictures::new()).await.unwrap();
        assert_eq!(load(&pdf).unwrap().source, source);
        let words = words_of(&pdf);
        assert!(words.contains("quotes"), "{words}");
    }
}
