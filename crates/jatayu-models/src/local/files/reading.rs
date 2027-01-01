//! What reads the words on a screen: its entry, and where its files are. See
//! `crate::reading`.

use super::download::is_installed;
use super::{ModelFile, ModelKind, ModelSpec, Source, spec};
use std::path::PathBuf;

/// The screen reader's id in the catalogue and on the wire.
pub const SCREEN_READER_ID: &str = "screenReader";

const FINDS: &str = "finds.onnx";
const READS: &str = "reads.onnx";
const LETTERS: &str = "reads.yml";

/// PP-OCRv6 (PaddlePaddle, Apache-2.0): the smallest of the models that find
/// lines, and the middle one that reads them, whose mistakes are a tenth of
/// the smallest's. The list of letters is the publisher's own beside it.
pub(super) const SCREEN_READER: ModelSpec = ModelSpec {
    id: SCREEN_READER_ID,
    kind: ModelKind::Screen,
    name: "Reading the screen (PP-OCRv6)",
    description: "Reads the words in a window, on this computer, so Jatayu can go to a name in it. Downloads the first time you let it go places in an app.",
    languages: "Latin letters, Chinese and Japanese",
    sources: &[
        Source::File {
            url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_tiny_det_onnx/resolve/2ba1506c0380b8f0b03dd142459aac66d4421f6c/inference.onnx",
            file: ModelFile {
                dest: FINDS,
                sha256: "193bab7a04fca699a6c82e6abb5b81bdb28177f0abd4062552b04908dafb19f8",
                bytes: 1_780_590,
            },
        },
        Source::File {
            url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec_onnx/resolve/b8f84f0b80c529de40b4fbb3544b84fa7233a513/inference.onnx",
            file: ModelFile {
                dest: READS,
                sha256: "5435fd747c9e0efe15a96d0b378d5bd157e9492ed8fd80edf08f30d02fa24634",
                bytes: 21_159_378,
            },
        },
        Source::File {
            url: "https://huggingface.co/PaddlePaddle/PP-OCRv6_small_rec_onnx/resolve/b8f84f0b80c529de40b4fbb3544b84fa7233a513/inference.yml",
            file: ModelFile {
                dest: LETTERS,
                sha256: "ab078671bb49f06228eadccd34f1bb501e157f7a047095ffb943ba81512c77d1",
                bytes: 150_579,
            },
        },
    ],
};

/// Where the screen reader's files are, once downloaded and checked.
pub struct ScreenReaderPaths {
    /// Marks where the lines are.
    pub finds: PathBuf,
    /// Reads one.
    pub reads: PathBuf,
    /// The letters it knows.
    pub letters: PathBuf,
}

pub fn screen_reader_paths() -> Option<ScreenReaderPaths> {
    let spec = spec(SCREEN_READER_ID)?;
    is_installed(spec).then(|| {
        let dir = spec.dir();
        ScreenReaderPaths {
            finds: dir.join(FINDS),
            reads: dir.join(READS),
            letters: dir.join(LETTERS),
        }
    })
}
