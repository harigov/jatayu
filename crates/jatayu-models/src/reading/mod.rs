//! The words in a picture of a screen, and where each of them is.
//!
//! Going to a place by name (`docs/plans/going-places.md`) has to find a
//! name in a list and know that it is the one at the top of the window
//! afterwards. Few applications tell assistive technology what they show, so
//! it is read off the picture, here, and no picture leaves for it.
//!
//! Two small models do it, run by `rten`, which is plain Rust: one marks where
//! there is writing, the other reads each line of it. Both are PaddleOCR's
//! (PP-OCRv6, Apache-2.0), fetched once, 23 MB, when somebody first lets
//! Jatayu go places in an application ([`download`]). They read Latin letters,
//! Chinese and Japanese, and no Indian script.
//!
//! A line read off a screen can be wrong by a letter, and an icon in front of
//! it often becomes a stray one. What to make of that is
//! `jatayu_core::going`'s.

mod lines;

use std::path::Path;
use std::sync::{Arc, Mutex};

use image::RgbImage;
use rten::{Model, ModelOptions};

use crate::error::{CommandError, CommandResult};
use crate::local::files::{self, SCREEN_READER_ID, ScreenReaderPaths};

/// A line of writing and where it is, in the picture's pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The two models, loaded.
pub struct Reader {
    finds: Model,
    reads: Model,
    letters: Vec<String>,
}

impl Reader {
    /// The downloaded models, loaded the first time they are asked for and
    /// kept. `None` until they have been downloaded: see [`download`].
    pub fn installed() -> Option<CommandResult<Arc<Reader>>> {
        static LOADED: Mutex<Option<Arc<Reader>>> = Mutex::new(None);
        let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(reader) = &*loaded {
            return Some(Ok(reader.clone()));
        }
        let paths = files::screen_reader_paths()?;
        Some(Reader::load(&paths).map(|reader| loaded.insert(Arc::new(reader)).clone()))
    }

    pub fn load(paths: &ScreenReaderPaths) -> CommandResult<Reader> {
        let model = |path: &Path| {
            let mut options = ModelOptions::with_all_ops();
            options.prepack_weights(true);
            options.load_file(path).map_err(failed)
        };
        let letters = std::fs::read_to_string(&paths.letters).map_err(failed)?;
        let letters = lines::letters(&letters);
        if letters.is_empty() {
            return Err(failed("its list of letters is empty"));
        }
        Ok(Reader { finds: model(&paths.finds)?, reads: model(&paths.reads)?, letters })
    }

    /// Every line of writing in `picture`, from the top down. Blocking, and a
    /// third of a second or so for a whole screen.
    pub fn read(&self, picture: &RgbImage) -> CommandResult<Vec<Line>> {
        let boxes = lines::find(&self.finds, picture).map_err(failed)?;
        let texts = lines::read(&self.reads, &self.letters, picture, &boxes).map_err(failed)?;
        let mut lines: Vec<Line> = boxes
            .iter()
            .zip(texts)
            .filter(|(_, text)| !text.is_empty())
            .map(|(b, text)| Line {
                text,
                x: b.x as f32,
                y: b.y as f32,
                width: b.width as f32,
                height: b.height as f32,
            })
            .collect();
        lines.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
        Ok(lines)
    }
}

/// Whether the models have been downloaded.
pub fn is_here() -> bool {
    files::screen_reader_paths().is_some()
}

/// Have the models here, waiting for the download if there is one to do.
/// Call it on a runtime.
pub async fn download() -> CommandResult<()> {
    if files::screen_reader_paths().is_some() {
        return Ok(());
    }
    files::start_download(SCREEN_READER_ID).map_err(failed)?;
    while files::progress(SCREEN_READER_ID).is_some() {
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
    if files::screen_reader_paths().is_some() {
        return Ok(());
    }
    let why = files::last_error(SCREEN_READER_ID).unwrap_or_else(|| "it stopped".into());
    Err(CommandError::new(
        "screen_reader",
        format!("What reads the words on the screen could not be downloaded: {why}"),
    ))
}

fn failed(error: impl std::fmt::Display) -> CommandError {
    CommandError::new(
        "screen_reader",
        format!("The words on the screen could not be read: {error}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The real models on a real picture, which a checkout has neither of:
    /// `JATAYU_READ_MODELS` is the directory the models are in and
    /// `JATAYU_READ_PICTURE` the picture.
    #[test]
    #[ignore = "needs the downloaded models"]
    fn a_real_picture_is_read() {
        let dir = std::path::PathBuf::from(std::env::var_os("JATAYU_READ_MODELS").unwrap());
        let reader = Reader::load(&ScreenReaderPaths {
            finds: dir.join("finds.onnx"),
            reads: dir.join("reads.onnx"),
            letters: dir.join("reads.yml"),
        })
        .unwrap();
        let picture = std::env::var_os("JATAYU_READ_PICTURE").unwrap();
        let picture = image::open(picture).unwrap().into_rgb8();
        for _ in 0..2 {
            let began = std::time::Instant::now();
            let lines = reader.read(&picture).unwrap();
            eprintln!("{} lines in {:?}", lines.len(), began.elapsed());
            for line in lines {
                eprintln!(
                    "{:5} {:5} {:4}x{:3} {}",
                    line.x, line.y, line.width, line.height, line.text
                );
            }
        }
    }
}
