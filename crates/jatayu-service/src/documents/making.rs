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
pub fn write(source: &Source, pictures: &Pictures, format: DocFormat) -> Result<Vec<u8>, WriteError> {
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

fn write_here(source: &Source, pictures: &Pictures, format: DocFormat) -> Result<Vec<u8>, WriteError> {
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

fn write_text(doc: &TextDoc, pictures: &Pictures, format: DocFormat) -> Result<Vec<u8>, WriteError> {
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

/// `bytes`, a file of `format`, read back into what it can be changed as.
pub fn load(format: DocFormat, bytes: &[u8]) -> Result<Loaded, ParseError> {
    if bytes.len() as u64 > formats::MAX_DOCUMENT_BYTES {
        return Err(ParseError("This document is too large to be changed.".into()));
    }
    let loaded = catch_unwind(AssertUnwindSafe(|| load_here(format, bytes)));
    loaded.unwrap_or_else(|_| Err(ParseError(formats::UNREADABLE.into())))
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
        DocFormat::Csv => formats::csv::load(bytes),
        other => Err(ParseError(format!(
            "{} cannot be changed here: only Word, PowerPoint and Excel files, their \
             OpenDocument kin, PDFs made here, web pages, Markdown, text and CSV can",
            other.phrase()
        ))),
    }
}

/// Whether `bytes`, a file of `format`, says this app wrote it -- see
/// [`jatayu_core::documents::Documents::made_here`].
pub fn made_here(format: DocFormat, bytes: &[u8]) -> bool {
    let checked = catch_unwind(AssertUnwindSafe(|| match format {
        DocFormat::Docx | DocFormat::Pptx | DocFormat::Xlsx => package::ooxml_made_here(bytes),
        DocFormat::Odt | DocFormat::Odp | DocFormat::Ods => package::odf_made_here(bytes),
        DocFormat::Pdf => formats::pdf::make::made_here(bytes),
        DocFormat::Html => formats::html::make::made_here(bytes),
        DocFormat::Markdown | DocFormat::Text | DocFormat::Csv => true,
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
pub(crate) fn file_bytes(vault: &Arc<Vault>, file: &FileEntry) -> Result<(DocFormat, Vec<u8>), String> {
    let format = DocFormat::of_file(file)
        .ok_or_else(|| format!("{} is not a kind of file that can be changed here", file.name))?;
    let bytes = super::read_bytes(vault, file).map_err(|e| e.into_error().to_string())?;
    Ok((format, bytes))
}
