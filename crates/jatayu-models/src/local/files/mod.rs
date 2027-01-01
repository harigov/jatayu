//! The files of every model that runs on this computer: what can be
//! downloaded, where it goes, and whether it is there.
//!
//! Not behind the `speech` or `decisions` features: settings has to be able
//! to say what a build without them would need, and whether a model is
//! present is a question about files, not about sherpa-onnx or llama.cpp.
//! Keeping a loaded one in memory is [`super::resident`]'s business.
//!
//! # The catalogue
//!
//! Two kinds of model ([`ModelKind`]), one list.
//!
//! **Speech**, per `docs/plans/meeting-notes.md`'s "The libraries" and
//! "Models": [`SPEECH_KIT_ID`] (Silero VAD, pyannote `segmentation-3.0`, and
//! a small English speaker-embedding model -- shared by every recogniser and
//! needed from phase 2 on) and the local recognisers named by
//! [`LocalModel`](jatayu_core::meeting::LocalModel). Parakeet and Whisper are `.tar.bz2` archives holding files
//! this application does not want (Python export scripts, a licence file,
//! test WAVs); [`Source::Archive`] downloads the whole archive, checks *its*
//! hash, and extracts only the named members, each checked again on its own.
//! The two Qwen3-ASR recognisers are two GGUF files each, run by llama.cpp
//! as the decision models are. TinyASR is many models, one for each group of
//! languages ([`PACKS`]), each file published gzipped ([`Source::Gzip`]).
//!
//! **Decision**, per `docs/plans/mail-sorting.md`: the three
//! [`LocalDecisionModel`](jatayu_core::llm::LocalDecisionModel)s, each one GGUF file from llama.cpp's own
//! conversions, fetched from a fixed revision of its repository rather than
//! from whatever `main` says today.
//!
//! Every file is pinned by URL, byte count and SHA-256, checked by
//! downloading each one and hashing what arrived.
//!
//! # Where they live
//!
//! [`models_dir`] is the platform's data directory --
//! `jatayu_core::dirs::machine_data_dir`, the folder the default vault is in -- plus
//! `models/`. Models are neither secret nor per-vault, so they sit beside
//! vaults rather than inside one -- a vault backup must not silently grow by
//! 500 MB because a recogniser happened to be installed. Asked of the vault
//! crate rather than built here, so that the models folder and the vault
//! agree on where the machine's data lives.
//!
//! # Whether a model is installed
//!
//! [`installed`] and [`speech_kit_installed`] do not hash hundreds of
//! megabytes on every call. Each model's directory carries a marker file,
//! written once a download's every file has been checked against its pinned
//! SHA-256; after that, "installed" is a `stat` of each expected file against
//! the size the marker recorded, not a re-hash. A file that is missing, or
//! whose size has changed underneath the marker, is treated as not
//! installed -- the marker only ever speaks for a download this module
//! itself completed and verified.
//!
//! # Downloading
//!
//! [`start_download`] runs one model's download in the background, streaming
//! each source to `<dir>/<name>.partial` (or `<dir>/.partial-archive` for an
//! archive), checking its hash, and renaming it into place -- so a crash or a
//! cancel never leaves a half-written file where a finished one is expected.
//! [`progress`] reads `(done, total)` bytes while it runs; [`cancel_download`]
//! asks it to stop at the next chunk boundary; [`last_error`] remembers why a
//! download failed, until the next attempt starts. At most one download runs
//! per model at a time -- calling [`start_download`] again for a model
//! already downloading, or already installed, is a no-op.
//!
//! # The files here
//!
//! Each kind of model has a file with its entries and what answers for their
//! paths: `speech`, `tiny`, `filters`, `decision`, `voice`, `image` and
//! `reading`.
//! `download` is the engine that fetches any of them. A new model is an entry
//! in its kind's file and its place in [`CATALOGUE`]; TinyASR's packs are a
//! table of their own, which [`catalogue`] lists after it.

mod decision;
mod download;
mod filters;
mod image;
mod reading;
mod sd_cli;
mod speech;
mod tiny;
mod voice;

pub use self::decision::{decision_installed, decision_model_path};
pub use self::download::{
    Status, cancel_download, delete, last_error, progress, start_download, status,
};
pub use self::filters::{
    NOISE_FILTER_ID, TURN_DETECTOR_ID, VOICE_ISOLATION_ID, VoiceIsolationPaths,
    noise_filter_installed, noise_filter_path, turn_detector_path, voice_isolation_installed,
    voice_isolation_paths,
};
pub use self::image::{EngineArchive, ImageWeightPaths, SD_CLI_ID, image_paths, sd_cli_archive};
pub use self::reading::{SCREEN_READER_ID, ScreenReaderPaths, screen_reader_paths};
pub use self::speech::{
    RecogniserPaths, SPEECH_KIT_ID, SpeechKitPaths, installed, installed_for, recogniser_of,
    recogniser_paths, speech_kit_installed, speech_kit_paths,
};
pub use self::tiny::{PACKS, Pack, PackPaths, installed_packs, pack, pack_for};
pub use self::voice::{
    KokoroPaths, LlamaVoicePaths, PhononPaths, kokoro_paths, llama_voice_paths, phonon_paths,
    voice_installed,
};

use jatayu_core::meeting::LocalModel;
use jatayu_core::speech::LocalVoice;
use std::path::PathBuf;
use std::sync::OnceLock;

/// Where models are kept: the platform's data directory, beside vaults but
/// not in one. See this module's doc.
///
/// An engine worker (`crate::infer`) keeps them where the server it works for
/// says, which is what [`set_models_dir_override`] is for; nothing else sets
/// it, so everywhere else this is the data directory's `models`.
pub fn models_dir() -> PathBuf {
    match MODELS_DIR_OVERRIDE.get() {
        Some(dir) => dir.clone(),
        None => jatayu_core::dirs::machine_data_dir().join("models"),
    }
}

static MODELS_DIR_OVERRIDE: OnceLock<PathBuf> = OnceLock::new();

/// Take the models from `dir`, not the data directory. Only the engine
/// worker calls it, once, from what the server told it. A second call is
/// ignored.
#[cfg_attr(not(unix), allow(dead_code))]
pub fn set_models_dir_override(dir: PathBuf) {
    let _ = MODELS_DIR_OVERRIDE.set(dir);
}

/// One file this application ends up with, once a [`Source`] is downloaded
/// (and, for an archive, extracted).
#[derive(Debug, Clone, Copy)]
pub struct ModelFile {
    /// The filename this file is kept under, inside its model's directory.
    pub dest: &'static str,
    pub sha256: &'static str,
    pub bytes: u64,
}

/// One thing to fetch on the way to a model being installed.
#[derive(Debug, Clone, Copy)]
pub enum Source {
    /// Downloaded straight to `file.dest`.
    File { url: &'static str, file: ModelFile },
    /// A `.tar.bz2` downloaded once, hashed as a whole, and then a handful of
    /// its members extracted -- each hashed again on its own -- and the
    /// archive itself discarded. `members` pairs the *archive's* path for an
    /// entry with the [`ModelFile`] it becomes; extraction only ever writes
    /// [`ModelFile::dest`], which this module chose, so nothing in the
    /// archive's own paths -- however an entry there is spelled -- is ever
    /// used to name a file on disk. See `extract_members` in `download`.
    Archive {
        url: &'static str,
        sha256: &'static str,
        bytes: u64,
        members: &'static [(&'static str, ModelFile)],
    },
    /// One gzipped file, downloaded, hashed as it arrived, unpacked to
    /// `file.dest` and hashed again, and the download discarded.
    Gzip { url: &'static str, sha256: &'static str, bytes: u64, file: ModelFile },
}

impl Source {
    fn download_bytes(&self) -> u64 {
        match self {
            Source::File { file, .. } => file.bytes,
            Source::Archive { bytes, .. } | Source::Gzip { bytes, .. } => *bytes,
        }
    }
}

/// What a model is for -- which settings pane lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelKind {
    /// Listening: the speech kit and the recognisers, for meeting notes, the
    /// assistant's voice and whatever listens next.
    Speech,
    /// Sorting mail: the [`LocalDecisionModel`](jatayu_core::llm::LocalDecisionModel)s.
    Decision,
    /// The assistant's voice: the [`LocalVoice`](jatayu_core::speech::LocalVoice)s.
    Voice,
    /// A picture model, or the stable-diffusion.cpp binary that runs one.
    Image,
    /// Reading the words on the screen: see `crate::reading`.
    Screen,
}

/// One downloadable model: the speech kit, a recogniser, or a decision
/// model.
#[derive(Debug)]
pub struct ModelSpec {
    /// [`SPEECH_KIT_ID`], a
    /// [`LocalModel::id`](jatayu_core::meeting::LocalModel::id), or a
    /// [`LocalDecisionModel::id`](jatayu_core::llm::LocalDecisionModel::id).
    pub id: &'static str,
    pub kind: ModelKind,
    pub name: &'static str,
    pub description: &'static str,
    pub languages: &'static str,
    sources: &'static [Source],
}

impl ModelSpec {
    /// Total bytes downloaded to install this model -- an archive's own
    /// size, not the (smaller) sum of the files extracted from it, since
    /// that is what a progress bar is actually counting up to.
    pub fn bytes(&self) -> u64 {
        self.sources.iter().map(Source::download_bytes).sum()
    }

    pub fn dir(&self) -> PathBuf {
        models_dir().join(self.id)
    }

    fn files(&self) -> Vec<&ModelFile> {
        self.sources
            .iter()
            .flat_map(|s| match s {
                Source::File { file, .. } | Source::Gzip { file, .. } => vec![file],
                Source::Archive { members, .. } => members.iter().map(|(_, f)| f).collect(),
            })
            .collect()
    }
}

// ---------------------------------------------------------------------------
// The catalogue
//
// Every URL, byte count and SHA-256 in the files beside this one was checked
// by downloading the file and hashing what arrived. Byte counts are GitHub's
// own `content-length`; SHA-256 is this module's own hash of the bytes on
// disk, not a checksum file the publisher shipped (sherpa-onnx's release
// assets do not consistently ship one).
// ---------------------------------------------------------------------------

/// What the two files of a recogniser or voice llama.cpp runs are called
/// inside its directory: the language model, and the half that hears or speaks,
/// which llama.cpp calls a multimodal projector.
const LLAMA_MODEL_FILE: &str = "model.gguf";
const LLAMA_MMPROJ_FILE: &str = "mmproj.gguf";

/// Every downloadable model, in the order the settings panes list them.
pub static CATALOGUE: &[ModelSpec] = &[
    speech::SPEECH_KIT,
    speech::PARAKEET_V3,
    speech::WHISPER_TURBO,
    speech::QWEN3_ASR_17B,
    speech::QWEN3_ASR_06B,
    speech::COHERE_NANO,
    speech::COHERE_LARGE,
    filters::VOICE_ISOLATION,
    filters::NOISE_FILTER,
    filters::TURN_DETECTOR,
    decision::D3_LITE,
    decision::D3_NANO,
    decision::D3_MINI,
    voice::PHONON,
    voice::KOKORO,
    voice::CHATTERBOX_TURBO,
    voice::ZONOS_3_MINI,
    voice::CARAMEL_2,
    voice::MAYA_2,
    image::SD_CLI,
    image::FLUX2_KLEIN_Q4,
    image::Z_IMAGE_TURBO_Q4,
    reading::SCREEN_READER,
];

/// Everything that can be downloaded: [`CATALOGUE`], then TinyASR's packs.
pub fn catalogue() -> impl Iterator<Item = &'static ModelSpec> {
    CATALOGUE.iter().chain(PACKS.iter().map(|p| &p.spec))
}

pub fn spec(id: &str) -> Option<&'static ModelSpec> {
    catalogue().find(|s| s.id == id)
}

/// Whether this copy could run the recogniser or voice `id`: every one but
/// those on llama.cpp, which need the `decisions` feature too -- the desktop
/// app has it, the server does not. The rest stay listed in a copy without
/// `speech`, which still answers what one would need.
pub fn runs_here(id: &str) -> bool {
    let on_llama = LocalModel::from_id(id).is_some_and(|m| m.on_llama())
        || LocalVoice::from_id(id).is_some_and(LocalVoice::on_llama);
    cfg!(feature = "decisions") || !on_llama
}

/// Whether `id` is one of the small parts, which run beside the microphone or
/// the screen wherever the large models do: see [`crate::place`].
pub fn is_small_part(id: &str) -> bool {
    [SPEECH_KIT_ID, VOICE_ISOLATION_ID, NOISE_FILTER_ID, TURN_DETECTOR_ID, SCREEN_READER_ID]
        .contains(&id)
}

/// The models of one kind, in catalogue order.
pub fn catalogue_of(kind: ModelKind) -> impl Iterator<Item = &'static ModelSpec> {
    catalogue().filter(move |s| s.kind == kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_catalogue_id_is_unique_and_matches_local_model() {
        let mut seen = std::collections::HashSet::new();
        for spec in catalogue() {
            assert!(seen.insert(spec.id), "{} is declared twice", spec.id);
        }
        assert_eq!(LocalModel::ParakeetV3.id(), "parakeetV3");
        assert_eq!(LocalModel::WhisperTurbo.id(), "whisperTurbo");
        // TinyASR is downloaded by the pack, under the packs' own ids.
        for model in LocalModel::ALL.into_iter().filter(|m| *m != LocalModel::TinyAsr) {
            assert!(spec(model.id()).is_some(), "{} has no catalogue entry", model.as_str());
        }
        assert!(spec(LocalModel::TinyAsr.id()).is_none());
        assert!(PACKS.iter().all(|p| recogniser_of(p.id()) == Some(LocalModel::TinyAsr)));
    }

    /// The settings panes list the models in the catalogue's order.
    #[test]
    fn the_catalogue_lists_the_models_in_this_order() {
        let ids: Vec<&str> = CATALOGUE.iter().map(|s| s.id).collect();
        assert_eq!(
            ids,
            [
                "speechKit",
                "parakeetV3",
                "whisperTurbo",
                "qwen3Asr17b",
                "qwen3Asr06b",
                "cohereNano",
                "cohereLarge",
                "voiceIsolation",
                "noiseFilter",
                "turnDetector",
                "d3Lite",
                "d3Nano",
                "d3Mini",
                "phonon",
                "kokoro",
                "chatterboxTurbo",
                "zonos3Mini",
                "caramel2",
                "maya2",
                "sdCli",
                "flux2KleinQ4",
                "zImageTurboQ4",
                "screenReader",
            ]
        );
    }

    #[test]
    fn every_source_names_at_least_one_file_and_a_lowercase_hash() {
        for spec in catalogue() {
            if spec.sources.is_empty() {
                // Only the engine, and only where none is published.
                assert_eq!(spec.id, SD_CLI_ID, "{} has nothing to download", spec.id);
                continue;
            }
            assert!(!spec.files().is_empty(), "{} has no files", spec.id);
            assert!(spec.bytes() > 0, "{} has no size", spec.id);
            for file in spec.files() {
                assert_eq!(file.sha256.len(), 64, "{}'s hash is not 64 hex characters", file.dest);
                assert!(
                    file.sha256.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
                    "{}'s hash is not lowercase hex",
                    file.dest
                );
                assert!(file.bytes > 0, "{} has no size", file.dest);
            }
        }
    }
}
