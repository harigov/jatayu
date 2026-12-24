//! What listens to the microphone beside a recogniser: the two filters that
//! clean it, and the turn detector. Their entries, and where their files are.

use super::download::is_installed;
use super::{ModelFile, ModelKind, ModelSpec, Source, spec};
use std::path::PathBuf;

/// The microphone's two filters' ids in the catalogue and on the wire: see
/// `speech::cleanup` and the app's `microphone.rs`.
pub const VOICE_ISOLATION_ID: &str = "voiceIsolation";
pub const NOISE_FILTER_ID: &str = "noiseFilter";

/// The turn detector's id in the catalogue and on the wire: see
/// `speech::turn`.
pub const TURN_DETECTOR_ID: &str = "turnDetector";

pub(super) const VOICE_ISOLATION: ModelSpec = ModelSpec {
    id: VOICE_ISOLATION_ID,
    kind: ModelKind::Speech,
    name: "Voice isolation (VoxLock)",
    description: "Keeps your voice in the microphone and takes out other people talking over you.",
    languages: "Any",
    sources: VOICE_ISOLATION_SOURCES,
};

/// VoxLock, int8, as sherpa-onnx republishes it from its author's release
/// (github.com/arbazsiddiqui/voxlock, Apache-2.0): the enrolment model, run
/// once on the person's voice, and the model run over every chunk of the
/// microphone. The archive's test WAVs and README are left in it.
const VOICE_ISOLATION_SOURCES: &[Source] = &[Source::Archive {
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/speech-enhancement-models/sherpa-onnx-voxlock-int8.tar.bz2",
    sha256: "bcb947f9e8676d3e963f6048b0088505c84f0843bfdc88cb26dde3264d81570b",
    bytes: 72_508_647,
    members: &[
        (
            "sherpa-onnx-voxlock-int8/enroll.onnx",
            ModelFile {
                dest: "enroll.onnx",
                sha256: "5d06048c156bb8cd422d29848e6d38fb26a7b39f6f7fd92eccf2a6ed1ce003c6",
                bytes: 12_476_014,
            },
        ),
        (
            "sherpa-onnx-voxlock-int8/chunk_int8.onnx",
            ModelFile {
                dest: "chunk_int8.onnx",
                sha256: "df61a9d0062b0adbcf1182302b1eb8b815f15ac47ea4923e8e164c1aff64121d",
                bytes: 66_608_910,
            },
        ),
    ],
}];

pub(super) const NOISE_FILTER: ModelSpec = ModelSpec {
    id: NOISE_FILTER_ID,
    kind: ModelKind::Speech,
    name: "Noise filter (DPDFNet)",
    description: "Takes noise that comes and goes out of the microphone: a fan, dishes, a keyboard.",
    languages: "Any",
    sources: NOISE_FILTER_SOURCES,
};

/// DPDFNet's 16 kHz model with two dual-path blocks (Ceva, Apache-2.0), as
/// sherpa-onnx republishes it. `dpdfnet4` was no better on the one noisy
/// test clip, at twice the cost of a model that runs whenever a microphone
/// is open.
const NOISE_FILTER_SOURCES: &[Source] = &[Source::File {
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/speech-enhancement-models/dpdfnet2.onnx",
    file: ModelFile {
        dest: "dpdfnet2.onnx",
        sha256: "ce35d6025fc71df0ef10d1540e1b7916837bbfe5f6896deb744508d2cad487a9",
        bytes: 10_249_356,
    },
}];

pub(super) const TURN_DETECTOR: ModelSpec = ModelSpec {
    id: TURN_DETECTOR_ID,
    kind: ModelKind::Speech,
    name: "Turn detection (Smart Turn v3.2)",
    description: "Hears when you have finished speaking, so the assistant answers sooner and waits while you think. Downloaded by itself the first time you talk with the assistant.",
    languages: "English and 22 other languages",
    sources: TURN_DETECTOR_SOURCES,
};

/// Smart Turn v3.2 (Daily, BSD-2-Clause), the fp32 export: on Daily's own
/// test set a point more often right than the int8 one, for 24 MB more.
/// `speech::turn` reads the weights out of it by the names this one export
/// gave them, so the revision is pinned.
const TURN_DETECTOR_SOURCES: &[Source] = &[Source::File {
    url: "https://huggingface.co/pipecat-ai/smart-turn-v3/resolve/f766f81d3cfdf7737ac64aad813d91bbfd56bf93/smart-turn-v3.2-gpu.onnx",
    file: ModelFile {
        dest: TURN_DETECTOR_FILE,
        sha256: "ab8dc64b88713f90b571c15b714bd1330e6c883cad8763dacf65c9376dc539be",
        bytes: 32_411_198,
    },
}];

/// What the turn detector's one file is called inside its directory.
const TURN_DETECTOR_FILE: &str = "smart-turn-v3.2.onnx";

/// VoxLock's two files, present and checked.
pub fn voice_isolation_installed() -> bool {
    spec(VOICE_ISOLATION_ID).is_some_and(is_installed)
}

/// DPDFNet's file, present and checked.
pub fn noise_filter_installed() -> bool {
    spec(NOISE_FILTER_ID).is_some_and(is_installed)
}

/// Where VoxLock's files are, once [`voice_isolation_installed`].
pub struct VoiceIsolationPaths {
    pub enroll: PathBuf,
    pub chunk: PathBuf,
}

pub fn voice_isolation_paths() -> Option<VoiceIsolationPaths> {
    let spec = spec(VOICE_ISOLATION_ID)?;
    is_installed(spec).then(|| {
        let dir = spec.dir();
        VoiceIsolationPaths { enroll: dir.join("enroll.onnx"), chunk: dir.join("chunk_int8.onnx") }
    })
}

/// Where DPDFNet is, once [`noise_filter_installed`].
pub fn noise_filter_path() -> Option<PathBuf> {
    let spec = spec(NOISE_FILTER_ID)?;
    is_installed(spec).then(|| spec.dir().join("dpdfnet2.onnx"))
}

/// Where the turn detector is, once downloaded and checked.
pub fn turn_detector_path() -> Option<PathBuf> {
    let spec = spec(TURN_DETECTOR_ID)?;
    is_installed(spec).then(|| spec.dir().join(TURN_DETECTOR_FILE))
}
