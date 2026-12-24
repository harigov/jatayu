//! Making and changing files: the one door between the assistant's tools
//! ([`jatayu_core::agent::tools`]' `making`) and each format's own writer and
//! loader in [`super::formats`].
//!
//! - [`write`] turns a [`Source`] into a file of a format its family is
//!   written as. A text document's Markdown is read into blocks once, here,
//!   for whichever writer draws it; a PDF is printed by the browser, which
//!   is the one wait.
//! - [`load`] reads a file back into its family's source, through the same
//!   module that reads it for the reader and the index.
//! - [`made_here`] says whether a file says this app wrote it -- whether
//!   writing it again loses nothing -- from its properties alone.
//!
//! Pictures are made ready here, before any writer sees them
//! ([`ready_pictures`]): upright, at most [`PICTURE_SIDE`] pixels, PNG or
//! JPEG, with nothing of where they were taken left in them. One that cannot
//! be read (an Office file's EMF drawing, a HEIC photograph) is left out, and
//! the writers leave out a key with no picture.
//!
//! A loader reads files from anywhere, as the parsers do, so each runs under
//! `catch_unwind` and the archive's own limits (`formats::zipped::Archive`).

use std::panic::{AssertUnwindSafe, catch_unwind};

use jatayu_core::authoring::{Loaded, Picture, Pictures, Source, TextBody, TextDoc};
use jatayu_core::documents::DocFormat;

use super::formats::{self, ParseError, WriteError, markdown, package};
use crate::PdfPrinter;

/// The longest side of a picture put in a file, in pixels: sharp on a
/// printed page at its full width, and a slide's at its full height.
pub const PICTURE_SIDE: u32 = 2000;

/// `source` written as `format`. A PDF needs a runtime to print on and
/// `printer`, a browser, to print with; everything else is written here and
/// now.
pub fn write(
    source: &Source,
    pictures: &Pictures,
    format: DocFormat,
    printer: &dyn PdfPrinter,
) -> Result<Vec<u8>, WriteError> {
    if !source.family().writes(format) {
        return Err(WriteError(format!(
            "{} cannot be written as {}",
            family_phrase(source),
            format.phrase()
        )));
    }
    if format == DocFormat::Pdf {
        let runtime = tokio::runtime::Handle::try_current()
            .map_err(|_| WriteError("PDFs can only be printed while the app is running.".into()))?;
        return runtime.block_on(formats::pdf::make::write(source, pictures, printer));
    }
    write_caught(source, pictures, format)
}

/// [`write`], for what needs no printer, with a writer's panic caught.
fn write_caught(
    source: &Source,
    pictures: &Pictures,
    format: DocFormat,
) -> Result<Vec<u8>, WriteError> {
    let written = catch_unwind(AssertUnwindSafe(|| write_here(source, pictures, format)));
    written.unwrap_or_else(|_| {
        Err(WriteError(format!("the {} could not be written", format.phrase())))
    })
}

fn write_here(
    source: &Source,
    pictures: &Pictures,
    format: DocFormat,
) -> Result<Vec<u8>, WriteError> {
    match source {
        Source::Text(doc) => write_text(doc, pictures, format),
        Source::Slides(deck) => match format {
            DocFormat::Pptx | DocFormat::Odp => {
                for slide in &deck.slides {
                    for text in [&slide.body, &slide.right] {
                        let blocks = markdown::parse(text);
                        tables_fit(&blocks, SLIDE_TABLE_ROWS, SLIDE_TABLE_COLUMNS, "a slide")?;
                    }
                }
                match format {
                    DocFormat::Pptx => formats::pptx::write(deck, pictures),
                    _ => formats::odf::slides::write(deck, pictures),
                }
            }
            _ => Err(not_written(format)),
        },
        Source::Sheets(book) => match format {
            DocFormat::Xlsx => formats::xlsx::write(book),
            DocFormat::Ods => formats::odf::sheets::write(book),
            DocFormat::Csv => formats::csv::write(book),
            _ => Err(not_written(format)),
        },
    }
}

fn write_text(
    doc: &TextDoc,
    pictures: &Pictures,
    format: DocFormat,
) -> Result<Vec<u8>, WriteError> {
    match &doc.body {
        TextBody::Html(html) => match format {
            DocFormat::Html => {
                formats::html::make::sanitize(html, &doc.title, pictures).map(String::into_bytes)
            }
            _ => Err(WriteError(format!(
                "HTML can only be written as a web page (.html) or a PDF; write the {} in \
                 Markdown instead",
                format.phrase()
            ))),
        },
        TextBody::Markdown(text) => {
            if format == DocFormat::Markdown {
                return Ok(text.as_bytes().to_vec());
            }
            let blocks = markdown::parse(text);
            match format {
                DocFormat::Docx => {
                    tables_fit(&blocks, usize::MAX, DOCX_TABLE_COLUMNS, "a Word document")?;
                    formats::docx::write(doc, &blocks, pictures)
                }
                DocFormat::Odt => formats::odf::text::write(doc, &blocks, pictures),
                DocFormat::Html => {
                    formats::html::make::write(doc, &blocks, pictures).map(String::into_bytes)
                }
                _ => Err(not_written(format)),
            }
        }
    }
}

/// The widest table a Word document holds (Word's own limit), and the most a
/// slide's table is drawn with: what is past them would be cut off quietly.
const DOCX_TABLE_COLUMNS: usize = 63;
const SLIDE_TABLE_ROWS: usize = 100;
const SLIDE_TABLE_COLUMNS: usize = 30;

/// Refuses a table in `blocks` larger than `rows` by `columns`, so the
/// assistant splits it rather than telling them a whole table is there.
fn tables_fit(
    blocks: &[markdown::Block],
    rows: usize,
    columns: usize,
    what: &str,
) -> Result<(), WriteError> {
    for block in blocks {
        match block {
            markdown::Block::Table(table) => {
                let wide =
                    table.rows.iter().map(Vec::len).chain([table.head.len()]).max().unwrap_or(0);
                let long = table.rows.len();
                if wide > columns || long > rows {
                    let most = if rows == usize::MAX {
                        format!("{columns} columns")
                    } else {
                        format!("{rows} rows and {columns} columns")
                    };
                    return Err(WriteError(format!(
                        "a table of {long} rows and {wide} columns is more than {what} holds \
                         (at most {most}); split it, or put it in a spreadsheet"
                    )));
                }
            }
            markdown::Block::Quote(inner) => tables_fit(inner, rows, columns, what)?,
            markdown::Block::List(list) => {
                for item in &list.items {
                    tables_fit(&item.blocks, rows, columns, what)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn not_written(format: DocFormat) -> WriteError {
    WriteError(format!("{} cannot be written here", format.phrase()))
}

fn family_phrase(source: &Source) -> &'static str {
    match source {
        Source::Text(_) => "a text document",
        Source::Slides(_) => "a presentation",
        Source::Sheets(_) => "a spreadsheet",
    }
}

/// `bytes`, a file of `format`, read back into what it can be changed as:
/// in the parse worker where there is one, as a document to be read is
/// (`crate::worker`). The file may be somebody else's, made to make a
/// reader run away with memory, loop or overflow its stack, and that is to
/// cost a worker, not the process holding the vault's key.
pub fn load(format: DocFormat, bytes: &[u8]) -> Result<Loaded, ParseError> {
    if bytes.len() as u64 > formats::MAX_DOCUMENT_BYTES {
        return Err(ParseError("This document is too large to be changed.".into()));
    }
    // Plain text needs no reader to be kept away from.
    if !matches!(format, DocFormat::Markdown | DocFormat::Text)
        && let Some(answer) = crate::worker::load(format, bytes)
    {
        return answer;
    }
    load_in_process(format, bytes)
}

/// [`load`], in this process: what the parse worker itself runs, and what
/// runs where there is no worker.
pub fn load_in_process(format: DocFormat, bytes: &[u8]) -> Result<Loaded, ParseError> {
    if bytes.len() as u64 > formats::MAX_DOCUMENT_BYTES {
        return Err(ParseError("This document is too large to be changed.".into()));
    }
    let loaded = catch_unwind(AssertUnwindSafe(|| load_here(format, bytes)));
    loaded.unwrap_or_else(|_| Err(ParseError(formats::UNREADABLE.into())))
}

/// A [`Loaded`] as the parse worker hands it back: what it is in a header,
/// and its source as JSON followed by its pictures' bytes in a payload.
/// `None` when the source cannot be put in JSON.
// Only the parse worker, which is Unix-only, carries a document across.
#[cfg_attr(not(unix), allow(dead_code))]
pub fn to_wire(loaded: &Loaded) -> Option<(serde_json::Value, Vec<u8>)> {
    let mut payload = serde_json::to_vec(&loaded.source).ok()?;
    let source_len = payload.len();
    let mut pictures = Vec::with_capacity(loaded.pictures.len());
    for (key, picture) in &loaded.pictures {
        pictures.push(serde_json::json!({
            "key": key,
            "mime": picture.mime,
            "width": picture.width,
            "height": picture.height,
            "len": picture.bytes.len(),
        }));
        payload.extend_from_slice(&picture.bytes);
    }
    let header = serde_json::json!({
        "source_len": source_len,
        "made_here": loaded.made_here,
        "left_out": loaded.left_out,
        "pictures": pictures,
    });
    Some((header, payload))
}

/// [`to_wire`] undone; `None` for anything that does not add up.
// Only the parse worker, which is Unix-only, carries a document across.
#[cfg_attr(not(unix), allow(dead_code))]
pub fn from_wire(header: &serde_json::Value, payload: &[u8]) -> Option<Loaded> {
    let source_len = usize::try_from(header.get("source_len")?.as_u64()?).ok()?;
    let source: Source = serde_json::from_slice(payload.get(..source_len)?).ok()?;
    let mut at = source_len;
    let mut pictures = Pictures::new();
    for picture in header.get("pictures")?.as_array()? {
        let len = usize::try_from(picture.get("len")?.as_u64()?).ok()?;
        let end = at.checked_add(len)?;
        let bytes = payload.get(at..end)?.to_vec();
        at = end;
        let side = |key: &str| picture.get(key)?.as_u64().and_then(|n| u32::try_from(n).ok());
        pictures.insert(
            picture.get("key")?.as_str()?.to_string(),
            Picture {
                mime: picture.get("mime")?.as_str()?.to_string(),
                bytes,
                width: side("width")?,
                height: side("height")?,
            },
        );
    }
    if at != payload.len() {
        return None;
    }
    let left_out = header
        .get("left_out")?
        .as_array()?
        .iter()
        .map(|said| said.as_str().map(str::to_string))
        .collect::<Option<Vec<_>>>()?;
    Some(Loaded { source, pictures, made_here: header.get("made_here")?.as_bool()?, left_out })
}

fn load_here(format: DocFormat, bytes: &[u8]) -> Result<Loaded, ParseError> {
    match format {
        DocFormat::Docx => formats::docx::load(bytes),
        DocFormat::Odt => formats::odf::text::load(bytes),
        DocFormat::Pdf => formats::pdf::make::load(bytes),
        DocFormat::Html => formats::html::make::load(bytes),
        DocFormat::Markdown | DocFormat::Text => Ok(plain_text(bytes)),
        DocFormat::Pptx => formats::pptx::load(bytes),
        DocFormat::Odp => formats::odf::slides::load(bytes),
        DocFormat::Xlsx => formats::xlsx::load(bytes),
        DocFormat::Ods => formats::odf::sheets::load(bytes),
        DocFormat::Csv => {
            let mut loaded = formats::csv::load(bytes)?;
            // See `made_here`: a CSV is this app's when it writes back as it is.
            let again = write_caught(&loaded.source, &Pictures::new(), format);
            if !again.is_ok_and(|again| again == bytes) {
                loaded.made_here = false;
                loaded.left_out.insert(
                    0,
                    "how it was written out (its separators, quoting and how its numbers and \
                     dates were spelled)"
                        .into(),
                );
            }
            Ok(loaded)
        }
        other => Err(ParseError(format!(
            "{} cannot be changed here: only Word, PowerPoint and Excel files, their \
             OpenDocument kin, PDFs made here, web pages, Markdown, text and CSV can",
            other.phrase()
        ))),
    }
}

/// The largest file `jatayu_service::documents::ToolDocuments` reads to tell
/// whether this app made it; a larger one is taken as not made here.
pub const MADE_HERE_READ_CAP: u64 = 24 * 1024 * 1024;

/// Whether `bytes`, a file of `format`, says this app wrote it -- see
/// [`jatayu_core::documents::Documents::made_here`]. A PDF or a web page is
/// parsed to tell, so that is done in the parse worker where there is one,
/// as [`load`] is; the others are told from one small part, or from text.
pub fn made_here(format: DocFormat, bytes: &[u8]) -> bool {
    if matches!(format, DocFormat::Pdf | DocFormat::Html)
        && let Some(answer) = crate::worker::made_here(format, bytes)
    {
        return answer;
    }
    made_here_in_process(format, bytes)
}

/// [`made_here`], in this process: what the parse worker itself runs.
pub fn made_here_in_process(format: DocFormat, bytes: &[u8]) -> bool {
    let checked = catch_unwind(AssertUnwindSafe(|| match format {
        DocFormat::Docx | DocFormat::Pptx | DocFormat::Xlsx => package::ooxml_made_here(bytes),
        DocFormat::Odt | DocFormat::Odp | DocFormat::Ods => package::odf_made_here(bytes),
        DocFormat::Pdf => formats::pdf::make::made_here(bytes),
        DocFormat::Html => formats::html::make::made_here(bytes),
        DocFormat::Markdown | DocFormat::Text => plain_text_as_is(bytes),
        // A CSV keeps no mark of who wrote it, and one from elsewhere may
        // use semicolons, quote differently or hold what reads as a number
        // only to a spreadsheet: it is this app's when writing it again
        // gives back exactly what is there.
        DocFormat::Csv => load_in_process(format, bytes).is_ok_and(|loaded| loaded.made_here),
        _ => false,
    }));
    checked.unwrap_or(false)
}

/// A Markdown or plain text file as it is changed: its words, as they are.
fn plain_text(bytes: &[u8]) -> Loaded {
    let as_is = plain_text_as_is(bytes);
    let text = if as_is || encoding_rs::Encoding::for_bom(bytes).is_some() {
        formats::decode(bytes, false)
    } else {
        // Not UTF-8, and nothing in it says what it is: most often Windows'
        // Western European, which keeps the "è" of "crème" where reading it
        // as UTF-8 would leave a mark that says something was lost.
        encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes).0.into_owned()
    };
    Loaded {
        source: Source::Text(TextDoc {
            title: String::new(),
            body: TextBody::Markdown(text),
            paper: Default::default(),
        }),
        pictures: Pictures::new(),
        made_here: as_is,
        left_out: if as_is {
            Vec::new()
        } else {
            vec!["how its letters were encoded (it is written again as UTF-8)".into()]
        },
    }
}

/// Whether a Markdown or plain text file is written again exactly as it is:
/// UTF-8 with no byte order mark, which is how it is written. Another
/// encoding is the person's choice, and is not changed without asking them.
fn plain_text_as_is(bytes: &[u8]) -> bool {
    !bytes.starts_with(b"\xEF\xBB\xBF") && std::str::from_utf8(bytes).is_ok()
}

/// Every picture in `pictures` made ready to put in a file -- see the
/// module doc. One that cannot be read is left out, and one already as it
/// would be made is kept as it is ([`already_ready`]).
pub fn ready_pictures(pictures: &Pictures) -> Pictures {
    pictures
        .iter()
        .filter_map(|(key, picture)| {
            if let Some(ready) = already_ready(&picture.bytes) {
                return Some((key.clone(), ready));
            }
            match crate::imaging::prepare_within(&picture.bytes, PICTURE_SIDE) {
                Ok(ready) => Some((
                    key.clone(),
                    Picture {
                        mime: ready.mime.to_string(),
                        bytes: ready.bytes,
                        width: ready.width,
                        height: ready.height,
                    },
                )),
                Err(e) => {
                    tracing::debug!(key, error = %e.message, "making: a picture was left out");
                    None
                }
            }
        })
        .collect()
}

/// `bytes` as they are, if they are what [`ready_pictures`] would make of
/// them: a PNG or JPEG no larger than [`PICTURE_SIDE`] that carries nothing
/// but its pixels (so nothing turns it, and nothing says where it was
/// taken). A picture read back from a file made here is one; made again,
/// a JPEG would lose a little more each time the file was changed.
fn already_ready(bytes: &[u8]) -> Option<Picture> {
    if bytes.len() > crate::imaging::MAX_BYTES {
        return None;
    }
    let mime = match jatayu_core::media::sniff_mime(bytes) {
        "image/png" if png_is_bare(bytes) => "image/png",
        "image/jpeg" if jpeg_is_bare(bytes) => "image/jpeg",
        _ => return None,
    };
    let (width, height) = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()?;
    if width == 0 || height == 0 || width.max(height) > PICTURE_SIDE {
        return None;
    }
    Some(Picture { mime: mime.to_string(), bytes: bytes.to_vec(), width, height })
}

/// Whether a PNG holds only what draws it: no text, no EXIF, no time, no
/// animation.
fn png_is_bare(bytes: &[u8]) -> bool {
    const DRAWS: [&[u8; 4]; 11] = [
        b"IHDR", b"PLTE", b"tRNS", b"IDAT", b"IEND", b"sRGB", b"gAMA", b"cHRM", b"pHYs", b"bKGD",
        b"sBIT",
    ];
    if bytes.get(..8) != Some(b"\x89PNG\r\n\x1a\n".as_slice()) {
        return false;
    }
    let mut at = 8usize;
    loop {
        let (Some(len), Some(kind)) = (bytes.get(at..at + 4), bytes.get(at + 4..at + 8)) else {
            return false;
        };
        if !DRAWS.iter().any(|draws| draws.as_slice() == kind) {
            return false;
        }
        if kind == b"IEND" {
            return true;
        }
        let len = u32::from_be_bytes([len[0], len[1], len[2], len[3]]) as usize;
        match len.checked_add(12).and_then(|chunk| at.checked_add(chunk)) {
            Some(next) => at = next,
            None => return false,
        }
    }
}

/// Whether a JPEG holds only what draws it before its picture starts: its
/// JFIF and Adobe headers and its tables, and no EXIF, XMP, profile or
/// comment.
fn jpeg_is_bare(bytes: &[u8]) -> bool {
    if bytes.get(..2) != Some([0xFF, 0xD8].as_slice()) {
        return false;
    }
    let mut at = 2usize;
    loop {
        let (Some(&0xFF), Some(&marker)) = (bytes.get(at), bytes.get(at + 1)) else {
            return false;
        };
        match marker {
            // Padding before a marker.
            0xFF => {
                at += 1;
                continue;
            }
            // The picture itself starts.
            0xDA => return true,
            // JFIF and Adobe's colour header.
            0xE0 | 0xEE => {}
            // Every other application segment, and comments.
            0xE1..=0xEF | 0xFE => return false,
            _ => {}
        }
        let Some(len) = bytes.get(at + 2..at + 4) else { return false };
        at += 2 + u16::from_be_bytes([len[0], len[1]]) as usize;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use jatayu_core::authoring::{Cell, CellValue, Sheet, Workbook};

    use super::*;

    /// Where no browser is: nothing these tests write is a PDF.
    pub(crate) struct NoPrinter;

    impl PdfPrinter for NoPrinter {
        fn print<'a>(
            &'a self,
            _page: &'a str,
            _print: &'a crate::Print,
        ) -> futures::future::BoxFuture<'a, Result<Vec<u8>, String>> {
            Box::pin(async { Err("nothing here prints".to_string()) })
        }
    }

    /// [`super::write`] with [`NoPrinter`].
    fn write(
        source: &Source,
        pictures: &Pictures,
        format: DocFormat,
    ) -> Result<Vec<u8>, WriteError> {
        super::write(source, pictures, format, &NoPrinter)
    }

    fn book() -> Source {
        Source::Sheets(Workbook {
            sheets: vec![Sheet {
                name: "Sheet1".into(),
                columns: vec![],
                rows: vec![
                    vec![
                        Cell::new(CellValue::Text("Item".into())),
                        Cell::new(CellValue::Text("Cost".into())),
                    ],
                    vec![
                        Cell::new(CellValue::Text("Rent".into())),
                        Cell::new(CellValue::Number(1200.0)),
                    ],
                ],
                header: true,
            }],
        })
    }

    #[test]
    fn a_csv_is_made_here_when_it_writes_back_as_it_is() {
        let ours = write(&book(), &Pictures::new(), DocFormat::Csv).unwrap();
        assert!(made_here(DocFormat::Csv, &ours));
        let loaded = load(DocFormat::Csv, &ours).unwrap();
        assert!(loaded.made_here);
        assert!(loaded.left_out.is_empty(), "{:?}", loaded.left_out);
    }

    #[test]
    fn a_csv_that_would_be_written_differently_is_not_and_says_why() {
        for theirs in [
            "Item;Cost\nRent;1200\n",
            "Item,Cost\nRent,1200\n",
            "\"Item\",\"Cost\"\n\"Rent\",\"1200\"\n",
        ] {
            assert!(!made_here(DocFormat::Csv, theirs.as_bytes()), "{theirs:?}");
            let loaded = load(DocFormat::Csv, theirs.as_bytes()).unwrap();
            assert!(!loaded.made_here, "{theirs:?}");
            assert!(loaded.left_out[0].contains("separators"), "{:?}", loaded.left_out);
        }
    }

    #[test]
    fn a_loaded_file_crosses_to_the_worker_and_back_whole() {
        let loaded = Loaded {
            source: book(),
            pictures: Pictures::from([
                (
                    "picture:1".to_string(),
                    Picture { mime: "image/png".into(), bytes: vec![1, 2, 3], width: 4, height: 5 },
                ),
                (
                    "picture:2".to_string(),
                    Picture { mime: "image/jpeg".into(), bytes: vec![9; 10], width: 6, height: 7 },
                ),
            ]),
            made_here: false,
            left_out: vec!["charts".into()],
        };
        let (header, payload) = to_wire(&loaded).unwrap();
        assert_eq!(from_wire(&header, &payload), Some(loaded));
        // A payload that does not add up is nothing.
        assert_eq!(from_wire(&header, &payload[..payload.len() - 1]), None);
        let mut longer = payload.clone();
        longer.push(0);
        assert_eq!(from_wire(&header, &longer), None);
    }

    #[test]
    fn text_in_another_encoding_is_read_as_it_is_and_not_called_ours() {
        let latin1 = b"cr\xE8me br\xFBl\xE9e\n";
        let loaded = load(DocFormat::Text, latin1).unwrap();
        let Source::Text(doc) = &loaded.source else { panic!("a text file is a document") };
        assert_eq!(doc.body, TextBody::Markdown("cr\u{e8}me br\u{fb}l\u{e9}e\n".into()));
        assert!(!loaded.made_here);
        assert!(loaded.left_out[0].contains("encoded"));
        assert!(!made_here(DocFormat::Text, latin1));
        assert!(!made_here(DocFormat::Markdown, b"\xEF\xBB\xBF# Title\n"));
        assert!(made_here(DocFormat::Markdown, "# Cr\u{e8}me\n".as_bytes()));
    }

    #[test]
    fn a_picture_made_ready_once_is_kept_as_it_is_after() {
        let mut photo = image::RgbImage::new(300, 200);
        for (x, y, pixel) in photo.enumerate_pixels_mut() {
            *pixel = image::Rgb([(x % 251) as u8, (y % 241) as u8, ((x * y) % 239) as u8]);
        }
        let mut jpeg = Vec::new();
        image::DynamicImage::ImageRgb8(photo)
            .write_to(&mut std::io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg)
            .unwrap();
        // EXIF straight after the start: not bare, so it is made again.
        let mut with_exif = vec![0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x08];
        with_exif.extend_from_slice(b"Exif\0\0");
        with_exif.extend_from_slice(&jpeg[2..]);
        let given = |bytes: Vec<u8>| {
            let picture = Picture { mime: "image/jpeg".into(), bytes, width: 0, height: 0 };
            Pictures::from([("files:a".to_string(), picture)])
        };
        let once = ready_pictures(&given(with_exif.clone()));
        let once = &once["files:a"];
        assert_ne!(once.bytes, with_exif, "what says where it was taken is taken out");
        assert_eq!((once.width, once.height), (300, 200));
        let twice = ready_pictures(&given(once.bytes.clone()));
        assert_eq!(twice["files:a"], *once, "and then it is kept as it is");
        // A PNG with words in it is made again; one without is kept.
        let png = once_png();
        assert!(png_is_bare(&png));
        let mut with_text = png[..33].to_vec();
        with_text.extend_from_slice(&[0, 0, 0, 1]);
        with_text.extend_from_slice(b"tEXtx");
        with_text.extend_from_slice(&[0, 0, 0, 0]);
        with_text.extend_from_slice(&png[33..]);
        assert!(!png_is_bare(&with_text));
    }

    fn once_png() -> Vec<u8> {
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(image::RgbaImage::new(4, 3))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        png
    }

    #[test]
    fn a_table_too_large_for_where_it_goes_is_refused_not_cut() {
        let table = |rows: usize, columns: usize| {
            let line = |cell: &str| format!("|{}\n", format!(" {cell} |").repeat(columns));
            let mut text = line("h") + &"|---".repeat(columns) + "|\n";
            for _ in 0..rows {
                text += &line("v");
            }
            text
        };
        let doc = |body: String| {
            Source::Text(TextDoc {
                title: "T".into(),
                body: TextBody::Markdown(body),
                paper: Default::default(),
            })
        };
        let err = write(&doc(table(2, 64)), &Pictures::new(), DocFormat::Docx).unwrap_err();
        assert!(err.0.contains("at most 63 columns"), "{}", err.0);
        assert!(write(&doc(table(2, 63)), &Pictures::new(), DocFormat::Docx).is_ok());
        assert!(write(&doc(table(2, 64)), &Pictures::new(), DocFormat::Odt).is_ok());
        let deck = |body: String| {
            Source::Slides(jatayu_core::authoring::Deck {
                slides: vec![jatayu_core::authoring::Slide { body, ..Default::default() }],
                ..Default::default()
            })
        };
        for format in [DocFormat::Pptx, DocFormat::Odp] {
            let err = write(&deck(table(101, 2)), &Pictures::new(), format).unwrap_err();
            assert!(err.0.contains("101 rows"), "{}", err.0);
            assert!(write(&deck(table(100, 30)), &Pictures::new(), format).is_ok());
        }
    }

    #[test]
    fn markdown_is_kept_as_it_is_given() {
        let doc = Source::Text(TextDoc {
            title: "Ignored".into(),
            body: TextBody::Markdown("# Hi\n\n* a\n* b\n".into()),
            paper: Default::default(),
        });
        let bytes = write(&doc, &Pictures::new(), DocFormat::Markdown).unwrap();
        assert_eq!(bytes, b"# Hi\n\n* a\n* b\n");
        assert!(made_here(DocFormat::Markdown, &bytes));
    }
}
