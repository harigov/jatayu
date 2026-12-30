//! Listening: the speech kit every recogniser shares, and the local
//! recognisers. Their entries, and where their files are once installed.

use super::download::is_installed;
use super::tiny::{installed_packs, pack};
use super::{
    LLAMA_MMPROJ_FILE, LLAMA_MODEL_FILE, ModelFile, ModelKind, ModelSpec, Source, models_dir, spec,
};
use jatayu_core::meeting::LocalModel;
use std::path::PathBuf;

/// The speech kit's id in the catalogue and on the wire. See
/// `ui/src/lib/types.ts`'s `LocalModelInfo.id`.
pub const SPEECH_KIT_ID: &str = "speechKit";

pub(super) const SPEECH_KIT: ModelSpec = ModelSpec {
    id: SPEECH_KIT_ID,
    kind: ModelKind::Speech,
    name: "Speech kit",
    description: "Voice detection, speaker segmentation and speaker embeddings. Every recognizer below needs it, and it downloads once for all of them.",
    languages: "Any",
    sources: SPEECH_KIT_SOURCES,
};

const SPEECH_KIT_SOURCES: &[Source] = &[
    Source::File {
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.onnx",
        file: ModelFile {
            dest: "silero-vad.onnx",
            sha256: "9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6",
            bytes: 643_854,
        },
    },
    Source::Archive {
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-segmentation-models/sherpa-onnx-pyannote-segmentation-3-0.tar.bz2",
        sha256: "24615ee884c897d9d2ba09bb4d30da6bb1b15e685065962db5b02e76e4996488",
        bytes: 6_958_444,
        members: &[(
            "sherpa-onnx-pyannote-segmentation-3-0/model.onnx",
            ModelFile {
                dest: "segmentation.onnx",
                sha256: "220ad67ca923bef2fa91f2390c786097bf305bceb5e261d4af67b38e938e1079",
                bytes: 5_992_913,
            },
        )],
    },
    Source::File {
        url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/3dspeaker_speech_eres2net_sv_en_voxceleb_16k.onnx",
        file: ModelFile {
            dest: "speaker-embedding.onnx",
            sha256: "c4947caf150b8502fdd75bbe4089b971ab1ec42e90ee3ba547faca2cde44d9ee",
            bytes: 26_485_264,
        },
    },
];

pub(super) const PARAKEET_V3: ModelSpec = ModelSpec {
    id: "parakeetV3",
    kind: ModelKind::Speech,
    name: "Parakeet TDT 0.6B v3",
    description: "Several times faster than real time on a laptop CPU.",
    languages: "English and the major European languages",
    sources: PARAKEET_V3_SOURCES,
};

const PARAKEET_V3_SOURCES: &[Source] = &[Source::Archive {
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2",
    sha256: "1495e91b59d7fc53ddca91f3431758ec99f8fa253fdb0e1e851be0f72b14b0f9",
    bytes: 487_211_443,
    members: &[
        (
            "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/encoder.int8.onnx",
            ModelFile {
                dest: "encoder.int8.onnx",
                sha256: "1afbe69c1ffdabee94755f42e4daf1d93549131a3da11356bda84fcef0f2c479",
                bytes: 652_282_294,
            },
        ),
        (
            "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/decoder.int8.onnx",
            ModelFile {
                dest: "decoder.int8.onnx",
                sha256: "0222a86147299d4dee90edf95b6d13827edb42ad8b7c9cf0b2582f030937c0b5",
                bytes: 11_845_274,
            },
        ),
        (
            "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/joiner.int8.onnx",
            ModelFile {
                dest: "joiner.int8.onnx",
                sha256: "cbd02f3696e9944970111fb439d9c3fd365a80374565f13f2b9c7007d253fc98",
                bytes: 6_355_277,
            },
        ),
        (
            "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/tokens.txt",
            ModelFile {
                dest: "tokens.txt",
                sha256: "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d",
                bytes: 93_939,
            },
        ),
    ],
}];

pub(super) const WHISPER_TURBO: ModelSpec = ModelSpec {
    id: "whisperTurbo",
    kind: ModelKind::Speech,
    name: "Whisper large-v3-turbo",
    description: "Slower than Parakeet, and heavier, but understands far more languages.",
    languages: "Any language Whisper supports",
    sources: WHISPER_TURBO_SOURCES,
};

const WHISPER_TURBO_SOURCES: &[Source] = &[Source::Archive {
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-whisper-turbo.tar.bz2",
    sha256: "b11acbbcd660b44a8e0df33724feb5aaa709cf65668f2823d59f656312544f22",
    bytes: 563_790_207,
    members: &[
        (
            "sherpa-onnx-whisper-turbo/turbo-encoder.int8.onnx",
            ModelFile {
                dest: "turbo-encoder.int8.onnx",
                sha256: "b02dcdf54f348741e93fe732b67d933c8dcb6735655f710640143081db38878b",
                bytes: 674_716_297,
            },
        ),
        (
            "sherpa-onnx-whisper-turbo/turbo-decoder.int8.onnx",
            ModelFile {
                dest: "turbo-decoder.int8.onnx",
                sha256: "20accd02388482eb3a46bd615631adfdc85e1eb2c7db9ea3f02a40ffe6b81547",
                bytes: 361_080_764,
            },
        ),
        (
            "sherpa-onnx-whisper-turbo/turbo-tokens.txt",
            ModelFile {
                dest: "turbo-tokens.txt",
                sha256: "b34b360dbb493e781e479794586d661700670d65564001f23024971d1f2fa126",
                bytes: 816_730,
            },
        ),
    ],
}];

pub(super) const QWEN3_ASR_17B: ModelSpec = ModelSpec {
    id: "qwen3Asr17b",
    kind: ModelKind::Speech,
    name: "Qwen3-ASR 1.7B",
    description: "The most accurate here, best with accents such as Indian English. Quick on a graphics card, slower than Parakeet without one.",
    languages: "English, Chinese, Hindi and 27 other languages",
    sources: QWEN3_ASR_17B_SOURCES,
};

/// The Qwen3-ASR recognisers, from llama.cpp's own conversions
/// (`ggml-org/Qwen3-ASR-*-GGUF` on Hugging Face) of Qwen's Apache-2.0
/// weights, at the revision each repository had on the day they were
/// pinned. The SHA-256 is Hugging Face's LFS object id, checked against a
/// download. Both halves are 8-bit, the smallest llama.cpp publishes; the
/// language model is where the size goes.
const QWEN3_ASR_17B_SOURCES: &[Source] = &[
    Source::File {
        url: "https://huggingface.co/ggml-org/Qwen3-ASR-1.7B-GGUF/resolve/36a678687ba7d07a74ca70ccb0e36902e005fb80/Qwen3-ASR-1.7B-Q8_0.gguf",
        file: ModelFile {
            dest: LLAMA_MODEL_FILE,
            sha256: "58e22d0532d4eacaf034cfac17a6fed159f37c41390c710186783be439d1fc57",
            bytes: 2_165_034_944,
        },
    },
    Source::File {
        url: "https://huggingface.co/ggml-org/Qwen3-ASR-1.7B-GGUF/resolve/36a678687ba7d07a74ca70ccb0e36902e005fb80/mmproj-Qwen3-ASR-1.7B-Q8_0.gguf",
        file: ModelFile {
            dest: LLAMA_MMPROJ_FILE,
            sha256: "46c1d533af3f354ceb37ce855dbceff7da7fa7cf1e6a523df3b13440bd164c0d",
            bytes: 355_709_344,
        },
    },
];

pub(super) const QWEN3_ASR_06B: ModelSpec = ModelSpec {
    id: "qwen3Asr06b",
    kind: ModelKind::Speech,
    name: "Qwen3-ASR 0.6B",
    description: "A smaller Qwen3-ASR: about a third of the size and quicker, and less accurate.",
    languages: "English, Chinese, Hindi and 27 other languages",
    sources: QWEN3_ASR_06B_SOURCES,
};

const QWEN3_ASR_06B_SOURCES: &[Source] = &[
    Source::File {
        url: "https://huggingface.co/ggml-org/Qwen3-ASR-0.6B-GGUF/resolve/928ab958557df9aa2ef1c93e0e83c7ad0933fae2/Qwen3-ASR-0.6B-Q8_0.gguf",
        file: ModelFile {
            dest: LLAMA_MODEL_FILE,
            sha256: "bca259818b50ca7c4c05e9bdb35a5dc04fa039653a6d6f3f0f331f96f6aa1971",
            bytes: 804_749_248,
        },
    },
    Source::File {
        url: "https://huggingface.co/ggml-org/Qwen3-ASR-0.6B-GGUF/resolve/928ab958557df9aa2ef1c93e0e83c7ad0933fae2/mmproj-Qwen3-ASR-0.6B-Q8_0.gguf",
        file: ModelFile {
            dest: LLAMA_MMPROJ_FILE,
            sha256: "41a342b5e4c514e968cb756de6cd1b7be39eff43c44c57a2ef5fc6522e36603d",
            bytes: 214_392_480,
        },
    },
];

pub(super) const COHERE_NANO: ModelSpec = ModelSpec {
    id: "cohereNano",
    kind: ModelKind::Speech,
    name: "Cohere Transcribe Nano",
    description: "Small and accurate: close to the largest models here in about half a gigabyte. Quick on a graphics card.",
    languages: "English, Spanish, French, German and 10 other languages",
    sources: COHERE_NANO_SOURCES,
};

/// Cohere's recogniser, nano: llama.cpp's own conversion of Cohere's
/// Apache-2.0 weights, both halves 8-bit.
const COHERE_NANO_SOURCES: &[Source] = &[
    Source::File {
        url: "https://huggingface.co/ggml-org/cohere-transcribe-2.0-nano-GGUF/resolve/b136349f147af4160b079e667e00601eda37a4a8/cohere-transcribe-2.0-nano-Q8_0.gguf",
        file: ModelFile {
            dest: LLAMA_MODEL_FILE,
            sha256: "f74c2d3aad7fd4d21a35d4f073c52f773174f23f08e45714310defbc5ca711b7",
            bytes: 89_564_544,
        },
    },
    Source::File {
        url: "https://huggingface.co/ggml-org/cohere-transcribe-2.0-nano-GGUF/resolve/b136349f147af4160b079e667e00601eda37a4a8/mmproj-cohere-transcribe-2.0-nano-Q8_0.gguf",
        file: ModelFile {
            dest: LLAMA_MMPROJ_FILE,
            sha256: "8d63b09ac86cea21f190e35a3e7dabd0a1357499590fa9c7984c6e72c51ef90c",
            bytes: 383_457_888,
        },
    },
];

pub(super) const COHERE_LARGE: ModelSpec = ModelSpec {
    id: "cohereLarge",
    kind: ModelKind::Speech,
    name: "Cohere Transcribe",
    description: "The full-size Cohere recognizer: more accurate than Nano, and more than twice the size. Best on a graphics card.",
    languages: "English, Spanish, French, German and 10 other languages",
    sources: COHERE_LARGE_SOURCES,
};

/// The large one, 4-bit. llama.cpp's own conversion stops at 8-bit for the
/// audio encoder, where nearly all of the size is, so this is somebody
/// else's, of the same Apache-2.0 weights.
const COHERE_LARGE_SOURCES: &[Source] = &[
    Source::File {
        url: "https://huggingface.co/strangelab/Cohere-Transcribe-2.0-llama.cpp-GGUF-Q4/resolve/cf11facf6f5fc17fee4f6445ea92ae7d560a7d1d/cohere-transcribe-2.0-Q4_K_M.gguf",
        file: ModelFile {
            dest: LLAMA_MODEL_FILE,
            sha256: "17d2989a8e34ae64cc43a476fdd8c754be95facb701b35d820f8d371b2e65d3c",
            bytes: 94_622_048,
        },
    },
    Source::File {
        url: "https://huggingface.co/strangelab/Cohere-Transcribe-2.0-llama.cpp-GGUF-Q4/resolve/cf11facf6f5fc17fee4f6445ea92ae7d560a7d1d/mmproj-cohere-transcribe-2.0-Q4_K.gguf",
        file: ModelFile {
            dest: LLAMA_MMPROJ_FILE,
            sha256: "11ad9efb36a39ecde4a3ba43cd87c3cc777650c01bd0a38ee2320f978e7f3ec6",
            bytes: 1_118_844_288,
        },
    },
];

/// The VAD, segmentation and embedding models, all present and checked.
pub fn speech_kit_installed() -> bool {
    spec(SPEECH_KIT_ID).is_some_and(is_installed)
}

/// This recogniser's files, all present and checked -- for TinyASR, at least
/// one of its packs.
pub fn installed(model: LocalModel) -> bool {
    match model {
        LocalModel::TinyAsr => !installed_packs().is_empty(),
        _ => spec(model.id()).is_some_and(is_installed),
    }
}

/// Whether `model` can hear `language` with what is downloaded: [`installed`],
/// except that TinyASR needs a pack with that language. `None` is a language
/// still to be detected.
pub fn installed_for(model: LocalModel, language: Option<&str>) -> bool {
    match (model, language) {
        (LocalModel::TinyAsr, Some(language)) => {
            installed_packs().iter().any(|p| p.code_for(language).is_some())
        }
        _ => installed(model),
    }
}

/// The recogniser a catalogue id is the files of, or part of them: a
/// recogniser's own id, or one of TinyASR's packs'.
pub fn recogniser_of(id: &str) -> Option<LocalModel> {
    LocalModel::from_id(id).or_else(|| pack(id).map(|_| LocalModel::TinyAsr))
}

// ---------------------------------------------------------------------------
// Paths, for `speech::local` (feature `speech`) to load models from.
// Kept here rather than duplicated there, so the filenames a `Source`
// extracts to and the filenames a recogniser is pointed at cannot drift
// apart.
// ---------------------------------------------------------------------------

/// Where the speech kit's three files are, once [`speech_kit_installed`].
pub struct SpeechKitPaths {
    pub vad: PathBuf,
    pub segmentation: PathBuf,
    pub speaker_embedding: PathBuf,
}

pub fn speech_kit_paths() -> Option<SpeechKitPaths> {
    let spec = spec(SPEECH_KIT_ID)?;
    if !is_installed(spec) {
        return None;
    }
    let dir = spec.dir();
    Some(SpeechKitPaths {
        vad: dir.join("silero-vad.onnx"),
        segmentation: dir.join("segmentation.onnx"),
        speaker_embedding: dir.join("speaker-embedding.onnx"),
    })
}

/// Where a recogniser's files are, once [`installed`]. The local
/// recognisers are different model families -- a transducer, Whisper, an
/// audio language model, and TinyASR's packs -- so they are pointed at
/// differently; see
/// `speech::local::Recogniser`.
pub enum RecogniserPaths {
    Transducer {
        encoder: PathBuf,
        decoder: PathBuf,
        joiner: PathBuf,
        tokens: PathBuf,
    },
    Whisper {
        encoder: PathBuf,
        decoder: PathBuf,
        tokens: PathBuf,
    },
    /// A GGUF language model and the audio encoder that feeds it, for
    /// llama.cpp.
    Llama {
        model: PathBuf,
        mmproj: PathBuf,
    },
    /// TinyASR, whose files are its packs', each loaded when its language is
    /// first heard: see [`Pack::paths`](super::Pack::paths).
    Packs,
}

pub fn recogniser_paths(model: LocalModel) -> Option<RecogniserPaths> {
    if !installed(model) {
        return None;
    }
    let dir = models_dir().join(model.id());
    Some(match model {
        LocalModel::ParakeetV3 => RecogniserPaths::Transducer {
            encoder: dir.join("encoder.int8.onnx"),
            decoder: dir.join("decoder.int8.onnx"),
            joiner: dir.join("joiner.int8.onnx"),
            tokens: dir.join("tokens.txt"),
        },
        LocalModel::WhisperTurbo => RecogniserPaths::Whisper {
            encoder: dir.join("turbo-encoder.int8.onnx"),
            decoder: dir.join("turbo-decoder.int8.onnx"),
            tokens: dir.join("turbo-tokens.txt"),
        },
        LocalModel::Qwen3Asr17b
        | LocalModel::Qwen3Asr06b
        | LocalModel::CohereNano
        | LocalModel::CohereLarge => RecogniserPaths::Llama {
            model: dir.join(LLAMA_MODEL_FILE),
            mmproj: dir.join(LLAMA_MMPROJ_FILE),
        },
        LocalModel::TinyAsr => RecogniserPaths::Packs,
    })
}
