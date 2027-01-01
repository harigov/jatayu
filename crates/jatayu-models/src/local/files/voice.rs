//! The assistant's voice: the [`LocalVoice`]s. Their entries, and where their
//! files are.

use super::download::is_installed;
use super::{LLAMA_MMPROJ_FILE, LLAMA_MODEL_FILE, ModelFile, ModelKind, ModelSpec, Source, spec};
use jatayu_core::speech::LocalVoice;
use std::path::PathBuf;

pub(super) const PHONON: ModelSpec = ModelSpec {
    id: "phonon",
    kind: ModelKind::Voice,
    name: "Phonon 31M",
    description: "Twenty-five natural voices that run on this computer, many times quicker than they speak.",
    languages: "English",
    sources: PHONON_SOURCES,
};

/// Gradium's Phonon 31M, English, at the revision `ptts` 0.7.1 names as its
/// default model, and its English speakers from Gradium's voice catalogue at
/// the revision `ptts` names for that -- see [`LocalVoice`] and
/// `jatayu_core::speech::PHONON_SPEAKERS`. The model's weights and the
/// voices are Apache-2.0. Only what the runtime reads is fetched: the
/// config, the tokenizer, the q8 weights (`ptts` keeps them quantized on a
/// CPU) and one embedding per speaker; the f32 and q4 weights, and the
/// voices that are characters rather than people, are left behind.
const PHONON_SOURCES: &[Source] = &[
    Source::File {
        url: "https://huggingface.co/gradium/phonon-31m-en/resolve/92741c5b07d085ff840e26fea8ce43110b87852f/config.json",
        file: ModelFile {
            dest: "config.json",
            sha256: "b5d0f88353638370d94035b7d73d7d6577c0554d78f8d7ecfd40490aae39ae85",
            bytes: 4_634,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-31m-en/resolve/92741c5b07d085ff840e26fea8ce43110b87852f/tokenizer.json",
        file: ModelFile {
            dest: "tokenizer.json",
            sha256: "691a00068fa7b989f2f3e5ae5daa2d1a5bb319f2d5360deafcfb19a8bb6e7936",
            bytes: 277_967,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-31m-en/resolve/92741c5b07d085ff840e26fea8ce43110b87852f/model.q8.gguf",
        file: ModelFile {
            dest: "model.q8.gguf",
            sha256: "a7d9aad2cd6dc66473f24a08bc6d2939030ef4d751ef82349361fbef3272dbae",
            bytes: 64_512_352,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/4SZHfMpw-p46Ywgs.safetensors",
        file: ModelFile {
            dest: "voice-harper.safetensors",
            sha256: "6b3da6e2d796a20c51af892c482bd6509fb88267a221aff83c870843dee2a123",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/vjFyp2BcCyTlUmYb.safetensors",
        file: ModelFile {
            dest: "voice-everly.safetensors",
            sha256: "958ea94da14f46dd48c7f64adac11ed2ad2aa45f7ccd165dfebab5272664402e",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/bXwrkHhURL1VFJdG.safetensors",
        file: ModelFile {
            dest: "voice-hadley.safetensors",
            sha256: "a879938aa9a2df0a8220bdadef88137929f71e887bd91e7db205bd5fa11661d2",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/nGzMHMPAWGaJFHOo.safetensors",
        file: ModelFile {
            dest: "voice-delia.safetensors",
            sha256: "a0c3dcb91b2247eca56536be9ae8e8becc1c807b1136c5fe101552d6a155b24a",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/NIWIOv5vTi5eRMj8.safetensors",
        file: ModelFile {
            dest: "voice-juniper.safetensors",
            sha256: "444378eb06b7c492b86e8fc7d13e4db1a3c0cf3e68891a960bf6f0a41a13ef35",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/NbpkqMVS3CJeq2j8.safetensors",
        file: ModelFile {
            dest: "voice-zoey.safetensors",
            sha256: "97c7f8c253413574406ab80dd23f49c3ebb2517163b00a9bf86b9c4cf43e7e23",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/d9XCyhjo4JhkHF1d.safetensors",
        file: ModelFile {
            dest: "voice-miles.safetensors",
            sha256: "eab20e4f159b48cfbc01b1885804e24f681f80e7a64f909182763a4e3361bee8",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/qIxlZ7Ei8KvWlyQH.safetensors",
        file: ModelFile {
            dest: "voice-preston.safetensors",
            sha256: "6e04b84d3ae8751b22bca0a4f63936f9cb648f4f2182b2d0788071ea1c0b68a1",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/0zLApsZfVLLNaEGl.safetensors",
        file: ModelFile {
            dest: "voice-trevor.safetensors",
            sha256: "dc1341c8937af5534e6bbcc5c0fc5e7c10312229b59061228074f93683fe2261",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/LMDIYE0Oa377Qh6Z.safetensors",
        file: ModelFile {
            dest: "voice-easton.safetensors",
            sha256: "45c582673cb20edb04ddcca2b5a8865ddfb0a82599efadb269021e87d20fbdd4",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/40QrMVgAxFiUnP9f.safetensors",
        file: ModelFile {
            dest: "voice-micah.safetensors",
            sha256: "0de1098d1051686a138d068e83ff09deb5053328bc74ec9541a1fdb90bfc24da",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/_6Aslh2DxfmnRLmP.safetensors",
        file: ModelFile {
            dest: "voice-russell.safetensors",
            sha256: "beae9e4030efce0a935fcb0f807dc0784d598bcaa87ad4aacb047436b1eaa411",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/6PWnV0Nq4wu7RVBT.safetensors",
        file: ModelFile {
            dest: "voice-maeve.safetensors",
            sha256: "56494ee67d533ad227ff0dfd0b1c13ff5aa91f1ad6e596e66c2986ba3005e844",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/gfP44RlHwr2kEwk7.safetensors",
        file: ModelFile {
            dest: "voice-bryony.safetensors",
            sha256: "bcc207a73b7885e45b49ab633d3377a10158292e3a7cef9cd6764ad107f1cb9b",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/gDT1nz7Ie36ZhL-C.safetensors",
        file: ModelFile {
            dest: "voice-imogen.safetensors",
            sha256: "1980ab3c35fa98a25b5f3b5e643fd852e14ca8a12a4a26b06aaf1abf2a8c68b1",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/uem82D50GRv2Dwma.safetensors",
        file: ModelFile {
            dest: "voice-pippa.safetensors",
            sha256: "d41a8f01d6e33450f1ce062d332914da10beee99e585dab531750706f187c48a",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/m9MxpY6IUGXtWp76.safetensors",
        file: ModelFile {
            dest: "voice-lottie.safetensors",
            sha256: "a906ebf17e43fded12b3d6bd077abb2df33bc86eff51c1beeb82e5d416527db3",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/GgfEkEJtxZR7gnpy.safetensors",
        file: ModelFile {
            dest: "voice-freya.safetensors",
            sha256: "eb3cd47418349e618408c16bea7153988b3ad04b41a6033039dd474a9a4dcd23",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/y9bQqIDnyxwqK01t.safetensors",
        file: ModelFile {
            dest: "voice-elodie-rose.safetensors",
            sha256: "21eade9d83b2e66b9364e1b6cd999a3a6704c000a71f27f34e05ace5cdfd58bb",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/zUCxzrOrugTSis03.safetensors",
        file: ModelFile {
            dest: "voice-edwin.safetensors",
            sha256: "ff1d0735b8b45710462b1d1f846da040f970c6eb62c7c2f36dbfb8e5bde74f1e",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/YyKcxPG7iIgS3jsK.safetensors",
        file: ModelFile {
            dest: "voice-hugh.safetensors",
            sha256: "3169d74b47a54d1eb15e4c243f56393abe9fe90c7e1c308ecf96ee67618b152a",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/JOW0vchyswkQUMDS.safetensors",
        file: ModelFile {
            dest: "voice-spencer.safetensors",
            sha256: "cc9ac1107b0ffce282374a19beb7bfa95847724e6b7afbac991b4ae4277d5e6d",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/dME3IWyZBvmh1n1q.safetensors",
        file: ModelFile {
            dest: "voice-toby.safetensors",
            sha256: "09ab315c7f4b72b4d71e66cb756184cedfb1f14d222d096e115bf95bfe7b29dc",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/Zn7g6NxLqXlJb7Qi.safetensors",
        file: ModelFile {
            dest: "voice-teddy.safetensors",
            sha256: "baea0ea9506f3237a5ebfc61afb7c72dbd189c5603b199ef42fbb00dbda379e0",
            bytes: 256_136,
        },
    },
    Source::File {
        url: "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3/voices/X6NceqF285Gr04gb.safetensors",
        file: ModelFile {
            dest: "voice-alfie.safetensors",
            sha256: "4de75497fff3030168e8aa6dca23ffeb332b1bc8c25d0bf3507ceadac953ae9c",
            bytes: 256_136,
        },
    },
];

pub(super) const KOKORO: ModelSpec = ModelSpec {
    id: "kokoro",
    kind: ModelKind::Voice,
    name: "Kokoro 82M",
    description: "Twenty-eight voices that run on this computer, a few times quicker than they speak. A larger download than Phonon, and slower.",
    languages: "English",
    sources: KOKORO_SOURCES,
};

/// hexgrad's Kokoro 82M v1.0, as sherpa-onnx packages it for its own runtime:
/// the full-precision model (the int8 one in the same release is less than
/// half as quick on a CPU), the table of speaker embeddings and the phoneme
/// vocabulary. The archive's lexicons, its espeak-ng data and its Chinese
/// dictionaries are left behind: English text is turned into phonemes here,
/// by `loqui-g2p` -- see `speech::synth::kokoro`. Model and voices are
/// Apache-2.0. The archive's hash is GitHub's own digest for the release
/// asset; each member's was taken from the files it unpacked to.
const KOKORO_SOURCES: &[Source] = &[Source::Archive {
    url: "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/kokoro-multi-lang-v1_0.tar.bz2",
    sha256: "60703707bc05ccd48d60e1eb723f38b07d6e474795a0b6a588d7220400e0f7a4",
    bytes: 349_886_476,
    members: &[
        (
            "kokoro-multi-lang-v1_0/model.onnx",
            ModelFile {
                dest: "model.onnx",
                sha256: "b40f62b166ac8164b0627ef48a0b358eda0985e272fb03ef5252e7206305da11",
                bytes: 325_560_556,
            },
        ),
        (
            "kokoro-multi-lang-v1_0/voices.bin",
            ModelFile {
                dest: "voices.bin",
                sha256: "1c5a5b983d3d50d8586d437a51f3faa2da7919ce76a013c081e65671a3447c29",
                bytes: 28_200_960,
            },
        ),
        (
            "kokoro-multi-lang-v1_0/tokens.txt",
            ModelFile {
                dest: "tokens.txt",
                sha256: "6ebb6bb288f20f3ae8d004d3c2ca27697da27c037d75e81a60e2a6a663f95425",
                bytes: 687,
            },
        ),
    ],
}];

pub(super) const CHATTERBOX_TURBO: ModelSpec = ModelSpec {
    id: "chatterboxTurbo",
    kind: ModelKind::Voice,
    name: "Chatterbox Turbo",
    description: "One lifelike voice that laughs and sighs. Best on a graphics card.",
    languages: "English",
    sources: CHATTERBOX_TURBO_SOURCES,
};

/// Resemble AI's Chatterbox Turbo (MIT), as llama.cpp converted it: the
/// language model 8-bit, and the half that makes the sound, which it publishes
/// only whole.
const CHATTERBOX_TURBO_SOURCES: &[Source] = &[
    Source::File {
        url: "https://huggingface.co/ggml-org/chatterbox-turbo-GGUF/resolve/66f0393558d0ac1e0337e23a4d15f26e8eca0e12/chatterbox-turbo-Q8_0.gguf",
        file: ModelFile {
            dest: LLAMA_MODEL_FILE,
            sha256: "c3b93d3c65327ef5affbdf6c7975475782bb29bc70357c7e863e2d564cadf70f",
            bytes: 481_791_712,
        },
    },
    Source::File {
        url: "https://huggingface.co/ggml-org/chatterbox-turbo-GGUF/resolve/66f0393558d0ac1e0337e23a4d15f26e8eca0e12/mmproj-chatterbox-turbo-F16.gguf",
        file: ModelFile {
            dest: LLAMA_MMPROJ_FILE,
            sha256: "de86b2ead959ba7ffc487ac2ba278e99aed0ef3b5bd04f083352b36c9b86738f",
            bytes: 555_371_392,
        },
    },
];

pub(super) const ZONOS_3_MINI: ModelSpec = ModelSpec {
    id: "zonos3Mini",
    kind: ModelKind::Voice,
    name: "Zonos3-mini",
    description: "27 voices, two of them Telugu and two Hindi. Best on a graphics card.",
    languages: "English, Telugu, Hindi and 40 other languages",
    sources: ZONOS_3_MINI_SOURCES,
};

/// Zyphra's Zonos3-mini (Apache-2.0), as llama.cpp converted it: the language
/// model 8-bit, and the half that makes the sound and holds the speakers,
/// which it publishes only whole.
const ZONOS_3_MINI_SOURCES: &[Source] = &[
    Source::File {
        url: "https://huggingface.co/ggml-org/ZONOS3-Mini-GGUF/resolve/932e429e3c75b5eda8325bf9c21f6c3d2b3059e2/ZONOS3-Mini-Q8_0.gguf",
        file: ModelFile {
            dest: LLAMA_MODEL_FILE,
            sha256: "60568efc88e2f9231f4f5c061e246421f575986642d72ab9ae68f77d6cf76be4",
            bytes: 854_726_208,
        },
    },
    Source::File {
        url: "https://huggingface.co/ggml-org/ZONOS3-Mini-GGUF/resolve/932e429e3c75b5eda8325bf9c21f6c3d2b3059e2/mmproj-ZONOS3-Mini-F32.gguf",
        file: ModelFile {
            dest: LLAMA_MMPROJ_FILE,
            sha256: "aeeb92325b4b6927bef656390b78e1246148065f947d8b59c2663557a809414d",
            bytes: 1_142_502_880,
        },
    },
];

pub(super) const CARAMEL_2: ModelSpec = ModelSpec {
    id: "caramel2",
    kind: ModelKind::Voice,
    name: "Caramel-2",
    description: "A woman and a man who change their tone with what they say. Best on a graphics card.",
    languages: "English",
    sources: CARAMEL_2_SOURCES,
};

/// Naklecha's Caramel-2 (Apache-2.0), made 8-bit by
/// `vendor/llama-cpp-sys-2/convert/caramel_2.py`: the language model, and the
/// half that makes the sound and holds the speakers. Nobody else publishes it
/// for llama.cpp, so it is a release of this repository's, as Maya2 is.
const CARAMEL_2_SOURCES: &[Source] = &[
    Source::File {
        url: "https://github.com/harigov/jatayu/releases/download/voice-models-1/caramel-2-Q8_0.gguf",
        file: ModelFile {
            dest: LLAMA_MODEL_FILE,
            sha256: "53aa3690cd7517475eaa0f3ffe4478e066907c8a0be9ac1e920ec86e9eeec968",
            bytes: 582_879_616,
        },
    },
    Source::File {
        url: "https://github.com/harigov/jatayu/releases/download/voice-models-1/mmproj-caramel-2-Q8_0.gguf",
        file: ModelFile {
            dest: LLAMA_MMPROJ_FILE,
            sha256: "92b0b9418a8ca79875b1a6e7a3cd41739693330c627143b63503ad39f2c0deef",
            bytes: 773_521_440,
        },
    },
];

pub(super) const MAYA_2: ModelSpec = ModelSpec {
    id: "maya2",
    kind: ModelKind::Voice,
    name: "Maya2",
    description: "Ten voices that laugh and sigh, in English and Indian languages. Best on a graphics card.",
    languages: "English, Telugu, Hindi and 8 other Indian languages",
    sources: MAYA_2_SOURCES,
};

/// Maya Research's Maya2 Native (Apache-2.0), as HV3002 converted it for
/// llama.cpp, with the language model made 8-bit by upstream's
/// `llama-quantize`: the smaller files published are in types only that
/// conversion's own llama.cpp reads.
const MAYA_2_SOURCES: &[Source] = &[
    Source::File {
        url: "https://github.com/harigov/jatayu/releases/download/voice-models-1/maya2-native-Q8_0.gguf",
        file: ModelFile {
            dest: LLAMA_MODEL_FILE,
            sha256: "116243edd42e6f8b7e08af4178cf978013a05a5a7b0f4f5d330411c037407f20",
            bytes: 1_934_675_744,
        },
    },
    Source::File {
        url: "https://github.com/harigov/jatayu/releases/download/voice-models-1/mmproj-maya2-native-Q8_0.gguf",
        file: ModelFile {
            dest: LLAMA_MMPROJ_FILE,
            sha256: "74ec2714340f82b3bc2f818ff52d2fa46a952adb4dcabed5aff66e19c119fc7b",
            bytes: 838_266_368,
        },
    },
];

/// This voice's files, all present and checked.
pub fn voice_installed(voice: LocalVoice) -> bool {
    spec(voice.id()).is_some_and(is_installed)
}

/// Where Phonon's files are, once [`voice_installed`]: what `ptts` is
/// handed to load it, and each speaker's embedding by its
/// [`PHONON_SPEAKERS`](jatayu_core::speech::PHONON_SPEAKERS) name.
pub struct PhononPaths {
    pub config: PathBuf,
    pub tokenizer: PathBuf,
    pub weights: PathBuf,
    /// In speaker order: `(name, file)`.
    pub speakers: Vec<(&'static str, PathBuf)>,
}

pub fn phonon_paths() -> Option<PhononPaths> {
    let dir = installed_voice_dir(LocalVoice::Phonon)?;
    Some(PhononPaths {
        config: dir.join("config.json"),
        tokenizer: dir.join("tokenizer.json"),
        weights: dir.join("model.q8.gguf"),
        speakers: jatayu_core::speech::PHONON_SPEAKERS
            .iter()
            .map(|name| (*name, dir.join(phonon_speaker_file(name))))
            .collect(),
    })
}

/// Where Kokoro's files are, once [`voice_installed`]: what sherpa-onnx is
/// handed to load it.
pub struct KokoroPaths {
    pub model: PathBuf,
    pub voices: PathBuf,
    pub tokens: PathBuf,
}

pub fn kokoro_paths() -> Option<KokoroPaths> {
    let dir = installed_voice_dir(LocalVoice::Kokoro)?;
    Some(KokoroPaths {
        model: dir.join("model.onnx"),
        voices: dir.join("voices.bin"),
        tokens: dir.join("tokens.txt"),
    })
}

/// Where the two files of a voice llama.cpp runs are, once
/// [`voice_installed`].
pub struct LlamaVoicePaths {
    pub model: PathBuf,
    pub mmproj: PathBuf,
}

/// `None` too for a voice llama.cpp does not run.
pub fn llama_voice_paths(voice: LocalVoice) -> Option<LlamaVoicePaths> {
    let dir = installed_voice_dir(voice).filter(|_| voice.on_llama())?;
    Some(LlamaVoicePaths { model: dir.join(LLAMA_MODEL_FILE), mmproj: dir.join(LLAMA_MMPROJ_FILE) })
}

fn installed_voice_dir(voice: LocalVoice) -> Option<PathBuf> {
    let spec = spec(voice.id())?;
    is_installed(spec).then(|| spec.dir())
}

/// The file a Phonon speaker's embedding is kept under.
fn phonon_speaker_file(name: &str) -> String {
    format!("voice-{}.safetensors", name.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::files::catalogue_of;

    #[test]
    fn the_local_voice_downloads_a_file_for_every_speaker_it_offers() {
        let spec = spec(LocalVoice::Phonon.id()).expect("the local voice is in the catalogue");
        assert_eq!(spec.kind, ModelKind::Voice);
        let dests: Vec<&str> = spec.files().iter().map(|f| f.dest).collect();
        for name in jatayu_core::speech::PHONON_SPEAKERS {
            let file = phonon_speaker_file(name);
            assert!(dests.contains(&file.as_str()), "{name} has no {file} to download");
        }
        for wanted in ["config.json", "tokenizer.json", "model.q8.gguf"] {
            assert!(dests.contains(&wanted), "the voice is missing {wanted}");
        }
        assert_eq!(dests.len(), 3 + jatayu_core::speech::PHONON_SPEAKERS.len());
    }

    #[test]
    fn every_local_voice_has_a_catalogue_entry_of_its_kind() {
        let listed: Vec<_> = catalogue_of(ModelKind::Voice).map(|spec| spec.id).collect();
        assert_eq!(listed, LocalVoice::ALL.map(LocalVoice::id));
        let spec = spec(LocalVoice::Kokoro.id()).unwrap();
        let dests: Vec<&str> = spec.files().iter().map(|f| f.dest).collect();
        assert_eq!(dests, ["model.onnx", "voices.bin", "tokens.txt"]);
    }
}
