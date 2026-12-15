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
use std::sync::Arc;

use jatayu_core::Vault;
use jatayu_core::authoring::{Loaded, Picture, Pictures, Source, TextBody, TextDoc};
use jatayu_core::documents::DocFormat;
use jatayu_core::files::FileEntry;

use super::formats::{self, ParseError, WriteError, markdown, package};

/// The longest side of a picture put in a file, in pixels: sharp on a
/// printed page at its full width, and a slide's at its full height.
pub const PICTURE_SIDE: u32 = 2000;

/// `source` written as `format`. A PDF needs a runtime to print on and a
/// browser to print with; everything else is written here and now.
pub fn write(
    source: &Source,
    pictures: &Pictures,
    format: DocFormat,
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
        return runtime.block_on(formats::pdf::make::write(source, pictures));
    }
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
            DocFormat::Pptx => formats::pptx::write(deck, pictures),
            DocFormat::Odp => formats::odf::slides::write(deck, pictures),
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
                DocFormat::Docx => formats::docx::write(doc, &blocks, pictures),
                DocFormat::Odt => formats::odf::text::write(doc, &blocks, pictures),
                DocFormat::Html => {
                    formats::html::make::write(doc, &blocks, pictures).map(String::into_bytes)
                }
                _ => Err(not_written(format)),
            }
        }
    }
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
/// (`crate::infer::parse`). The file may be somebody else's, made to make a
/// reader run away with memory, loop or overflow its stack, and that is to
/// cost a worker, not the process holding the vault's key.
pub fn load(format: DocFormat, bytes: &[u8]) -> Result<Loaded, ParseError> {
    if bytes.len() as u64 > formats::MAX_DOCUMENT_BYTES {
        return Err(ParseError("This document is too large to be changed.".into()));
    }
    // Plain text needs no reader to be kept away from.
    if !matches!(format, DocFormat::Markdown | DocFormat::Text)
        && let Some(answer) = crate::infer::parse::load(format, bytes)
    {
        return answer;
    }
    load_in_process(format, bytes)
}

/// [`load`], in this process: what the parse worker itself runs, and what
/// runs where there is no worker.
pub(crate) fn load_in_process(format: DocFormat, bytes: &[u8]) -> Result<Loaded, ParseError> {
    if bytes.len() as u64 > formats::MAX_DOCUMENT_BYTES {
        return Err(ParseError("This document is too large to be changed.".into()));
    }
    let loaded = catch_unwind(AssertUnwindSafe(|| load_here(format, bytes)));
    loaded.unwrap_or_else(|_| Err(ParseError(formats::UNREADABLE.into())))
}

/// A [`Loaded`] as the parse worker hands it back: what it is in a header,
/// and its source as JSON followed by its pictures' bytes in a payload.
/// `None` when the source cannot be put in JSON.
pub(crate) fn to_wire(loaded: &Loaded) -> Option<(serde_json::Value, Vec<u8>)> {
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
pub(crate) fn from_wire(header: &serde_json::Value, payload: &[u8]) -> Option<Loaded> {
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
        DocFormat::Markdown | DocFormat::Text => Ok(Loaded {
            source: Source::Text(TextDoc {
                title: String::new(),
                body: TextBody::Markdown(formats::decode(bytes, false)),
                paper: Default::default(),
            }),
            pictures: Pictures::new(),
            made_here: true,
            left_out: Vec::new(),
        }),
        DocFormat::Pptx => formats::pptx::load(bytes),
        DocFormat::Odp => formats::odf::slides::load(bytes),
        DocFormat::Xlsx => formats::xlsx::load(bytes),
        DocFormat::Ods => formats::odf::sheets::load(bytes),
        DocFormat::Csv => {
            let mut loaded = formats::csv::load(bytes)?;
            // See `made_here`: a CSV is this app's when it writes back as it is.
            let again = write(&loaded.source, &Pictures::new(), format);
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

/// The largest file [`crate::documents::ToolDocuments`] reads to tell
/// whether this app made it; a larger one is taken as not made here.
pub(crate) const MADE_HERE_READ_CAP: u64 = 24 * 1024 * 1024;

/// Whether `bytes`, a file of `format`, says this app wrote it -- see
/// [`jatayu_core::documents::Documents::made_here`]. A PDF or a web page is
/// parsed to tell, so that is done in the parse worker where there is one,
/// as [`load`] is; the others are told from one small part, or from text.
pub fn made_here(format: DocFormat, bytes: &[u8]) -> bool {
    if matches!(format, DocFormat::Pdf | DocFormat::Html)
        && let Some(answer) = crate::infer::parse::made_here(format, bytes)
    {
        return answer;
    }
    made_here_in_process(format, bytes)
}

/// [`made_here`], in this process: what the parse worker itself runs.
pub(crate) fn made_here_in_process(format: DocFormat, bytes: &[u8]) -> bool {
    let checked = catch_unwind(AssertUnwindSafe(|| match format {
        DocFormat::Docx | DocFormat::Pptx | DocFormat::Xlsx => package::ooxml_made_here(bytes),
        DocFormat::Odt | DocFormat::Odp | DocFormat::Ods => package::odf_made_here(bytes),
        DocFormat::Pdf => formats::pdf::make::made_here(bytes),
        DocFormat::Html => formats::html::make::made_here(bytes),
        DocFormat::Markdown | DocFormat::Text => true,
        // A CSV keeps no mark of who wrote it, and one from elsewhere may
        // use semicolons, quote differently or hold what reads as a number
        // only to a spreadsheet: it is this app's when writing it again
        // gives back exactly what is there.
        DocFormat::Csv => load_in_process(format, bytes).is_ok_and(|loaded| loaded.made_here),
        _ => false,
    }));
    checked.unwrap_or(false)
}

/// Every picture in `pictures` made ready to put in a file -- see the
/// module doc. One that cannot be read is left out.
pub fn ready_pictures(pictures: &Pictures) -> Pictures {
    pictures
        .iter()
        .filter_map(|(key, picture)| {
            match crate::pictures::prepare_within(&picture.bytes, PICTURE_SIDE) {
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

/// `file`'s bytes and its format, for [`load`] and [`made_here`].
pub(crate) fn file_bytes(
    vault: &Arc<Vault>,
    file: &FileEntry,
) -> Result<(DocFormat, Vec<u8>), String> {
    let format = DocFormat::of_file(file)
        .ok_or_else(|| format!("{} is not a kind of file that can be changed here", file.name))?;
    let bytes = super::read_bytes(vault, file).map_err(|e| e.into_error().to_string())?;
    Ok((format, bytes))
}

#[cfg(test)]
mod tests {
    use jatayu_core::authoring::{Cell, CellValue, Sheet, Workbook};

    use super::*;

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
