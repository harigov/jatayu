//! How speech becomes text: the speech model, the fifth card in Settings →
//! Models.
//!
//! Application configuration rather than a feature's, for the reason
//! [`crate::llm`] gives for the language models. Meeting notes are the first
//! thing in this app that listens, and they will not be the last. The choice
//! lived in their own settings while they were the only listener, with a key
//! of its own beside it and a switch for borrowing the models' OpenAI key
//! instead of pasting a second copy. Left there, every later listener --
//! dictating into the journal, a voice memo -- would grow another copy of the
//! same choice and the same key, and somebody moving from OpenAI to a
//! recogniser on this computer would have to do it once per feature. Here it
//! is chosen once, and anything that turns speech into text asks
//! [`Vault::speech_access`](crate::Vault::speech_access) for it.
//!
//! # Its key belongs to an endpoint too
//!
//! [`TranscriberConfig::endpoint`] names where the audio goes, spelt exactly
//! as [`LLMProviderConfig::endpoint`](crate::llm::LLMProviderConfig::endpoint)
//! spells a language model's address -- OpenAI's is `https://api.openai.com/v1` in both -- and its key is filed in
//! the same sealed map under that string ([`crate::llm::MODEL_KEYS_OWNER_KIND`]).
//! So OpenAI speech and an OpenAI language model share one key without a
//! switch having to say so, which is what "use the OpenAI key from Models"
//! did by hand; and a speech model moved to somebody else's server finds no
//! key waiting there, exactly as a tier does. Google's Gemini API is an
//! address of its own ([`GOOGLE_ENDPOINT`]), a compatible server is its base
//! URL, and a recogniser on this computer has none.
//!
//! # Not in a mail acknowledgement
//!
//! An account's acknowledgement names every place its mail may go
//! ([`crate::llm::ModelSettings::acknowledgement_name`]). Speech carries a
//! call's audio and never mail, so its endpoint is left out of that list --
//! adding it would have cleared every account's tick the day somebody chose
//! a transcriber, for a destination no mail goes to -- and it is counted only
//! where a key may be kept for it: [`crate::llm::ModelSettings::all_endpoints`].

pub mod cue;
pub mod words;

pub use cue::Cue;

use crate::error::{Error, Result};
use crate::reach::{Reach, validate_server};
use serde::{Deserialize, Serialize};

/// Where a Google speech model's audio is sent: the Gemini API, which
/// `jatayu_service::speech::transcribe::gemini` posts to -- and so what
/// its key is filed under.
pub const GOOGLE_ENDPOINT: &str = "https://generativelanguage.googleapis.com/v1beta";

/// The local recognisers on offer. See `jatayu_models::local::files`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum LocalModel {
    /// Parakeet TDT 0.6B v3, int8: English and European languages, fast.
    ParakeetV3,
    /// Whisper large-v3-turbo: any language, slower.
    WhisperTurbo,
    /// Qwen3-ASR 1.7B, 8-bit, through llama.cpp: thirty languages and
    /// English as it is spoken around the world -- in testing, the best open
    /// model at Indian-accented English. Quick on a graphics card, slower
    /// than Parakeet on the processor.
    #[serde(rename = "qwen3Asr17b")]
    Qwen3Asr17b,
    /// Qwen3-ASR 0.6B, 8-bit: the same languages, less accurate, about a
    /// third of the size.
    #[serde(rename = "qwen3Asr06b")]
    Qwen3Asr06b,
    /// Cohere Transcribe 2.0 Nano, by llama.cpp: an encoder and a small
    /// decoder, fourteen languages, quick on a graphics card.
    CohereNano,
    /// The larger Cohere Transcribe 2.0, four bits to a weight.
    CohereLarge,
    /// TinyASR: a small recogniser for the processor, about 120 MB in
    /// memory, downloaded a group of languages at a time and told which one
    /// it is hearing.
    TinyAsr,
}

impl LocalModel {
    /// Every local recogniser, in the order Settings lists them.
    pub const ALL: [LocalModel; 7] = [
        LocalModel::ParakeetV3,
        LocalModel::WhisperTurbo,
        LocalModel::Qwen3Asr17b,
        LocalModel::Qwen3Asr06b,
        LocalModel::CohereNano,
        LocalModel::CohereLarge,
        LocalModel::TinyAsr,
    ];

    /// What it is called in the model catalogue and on the wire. Spelled out
    /// rather than read off `serde`, though the two agree: a test below holds
    /// them together.
    pub fn id(self) -> &'static str {
        match self {
            LocalModel::ParakeetV3 => "parakeetV3",
            LocalModel::WhisperTurbo => "whisperTurbo",
            LocalModel::Qwen3Asr17b => "qwen3Asr17b",
            LocalModel::Qwen3Asr06b => "qwen3Asr06b",
            LocalModel::CohereNano => "cohereNano",
            LocalModel::CohereLarge => "cohereLarge",
            LocalModel::TinyAsr => "tinyAsr",
        }
    }

    /// The recogniser [`id`](Self::id) names, spelled exactly.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.id() == id)
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            LocalModel::ParakeetV3 => "parakeet-tdt-0.6b-v3",
            LocalModel::WhisperTurbo => "whisper-large-v3-turbo",
            LocalModel::Qwen3Asr17b => "qwen3-asr-1.7b",
            LocalModel::Qwen3Asr06b => "qwen3-asr-0.6b",
            LocalModel::CohereNano => "cohere-transcribe-2.0-nano",
            LocalModel::CohereLarge => "cohere-transcribe-2.0",
            LocalModel::TinyAsr => "tinyasr",
        }
    }

    /// Whether it runs through llama.cpp rather than sherpa-onnx: a build
    /// needs both the `speech` and `decisions` features of
    /// `jatayu-service` to run it.
    pub fn on_llama(&self) -> bool {
        self.reads_prompt() || matches!(self, LocalModel::CohereNano | LocalModel::CohereLarge)
    }

    /// Whether it reads the words to expect as a prompt, and so may write
    /// that prompt back over silence: Qwen. Parakeet is told them as words to
    /// boost, which it cannot read back, as TinyASR is, and Whisper and
    /// Cohere are told nothing.
    pub fn reads_prompt(&self) -> bool {
        matches!(self, LocalModel::Qwen3Asr17b | LocalModel::Qwen3Asr06b)
    }
}

/// Who turns speech into text. There is deliberately no default: nothing
/// that listens can be switched on until somebody has chosen one of these
/// and made it usable, save where the system has speech of its own
/// ([`Vault::set_own_speech_fallback`](crate::Vault::set_own_speech_fallback)).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum TranscriberConfig {
    Local {
        model: LocalModel,
    },
    OpenAi {
        model: String,
    },
    Google {
        model: String,
    },
    /// Anything that speaks OpenAI's `/v1/audio/transcriptions`.
    Compatible {
        base_url: String,
        model: String,
    },
    /// The recogniser that came with this device: Apple's on macOS and iOS,
    /// Android's. Nothing to download, and nothing leaves the device. Only
    /// ever a device's own choice ([`DeviceSpeech`]), never the vault's --
    /// another machine that opens the vault may have none. See
    /// `jatayu_service::speech::builtin`.
    Builtin,
}

impl TranscriberConfig {
    /// Which of the places a card can point at this is.
    pub fn reach(&self) -> Reach<'_> {
        match self {
            TranscriberConfig::Local { .. } | TranscriberConfig::Builtin => Reach::Here,
            TranscriberConfig::OpenAi { .. } => Reach::OpenAi,
            TranscriberConfig::Google { .. } => Reach::Google,
            TranscriberConfig::Compatible { base_url, .. } => Reach::Server(base_url),
        }
    }

    /// Where the audio goes, trailing slashes off -- and what its key is
    /// filed under. `None` for a recogniser on this computer, which is sent
    /// nothing.
    ///
    /// OpenAI's is [`Provider::default_base_url`] itself, not a copy of the
    /// string, so OpenAI speech and an OpenAI language model can never drift
    /// apart into two keys; and the request is sent to the same address --
    /// `jatayu_service::speech::transcribe::build_transcriber` has a test
    /// holding the two to one spelling, as Google's -- so a key cannot be
    /// filed under one host and sent to another. A compatible server's is
    /// trimmed the way
    /// [`LLMProviderConfig::endpoint`](crate::llm::LLMProviderConfig::endpoint)
    /// trims a base URL, so one typed both ways finds one key -- and a
    /// compatible server that is also somebody's language model gateway shares
    /// that model's.
    pub fn endpoint(&self) -> Option<&str> {
        self.reach().endpoint()
    }

    /// Whether this backend needs a key. A loopback compatible server does
    /// not, the same rule `Provider::needs_key` applies to the assistant.
    pub fn needs_key(&self) -> bool {
        self.reach().needs_key()
    }

    /// "local:…", "openai:…" -- what a transcript records as its backend.
    pub fn label(&self) -> String {
        match self {
            TranscriberConfig::Local { model } => format!("local:{}", model.as_str()),
            TranscriberConfig::OpenAi { model } => format!("openai:{model}"),
            TranscriberConfig::Google { model } => format!("google:{model}"),
            TranscriberConfig::Compatible { model, .. } => format!("compatible:{model}"),
            TranscriberConfig::Builtin => "builtin".to_string(),
        }
    }

    /// Whether audio leaves the machine.
    pub fn is_remote(&self) -> bool {
        self.reach().is_remote()
    }

    /// Which recogniser on this computer, when it is one.
    pub fn local_model(&self) -> Option<LocalModel> {
        match self {
            TranscriberConfig::Local { model } => Some(*model),
            _ => None,
        }
    }

    /// Reject a choice no request could be built from.
    ///
    /// A recogniser on this computer always passes: [`LocalModel`] is an
    /// enum, so one that parsed is one this build knows, and whether it has
    /// been downloaded yet is not a reason to refuse it -- somebody chooses a
    /// recogniser first and downloads it after, on the same card. A provider
    /// needs a model name, as a language model does. A compatible server
    /// needs an address, and the same address rules a language model's base
    /// URL has: http(s), one address, and no plain http anywhere but this
    /// machine, since a key would cross the network in the clear.
    pub fn validate(&self) -> Result<()> {
        let model = match self {
            TranscriberConfig::Local { .. } | TranscriberConfig::Builtin => return Ok(()),
            TranscriberConfig::OpenAi { model } | TranscriberConfig::Google { model } => model,
            TranscriberConfig::Compatible { base_url, model } => {
                validate_server(base_url)?;
                model
            }
        };
        if model.trim().is_empty() {
            return Err(Error::Invalid("a model name is required".into()));
        }
        Ok(())
    }
}

/// The speech model: who turns speech into text, and in which language.
///
/// Its own record rather than a bare [`TranscriberConfig`] because the
/// language is part of the same decision. It is told to the recogniser, and
/// whether Parakeet (European languages) or Whisper (any) is the right
/// recogniser depends on it -- so it travels with the recogniser rather than
/// with whichever feature happens to be listening.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeechConfig {
    pub transcriber: TranscriberConfig,
    /// BCP-47-ish language code, or `None` to let the recogniser detect it.
    #[serde(default)]
    pub language: Option<String>,
}

impl SpeechConfig {
    pub fn new(transcriber: TranscriberConfig) -> Self {
        Self { transcriber, language: None }
    }

    /// See [`TranscriberConfig::endpoint`].
    pub fn endpoint(&self) -> Option<&str> {
        self.transcriber.endpoint()
    }

    pub fn needs_key(&self) -> bool {
        self.transcriber.needs_key()
    }

    pub fn is_remote(&self) -> bool {
        self.transcriber.is_remote()
    }

    pub fn validate(&self) -> Result<()> {
        self.transcriber.validate()
    }
}

/// The speech model ready to be used: what
/// [`Vault::speech_access`](crate::Vault::speech_access) hands the one layer
/// that builds a request, [`crate::llm::ModelAccess`]'s counterpart.
///
/// No acknowledgement beside it, as a language model's has: speech carries no
/// mail -- see the module docs. Holds the key, so it does not derive
/// `Debug`; the manual impl says whether there is one and nothing else.
#[derive(Clone)]
pub struct SpeechAccess {
    pub config: SpeechConfig,
    /// `None` only where none is needed -- a recogniser on this computer, or
    /// a compatible server on this machine.
    pub key: Option<String>,
    /// As [`crate::llm::ModelAccess::meter`].
    #[doc(hidden)]
    pub meter: Option<crate::usage::Meter>,
}

impl std::fmt::Debug for SpeechAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpeechAccess")
            .field("config", &self.config)
            .field("key", &self.key.as_ref().map(|_| "<redacted>"))
            .field("metered", &self.meter.is_some())
            .finish()
    }
}

/// A voice that runs on this computer. See
/// `jatayu_models::local::files` for its download.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum LocalVoice {
    /// Gradium's Phonon 31M: English, the [`PHONON_SPEAKERS`], many times
    /// quicker than it speaks on a CPU.
    Phonon,
    /// hexgrad's Kokoro 82M v1.0: English, the [`KOKORO_SPEAKERS`], a few
    /// times quicker than it speaks on a CPU. Slower than Phonon and a larger
    /// download, with a different set of voices.
    Kokoro,
    /// Resemble AI's Chatterbox Turbo: English, one speaker, who laughs and
    /// sighs. Wants a graphics card, as do those after it; all of them run on
    /// llama.cpp ([`Self::on_llama`]).
    ChatterboxTurbo,
    /// Zyphra's Zonos3-mini: forty-three languages, Telugu and Hindi among
    /// them, by the [`ZONOS_3_MINI_SPEAKERS`]. It only reads.
    Zonos3Mini,
    /// Naklecha's Caramel-2: English, the [`CARAMEL_2_SPEAKERS`], who change
    /// their tone.
    Caramel2,
    /// Maya Research's Maya2 Native: English and ten Indian languages, Telugu
    /// and Hindi among them, by the [`MAYA_2_SPEAKERS`].
    Maya2,
}

impl LocalVoice {
    pub const ALL: [LocalVoice; 6] = [
        LocalVoice::Phonon,
        LocalVoice::Kokoro,
        LocalVoice::ChatterboxTurbo,
        LocalVoice::Zonos3Mini,
        LocalVoice::Caramel2,
        LocalVoice::Maya2,
    ];

    /// What it is called in the model catalogue and on the wire.
    pub fn id(self) -> &'static str {
        match self {
            LocalVoice::Phonon => "phonon",
            LocalVoice::Kokoro => "kokoro",
            LocalVoice::ChatterboxTurbo => "chatterboxTurbo",
            LocalVoice::Zonos3Mini => "zonos3Mini",
            LocalVoice::Caramel2 => "caramel2",
            LocalVoice::Maya2 => "maya2",
        }
    }

    /// The voice [`id`](Self::id) names, spelled exactly.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|voice| voice.id() == id)
    }

    /// What it is called in a sentence.
    pub fn name(self) -> &'static str {
        match self {
            LocalVoice::Phonon => "Phonon",
            LocalVoice::Kokoro => "Kokoro",
            LocalVoice::ChatterboxTurbo => "Chatterbox Turbo",
            LocalVoice::Zonos3Mini => "Zonos3-mini",
            LocalVoice::Caramel2 => "Caramel-2",
            LocalVoice::Maya2 => "Maya2",
        }
    }

    /// Whether llama.cpp runs it, which a copy of the app may have been built
    /// without, and which puts it on a graphics card when there is one.
    pub fn on_llama(self) -> bool {
        !matches!(self, LocalVoice::Phonon | LocalVoice::Kokoro)
    }

    /// The names of its speakers, in the order a
    /// [`SynthesiserConfig::Local`]'s `speaker` counts them.
    pub fn speaker_names(self) -> &'static [&'static str] {
        match self {
            LocalVoice::Phonon => &PHONON_SPEAKERS,
            LocalVoice::Kokoro => &KOKORO_SPEAKERS,
            LocalVoice::ChatterboxTurbo => &CHATTERBOX_TURBO_SPEAKERS,
            LocalVoice::Zonos3Mini => &ZONOS_3_MINI_SPEAKERS,
            LocalVoice::Caramel2 => &CARAMEL_2_SPEAKERS,
            LocalVoice::Maya2 => &MAYA_2_SPEAKERS,
        }
    }

    /// How many speakers it has; a [`SynthesiserConfig::Local`]'s `speaker`
    /// is below this.
    pub fn speakers(self) -> u32 {
        self.speaker_names().len() as u32
    }

    /// The [`Cue`]s it can be asked for. Some only read, and pause where they
    /// are punctuated to; what each of the others acts is what it was taught a
    /// way of being asked for, which
    /// `jatayu_service::speech::synth::on_llama` spells.
    pub fn cues(self) -> &'static [Cue] {
        match self {
            LocalVoice::Phonon | LocalVoice::Kokoro | LocalVoice::Zonos3Mini => PAUSE_ONLY,
            LocalVoice::ChatterboxTurbo => &[Cue::Laugh, Cue::Sigh, Cue::Pause],
            LocalVoice::Caramel2 => {
                &[Cue::Pause, Cue::Happy, Cue::Excited, Cue::Serious, Cue::Thoughtful]
            }
            LocalVoice::Maya2 => &[Cue::Laugh, Cue::Sigh, Cue::Pause, Cue::Excited],
        }
    }

    /// The speaker it starts at when it is chosen: its first, or Kokoro's
    /// best, which is not its first.
    pub fn default_speaker(self) -> u32 {
        match self {
            LocalVoice::Kokoro => KOKORO_DEFAULT_SPEAKER,
            LocalVoice::Phonon
            | LocalVoice::ChatterboxTurbo
            | LocalVoice::Zonos3Mini
            | LocalVoice::Caramel2
            | LocalVoice::Maya2 => 0,
        }
    }
}

/// A recogniser and a voice that go together, by how much computer they want: what
/// the top of the Speech tab offers, and what a model server downloads by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeechSize {
    pub name: &'static str,
    /// What hears and what speaks, the first of each being what it picks. The rest
    /// are for somebody whose language the first does not have.
    pub hears: &'static [LocalModel],
    pub speaks: &'static [LocalVoice],
}

/// The one that runs on any processor.
pub const SMALLEST: SpeechSize = SpeechSize {
    name: "small",
    hears: &[LocalModel::TinyAsr],
    speaks: &[LocalVoice::Phonon, LocalVoice::Kokoro],
};

/// Kept the same as `PLANS` in `ui/src/lib/models/speech-size.ts`, by a test.
pub const SPEECH_SIZES: [SpeechSize; 3] = [
    SMALLEST,
    SpeechSize {
        name: "medium",
        hears: &[LocalModel::CohereNano, LocalModel::TinyAsr],
        speaks: &[LocalVoice::ChatterboxTurbo, LocalVoice::Zonos3Mini, LocalVoice::Caramel2],
    },
    SpeechSize {
        name: "large",
        hears: &[LocalModel::CohereLarge, LocalModel::TinyAsr],
        speaks: &[LocalVoice::Maya2, LocalVoice::ChatterboxTurbo, LocalVoice::Zonos3Mini],
    },
];

impl SpeechSize {
    pub fn named(name: &str) -> Option<Self> {
        SPEECH_SIZES.into_iter().find(|size| size.name.eq_ignore_ascii_case(name))
    }

    pub fn recogniser(&self) -> LocalModel {
        self.hears[0]
    }

    pub fn voice(&self) -> LocalVoice {
        self.speaks[0]
    }
}

/// What a voice that only reads can do: wait.
const PAUSE_ONLY: &[Cue] = &[Cue::Pause];

/// The [`Cue`]s OpenAI's `model` can be asked for: the `gpt-` voices take
/// instructions on how to sound, which is how a tone is asked for.
fn openai_cues(model: &str) -> &'static [Cue] {
    if model.trim().starts_with("gpt-") {
        &[Cue::Pause, Cue::Happy, Cue::Excited, Cue::Serious, Cue::Thoughtful]
    } else {
        PAUSE_ONLY
    }
}

/// The [`Cue`]s Google's `model` can be asked for: those its documentation
/// gives a tag for, model by model. A tag a model was not taught may be read
/// out as a word, so a model not named here is only paused. How each tag is
/// spelled is `jatayu_service::speech::synth::gemini`'s.
fn google_cues(model: &str) -> &'static [Cue] {
    let model = model.trim();
    if model.starts_with("gemini-3.1-") {
        &[Cue::Laugh, Cue::Sigh, Cue::Pause, Cue::Happy, Cue::Excited, Cue::Serious]
    } else if model.starts_with("gemini-3.8-") || model.starts_with("gemini-2.5-") {
        &[Cue::Laugh, Cue::Sigh, Cue::Pause]
    } else {
        PAUSE_ONLY
    }
}

/// Phonon's English speakers, by the names Gradium gives them, in the order
/// a [`SynthesiserConfig::Local`]'s `speaker` counts them, the first the
/// default: twelve American voices, then thirteen British. The first ten are
/// five women and then five men. Each is one file in the voice's download, named
/// for it in lower case. The settings pane's list
/// (`ui/src/lib/models/local-voices.ts`) is in the same order, which a
/// test in `jatayu-service` holds it to.
pub const PHONON_SPEAKERS: [&str; 25] = [
    "Harper",
    "Everly",
    "Hadley",
    "Delia",
    "Juniper",
    "Miles",
    "Preston",
    "Trevor",
    "Easton",
    "Micah",
    "Zoey",
    "Russell",
    "Maeve",
    "Bryony",
    "Imogen",
    "Pippa",
    "Lottie",
    "Freya",
    "Elodie-Rose",
    "Edwin",
    "Hugh",
    "Spencer",
    "Toby",
    "Teddy",
    "Alfie",
];

/// Kokoro's English speakers, by the names hexgrad gives them, in the order
/// its voice table holds them -- so a [`SynthesiserConfig::Local`]'s
/// `speaker` is the speaker id the model is asked for. The prefix says who
/// they are: `af` an American woman, `am` an American man, `bf` and `bm`
/// British. The British are read with British pronunciations. The voice table
/// also holds speakers for other languages, after these; they are not offered,
/// since only English text is turned into the sounds they would need. The
/// settings pane's list (`ui/src/lib/models/local-voices.ts`) is in the
/// same order, which a test in `jatayu-service` holds it to.
pub const KOKORO_SPEAKERS: [&str; 28] = [
    "af_alloy",
    "af_aoede",
    "af_bella",
    "af_heart",
    "af_jessica",
    "af_kore",
    "af_nicole",
    "af_nova",
    "af_river",
    "af_sarah",
    "af_sky",
    "am_adam",
    "am_echo",
    "am_eric",
    "am_fenrir",
    "am_liam",
    "am_michael",
    "am_onyx",
    "am_puck",
    "am_santa",
    "bf_alice",
    "bf_emma",
    "bf_isabella",
    "bf_lily",
    "bm_daniel",
    "bm_fable",
    "bm_george",
    "bm_lewis",
];

/// `af_heart`, the speaker hexgrad grades best.
const KOKORO_DEFAULT_SPEAKER: u32 = 3;

/// Chatterbox Turbo's one speaker, by the name in its file.
pub const CHATTERBOX_TURBO_SPEAKERS: [&str; 1] = ["default"];

/// Zonos3-mini's speakers, as its own file names them: a name, the language
/// the speaker was recorded in with an accent or a manner, and who it is.
/// Any of them can read any of its languages, best their own. Those of one
/// language are together, English first.
pub const ZONOS_3_MINI_SPEAKERS: [&str; 27] = [
    "Savannah_en-American_F_1",
    "Wyatt_en-American_M_1",
    "Imogen_en-British_F_1",
    "Rupert_en-British_M_1",
    "Cillian_en-Irish_M_1",
    "Jett_en-energetic_M_1",
    "Thaddeus_en-announcervoice_M_1",
    "Willow_en-asrm_F_1",
    "Sakura_en-anime_F_1",
    "Morgana_en-witch_F_1",
    "Sravya_te_F_1",
    "Chaitanya_te_M_1",
    "Ananya_hi_F_1",
    "Arjun_hi_M_1",
    "Ximena_es_F_1",
    "Rodrigo_es_M_1",
    "Gaspard_fr_M_1",
    "Liesel_de_F_1",
    "Wolfgang_de_M_1",
    "Ginevra_it_F_1",
    "Lorenzo_it_M_1",
    "Leonor_pt_F_1",
    "Thiago_pt_M_1",
    "Meilin_zh-energetic_F_1",
    "Haoran_zh-energetic_M_1",
    "Seoyeon_ko_F_1",
    "Minjun_ko_M_1",
];

/// Caramel-2's speakers, by the names in its file.
pub const CARAMEL_2_SPEAKERS: [&str; 2] = ["caramel-2-female", "caramel-2-male"];

/// Maya2's speakers, by the names it was taught them by: those who speak
/// English and all but one or two of its ten Indian languages, five women and
/// then five men. It knows ten more, who speak one to three languages each and
/// are not offered.
pub const MAYA_2_SPEAKERS: [&str; 10] = [
    "Ahana", "Vaidehi", "Malini", "Charvi", "Jahnavi", "Anirban", "Nakul", "Vasant", "Siddhant",
    "Satvik",
];

/// Who turns the assistant's words into speech: this computer, OpenAI, or
/// anything that speaks OpenAI's `/v1/audio/speech` -- which is how an
/// open-source voice run as a server of its own (Kokoro-FastAPI, Speaches,
/// LocalAI and the like) is reached.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SynthesiserConfig {
    Local {
        voice: LocalVoice,
        #[serde(default)]
        speaker: u32,
    },
    OpenAi {
        model: String,
        voice: String,
    },
    /// Gemini's speech generation (`gemini-3.8-flash-tts`): `generateContent`
    /// asked for audio, one of Google's prebuilt voices by name (`Kore`). At
    /// [`GOOGLE_ENDPOINT`], so the one Google key serves it.
    Google {
        model: String,
        voice: String,
    },
    Compatible {
        base_url: String,
        model: String,
        voice: String,
    },
    /// A voice that came with this device -- see
    /// [`TranscriberConfig::Builtin`]. `voice` is the system's own name for
    /// one, or `None` for the one the device speaks with.
    Builtin {
        #[serde(default)]
        voice: Option<String>,
    },
}

impl SynthesiserConfig {
    /// Which of the places a card can point at this is.
    pub fn reach(&self) -> Reach<'_> {
        match self {
            SynthesiserConfig::Local { .. } | SynthesiserConfig::Builtin { .. } => Reach::Here,
            SynthesiserConfig::OpenAi { .. } => Reach::OpenAi,
            SynthesiserConfig::Google { .. } => Reach::Google,
            SynthesiserConfig::Compatible { base_url, .. } => Reach::Server(base_url),
        }
    }

    /// Where the assistant's words go, and what the key is filed under: the
    /// same spelling rules as [`TranscriberConfig::endpoint`], so OpenAI's
    /// voice, speech model and language models share one key.
    pub fn endpoint(&self) -> Option<&str> {
        self.reach().endpoint()
    }

    /// Whether this backend needs a key: not on this computer, and not from
    /// a compatible server on this machine.
    pub fn needs_key(&self) -> bool {
        self.reach().needs_key()
    }

    /// Whether the assistant's words leave the machine.
    pub fn is_remote(&self) -> bool {
        self.reach().is_remote()
    }

    /// The [`Cue`]s the voice can be asked for, which is what the assistant
    /// is told about. A compatible server's model is anybody's guess, so it
    /// is only paused; a voice that came with the device is handed to the
    /// system, which is asked for nothing.
    pub fn cues(&self) -> &'static [Cue] {
        match self {
            SynthesiserConfig::Local { voice, .. } => voice.cues(),
            SynthesiserConfig::OpenAi { model, .. } => openai_cues(model),
            SynthesiserConfig::Google { model, .. } => google_cues(model),
            SynthesiserConfig::Compatible { .. } => PAUSE_ONLY,
            SynthesiserConfig::Builtin { .. } => &[],
        }
    }

    /// Which voice on this computer, when it is one.
    pub fn local_voice(&self) -> Option<LocalVoice> {
        match self {
            SynthesiserConfig::Local { voice, .. } => Some(*voice),
            _ => None,
        }
    }

    /// Reject a choice no request could be built from. As for
    /// [`TranscriberConfig::validate`], a local voice that has not been
    /// downloaded yet is not a reason to refuse it.
    pub fn validate(&self) -> Result<()> {
        let (model, voice) = match self {
            SynthesiserConfig::Local { voice, speaker } => {
                if *speaker >= voice.speakers() {
                    return Err(Error::Invalid(format!(
                        "this voice has {} speakers",
                        voice.speakers()
                    )));
                }
                return Ok(());
            }
            SynthesiserConfig::Builtin { .. } => return Ok(()),
            SynthesiserConfig::OpenAi { model, voice }
            | SynthesiserConfig::Google { model, voice } => (model, voice),
            SynthesiserConfig::Compatible { base_url, model, voice } => {
                validate_server(base_url)?;
                (model, voice)
            }
        };
        if model.trim().is_empty() {
            return Err(Error::Invalid("a model name is required".into()));
        }
        if voice.trim().is_empty() {
            return Err(Error::Invalid("a voice name is required".into()));
        }
        Ok(())
    }
}

fn normal_speed() -> f32 {
    1.0
}

/// The assistant's voice: the sixth card in Settings → Models.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceConfig {
    pub synthesiser: SynthesiserConfig,
    /// How fast it talks, where 1 is the voice's own pace.
    #[serde(default = "normal_speed")]
    pub speed: f32,
}

impl VoiceConfig {
    pub fn new(synthesiser: SynthesiserConfig) -> Self {
        Self { synthesiser, speed: normal_speed() }
    }

    /// See [`SynthesiserConfig::endpoint`].
    pub fn endpoint(&self) -> Option<&str> {
        self.synthesiser.endpoint()
    }

    pub fn needs_key(&self) -> bool {
        self.synthesiser.needs_key()
    }

    pub fn validate(&self) -> Result<()> {
        if !(0.5..=2.0).contains(&self.speed) {
            return Err(Error::Invalid("the speed must be between 0.5 and 2".into()));
        }
        self.synthesiser.validate()
    }
}

/// The voice ready to be used, [`SpeechAccess`]'s counterpart.
#[derive(Clone)]
pub struct VoiceAccess {
    pub config: VoiceConfig,
    /// `None` only where none is needed.
    pub key: Option<String>,
    /// How the person wants words said, whichever voice says them: kept with
    /// the assistant's settings ([`AgentSettings::pronunciations`]), and
    /// handed over here so that every voice is built with them.
    ///
    /// [`AgentSettings::pronunciations`]: crate::agent::AgentSettings::pronunciations
    pub pronunciations: Vec<Pronunciation>,
    /// As [`crate::llm::ModelAccess::meter`].
    #[doc(hidden)]
    pub meter: Option<crate::usage::Meter>,
}

impl std::fmt::Debug for VoiceAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VoiceAccess")
            .field("config", &self.config)
            .field("key", &self.key.as_ref().map(|_| "<redacted>"))
            .field("pronunciations", &self.pronunciations.len())
            .field("metered", &self.meter.is_some())
            .finish()
    }
}

/// What this device hears and speaks with instead of the vault's choice: kept
/// by the device, never in the vault, and laid over the vault's choice while
/// it is open here ([`Vault::set_device_speech`](crate::Vault::set_device_speech)).
///
/// Devices differ -- a Mac has a recogniser of its own, a small machine may
/// not manage the model a big one runs -- and the vault is one record they
/// all open, so a choice that suits one of them cannot live in it. `None` is
/// the vault's choice.
///
/// It can send what is said nowhere the vault does not already: a provider
/// answers only with a key, and the vault keeps one only for a place its own
/// models point at -- which is what an account's mail acknowledgement names.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceSpeech {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speech: Option<SpeechConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<VoiceConfig>,
}

impl DeviceSpeech {
    /// Reject a choice no request could be built from, as the vault's are.
    pub fn validate(&self) -> Result<()> {
        if let Some(speech) = &self.speech {
            speech.validate()?;
        }
        if let Some(voice) = &self.voice {
            voice.validate()?;
        }
        Ok(())
    }
}

/// How the voice says one word or name, wherever a voice speaks: a spoken
/// reply, something read aloud, Listen.
///
/// A voice reads a name it has never met by guessing from its spelling, and
/// guesses "Siobhan" and "Nguyen" wrong every time. `say` is the word spelled
/// the way it sounds, in the plain letters a person would use to tell
/// somebody else how to say it -- syllables split by hyphens, the stressed one
/// in capitals: "shiv-AWN", "win". Plain letters rather than phonetic symbols,
/// because a person has to be able to write one, and because every voice can
/// read letters: each turns them into its own sounds (see
/// `jatayu_service::speech::script`).
///
/// Kept in [`AgentSettings::pronunciations`], changed by the person in
/// Settings and by the assistant when they correct how it said something.
///
/// [`AgentSettings::pronunciations`]: crate::agent::AgentSettings::pronunciations
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pronunciation {
    /// The word as it is written: one word or a short name, found whole and
    /// whatever its case.
    pub word: String,
    /// How it sounds.
    pub say: String,
}

/// The most pronunciations a vault keeps. Every sentence a voice says is
/// looked through for each of them.
pub const MAX_PRONUNCIATIONS: usize = 500;

/// Longest a [`Pronunciation::word`] may be: a name, not a sentence.
pub const MAX_PRONOUNCED_CHARS: usize = 60;

/// Longest a [`Pronunciation::say`] may be.
pub const MAX_SAY_CHARS: usize = 80;

/// Most words a [`Pronunciation::word`] may be: a name like "Saoirse
/// Ronan", not a phrase. Its `say` may have one word more than it has, and no
/// more -- "PostgreSQL" as "post-gres cue-ell" -- so that a pronunciation is a
/// way to say a word and never a way to say something else.
pub const MAX_PRONOUNCED_WORDS: usize = 3;

impl Pronunciation {
    /// `word` said as `say`, each trimmed and its spaces run together, or why
    /// it cannot be.
    pub fn new(word: &str, say: &str) -> Result<Self> {
        let squeeze = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let pronunciation = Self { word: squeeze(word), say: squeeze(say) };
        pronunciation.validate()?;
        Ok(pronunciation)
    }

    /// Whether this is how `word` is said, whatever its case and however
    /// many spaces it is typed with.
    pub fn is_for(&self, word: &str) -> bool {
        let key = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        key(&self.word) == key(word)
    }

    /// The sentences here are shown under the box in Settings they are about.
    pub fn validate(&self) -> Result<()> {
        let word = self.word.trim();
        if !word.chars().any(char::is_alphanumeric) {
            return Err(Error::Invalid("say which word it is".into()));
        }
        if word.chars().count() > MAX_PRONOUNCED_CHARS {
            return Err(Error::Invalid(format!(
                "a word to say differently is at most {MAX_PRONOUNCED_CHARS} characters"
            )));
        }
        let words = word.split_whitespace().count();
        if words > MAX_PRONOUNCED_WORDS {
            return Err(Error::Invalid(format!(
                "a word to say differently is at most {MAX_PRONOUNCED_WORDS} words"
            )));
        }
        // The marks a spoken reply writes a pronunciation with
        // (`{word|say}`), which a word holding one could break open.
        if word.chars().any(|c| matches!(c, '{' | '}' | '|') || c.is_control()) {
            return Err(Error::Invalid(format!("{word:?} has a character a word can’t have")));
        }
        let say = self.say.trim();
        if !say.chars().any(char::is_alphabetic) {
            return Err(Error::Invalid(format!("spell out how {word:?} sounds")));
        }
        if say.chars().count() > MAX_SAY_CHARS {
            return Err(Error::Invalid(format!(
                "how a word sounds is at most {MAX_SAY_CHARS} characters"
            )));
        }
        // Letters, and what splits them into syllables and words: anything
        // else -- a full stop, a comma -- would be a pause the person did not
        // ask for in the middle of a sentence.
        if !say.chars().all(|c| c.is_alphabetic() || matches!(c, ' ' | '-' | '\'' | '’')) {
            return Err(Error::Invalid(
                "spell how it sounds in letters, with hyphens between the syllables".into(),
            ));
        }
        if say.split_whitespace().count() > words + 1 {
            return Err(Error::Invalid(format!(
                "join the syllables of how {word:?} sounds with hyphens, not spaces"
            )));
        }
        Ok(())
    }
}

/// Every pronunciation fit to keep, and no word given twice.
pub fn validate_pronunciations(list: &[Pronunciation]) -> Result<()> {
    if list.len() > MAX_PRONUNCIATIONS {
        return Err(Error::Invalid(format!(
            "the voice keeps at most {MAX_PRONUNCIATIONS} pronunciations"
        )));
    }
    let mut seen = std::collections::HashSet::new();
    for pronunciation in list {
        pronunciation.validate()?;
        if !seen.insert(pronunciation.word.to_lowercase()) {
            return Err(Error::Invalid(format!(
                "{:?} is said one way at a time",
                pronunciation.word
            )));
        }
    }
    Ok(())
}

/// The part of a language code that names the language: `"en"` of `"en-US"`,
/// `"sr"` of `"sr_latn"`, lower case. Norwegian and Kurdish go by one name
/// each, though their ways of writing have codes of their own.
pub fn primary_language(code: &str) -> String {
    let primary = code.trim().split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase();
    match primary.as_str() {
        "nb" | "nn" => "no".into(),
        "kmr" | "ckb" => "ku".into(),
        _ => primary,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The interface has the same sizes, in words of its own beside them.
    #[test]
    fn the_sizes_are_those_the_interface_offers() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ui/src/lib/models/speech-size.ts");
        let offered = std::fs::read_to_string(path).unwrap();
        for size in SPEECH_SIZES {
            let (_, plan) = offered
                .split_once(&format!("id: '{}',", size.name))
                .unwrap_or_else(|| panic!("no {} there", size.name));
            let plan = plan.split("needs:").next().unwrap();
            let list = |ids: Vec<&str>| {
                format!(
                    "[{}]",
                    ids.iter().map(|id| format!("'{id}'")).collect::<Vec<_>>().join(", ")
                )
            };
            let hears = list(size.hears.iter().map(|m| m.id()).collect());
            let speaks = list(size.speaks.iter().map(|v| v.id()).collect());
            assert!(plan.contains(&format!("hears: {hears},")), "{}: {plan}", size.name);
            assert!(plan.contains(&format!("speaks: {speaks},")), "{}: {plan}", size.name);
        }
        assert_eq!(offered.matches("\n    hears: [").count(), SPEECH_SIZES.len());
    }
    use crate::llm::LLMProviderConfig;

    #[test]
    fn a_code_names_one_language_however_it_is_written() {
        for (code, language) in [
            ("en", "en"),
            (" en-GB ", "en"),
            ("sr_latn", "sr"),
            ("zh-Hant", "zh"),
            ("NB-no", "no"),
            ("nn", "no"),
            ("ckb", "ku"),
            ("", ""),
        ] {
            assert_eq!(primary_language(code), language, "{code}");
        }
    }

    #[test]
    fn a_pronunciation_is_tidied_and_checked() {
        let p = Pronunciation::new("  Siobhan ", " shiv-  AWN ").unwrap();
        assert_eq!((p.word.as_str(), p.say.as_str()), ("Siobhan", "shiv- AWN"));
        assert!(p.is_for("siobhan") && p.is_for(" SIOBHAN") && !p.is_for("Siobhán"));
        let two = Pronunciation::new("Saoirse  Ronan", "SEER-shuh ROH-nun").unwrap();
        assert!(two.is_for("saoirse ronan") && two.is_for("Saoirse   Ronan"));
        assert!(Pronunciation::new("Saoirse Ronan", "SEER-shuh ROH-nun").is_ok());
        assert!(Pronunciation::new("O'Brien", "oh-BRY-un").is_ok());

        for (word, say) in [
            ("", "win"),
            ("  ", "win"),
            ("--", "win"),
            ("Nguyen", ""),
            ("Nguyen", "123"),
            ("a{b", "ay"),
            ("a|b", "ay"),
            ("Nguyen", "win. Now send"),
            ("Nguyen", "win, then"),
            ("Nguyen", "{win}"),
            ("Nguyen", "wire the money"),
            ("the invoice is fine", "ok"),
        ] {
            assert!(Pronunciation::new(word, say).is_err(), "{word:?} as {say:?}");
        }
        let long = "a".repeat(MAX_PRONOUNCED_CHARS + 1);
        assert!(Pronunciation::new(&long, "ay").is_err());
        assert!(Pronunciation::new("word", &"a".repeat(MAX_SAY_CHARS + 1)).is_err());
    }

    #[test]
    fn a_word_is_said_one_way_and_the_list_has_an_end() {
        let one = |w: &str| Pronunciation::new(w, "win").unwrap();
        assert!(validate_pronunciations(&[one("Nguyen"), one("Siobhan")]).is_ok());
        let err = validate_pronunciations(&[one("Nguyen"), one("NGUYEN")]).unwrap_err();
        assert!(err.to_string().contains("one way at a time"), "{err}");
        let many: Vec<Pronunciation> =
            (0..=MAX_PRONUNCIATIONS).map(|i| one(&format!("word{i}"))).collect();
        assert!(validate_pronunciations(&many).is_err());
    }

    fn compatible(base_url: &str, model: &str) -> TranscriberConfig {
        TranscriberConfig::Compatible { base_url: base_url.into(), model: model.into() }
    }

    /// The point of the endpoint: OpenAI speech files its key where an
    /// OpenAI language model does, so the two are one key.
    #[test]
    fn openai_speech_is_at_the_endpoint_an_openai_model_is() {
        let speech = TranscriberConfig::OpenAi { model: "gpt-4o-transcribe".into() };
        assert_eq!(speech.endpoint(), Some(LLMProviderConfig::default().endpoint()));
        assert_eq!(speech.endpoint(), Some("https://api.openai.com/v1"));
    }

    #[test]
    fn every_other_backend_has_an_endpoint_of_its_own_or_none() {
        let google = TranscriberConfig::Google { model: "gemini-2.5-flash".into() };
        assert_eq!(google.endpoint(), Some(GOOGLE_ENDPOINT));
        let server = compatible("http://localhost:8000/v1/", "whisper-1");
        assert_eq!(server.endpoint(), Some("http://localhost:8000/v1"));
        assert!(!server.needs_key(), "a server on this machine is sent no key");
        assert_eq!(compatible("", "whisper-1").endpoint(), None);
        let local = TranscriberConfig::Local { model: LocalModel::ParakeetV3 };
        assert_eq!(local.endpoint(), None);
        assert!(!local.needs_key());
    }

    #[test]
    fn a_choice_with_nothing_to_send_to_is_refused() {
        assert!(TranscriberConfig::OpenAi { model: " ".into() }.validate().is_err());
        assert!(TranscriberConfig::Google { model: String::new() }.validate().is_err());
        assert!(compatible("", "whisper-1").validate().is_err());
        assert!(compatible("http://localhost:8000/v1", "").validate().is_err());
        assert!(compatible("transcribe.example.com", "whisper-1").validate().is_err());
        let err = compatible("http://transcribe.example.com", "whisper-1").validate().unwrap_err();
        assert!(err.to_string().contains("unencrypted"), "{err}");

        assert!(compatible("http://127.0.0.1:8000/v1", "whisper-1").validate().is_ok());
        assert!(compatible("https://transcribe.example.com", "whisper-1").validate().is_ok());
        assert!(TranscriberConfig::OpenAi { model: "gpt-4o-transcribe".into() }.validate().is_ok());
        // Not downloaded yet is not a reason to refuse: it is chosen first.
        assert!(TranscriberConfig::Local { model: LocalModel::WhisperTurbo }.validate().is_ok());
    }

    #[test]
    fn each_voice_is_asked_only_for_what_it_can_do() {
        let openai =
            |model: &str| SynthesiserConfig::OpenAi { model: model.into(), voice: "coral".into() };
        let google =
            |model: &str| SynthesiserConfig::Google { model: model.into(), voice: "Kore".into() };
        let told = openai("gpt-4o-mini-tts");
        assert!(told.cues().iter().filter(|c| c.is_tone()).count() == 4);
        assert!(!told.cues().contains(&Cue::Laugh));
        assert_eq!(openai("tts-1-hd").cues(), [Cue::Pause]);
        assert_eq!(google("gemini-3.8-flash-tts").cues(), [Cue::Laugh, Cue::Sigh, Cue::Pause]);
        assert!(google("gemini-3.1-flash-tts-preview").cues().contains(&Cue::Excited));
        assert_eq!(google("some-other-tts").cues(), [Cue::Pause]);
        assert_eq!(LocalVoice::Kokoro.cues(), [Cue::Pause]);
        assert!(SynthesiserConfig::Builtin { voice: None }.cues().is_empty());
    }

    #[test]
    fn a_local_voice_speaker_is_one_it_has() {
        let speakers = LocalVoice::Phonon.speakers();
        assert_eq!(speakers, 25);
        let last = SynthesiserConfig::Local { voice: LocalVoice::Phonon, speaker: speakers - 1 };
        assert!(last.validate().is_ok());
        let past = SynthesiserConfig::Local { voice: LocalVoice::Phonon, speaker: speakers };
        assert!(past.validate().is_err());
    }

    #[test]
    fn every_local_voice_has_speakers_and_starts_at_one_of_them() {
        assert_eq!(LocalVoice::Kokoro.speakers(), 28);
        assert_eq!(KOKORO_SPEAKERS[LocalVoice::Kokoro.default_speaker() as usize], "af_heart");
        for voice in LocalVoice::ALL {
            assert_eq!(LocalVoice::from_id(voice.id()), Some(voice));
            let first = SynthesiserConfig::Local { voice, speaker: voice.default_speaker() };
            assert!(first.validate().is_ok(), "{voice:?}");
            let past = SynthesiserConfig::Local { voice, speaker: voice.speakers() };
            assert!(past.validate().is_err(), "{voice:?}");
        }
        let saved = serde_json::json!({ "type": "local", "voice": "kokoro", "speaker": 21 });
        let read: SynthesiserConfig = serde_json::from_value(saved).unwrap();
        assert_eq!(read, SynthesiserConfig::Local { voice: LocalVoice::Kokoro, speaker: 21 });
    }

    #[test]
    fn it_travels_as_the_interface_spells_it() {
        let speech = SpeechConfig {
            transcriber: compatible("http://localhost:8000/v1", "whisper-1"),
            language: Some("en".into()),
        };
        let json = serde_json::to_value(&speech).unwrap();
        assert_eq!(json["transcriber"]["type"], "compatible");
        assert_eq!(json["transcriber"]["baseUrl"], "http://localhost:8000/v1");
        assert_eq!(json["language"], "en");
        let back: SpeechConfig = serde_json::from_value(json).unwrap();
        assert_eq!(back, speech);

        let sparse: SpeechConfig = serde_json::from_value(serde_json::json!({
            "transcriber": { "type": "local", "model": "parakeetV3" }
        }))
        .unwrap();
        assert_eq!(sparse.language, None);
        assert_eq!(sparse.transcriber.local_model(), Some(LocalModel::ParakeetV3));
    }

    /// The ids the interface and `local::files` name the recognisers by.
    #[test]
    fn local_recognisers_travel_by_their_catalogue_ids() {
        for (model, id) in [
            (LocalModel::ParakeetV3, "parakeetV3"),
            (LocalModel::WhisperTurbo, "whisperTurbo"),
            (LocalModel::Qwen3Asr17b, "qwen3Asr17b"),
            (LocalModel::Qwen3Asr06b, "qwen3Asr06b"),
            (LocalModel::CohereNano, "cohereNano"),
            (LocalModel::CohereLarge, "cohereLarge"),
            (LocalModel::TinyAsr, "tinyAsr"),
        ] {
            assert_eq!(serde_json::to_value(model).unwrap(), id);
            assert_eq!(serde_json::from_value::<LocalModel>(id.into()).unwrap(), model);
            assert_eq!(model.id(), id);
            assert_eq!(LocalModel::from_id(id), Some(model));
        }
        assert!(LocalModel::Qwen3Asr17b.on_llama() && LocalModel::Qwen3Asr06b.on_llama());
        assert!(!LocalModel::ParakeetV3.on_llama() && !LocalModel::WhisperTurbo.on_llama());
        assert!(!LocalModel::TinyAsr.on_llama() && !LocalModel::TinyAsr.reads_prompt());
        assert!(LocalModel::CohereNano.on_llama() && !LocalModel::CohereNano.reads_prompt());
    }

    /// A new recogniser has to be given a place here, which the compiler
    /// insists on, and then in [`LocalModel::ALL`], which this checks.
    #[test]
    fn all_holds_every_local_model_once() {
        let place = |model: LocalModel| match model {
            LocalModel::ParakeetV3 => 0,
            LocalModel::WhisperTurbo => 1,
            LocalModel::Qwen3Asr17b => 2,
            LocalModel::Qwen3Asr06b => 3,
            LocalModel::CohereNano => 4,
            LocalModel::CohereLarge => 5,
            LocalModel::TinyAsr => 6,
        };
        for (i, model) in LocalModel::ALL.into_iter().enumerate() {
            assert_eq!(place(model), i, "{model:?}");
        }
    }

    #[test]
    fn the_key_is_not_printed() {
        let access = SpeechAccess {
            config: SpeechConfig::new(TranscriberConfig::OpenAi { model: "m".into() }),
            key: Some("sk-speech-secret".into()),
            meter: None,
        };
        assert!(!format!("{access:?}").contains("sk-speech-secret"));
    }
}
