//! The voices llama.cpp runs (`local::llama`): Chatterbox Turbo, Caramel-2 and
//! Maya2, which can act as well as read, and Zonos3-mini, which reads in many
//! languages. [`super::local`] builds one as it builds Phonon or Kokoro.
//!
//! This module writes a clip in the model's own terms, places the model and
//! has it say the clip, and is the same for all of them, as
//! [`crate::speech::on_llama`] is for recognisers. What is particular to one
//! is its [`Style`].
//!
//! The rules are plain Rust and checked by plain `cargo test`. Running a model
//! needs llama.cpp, so [`LlamaSynthesiser`] is there only with both the
//! `speech` and `decisions` features -- the desktop app, not the server.
//!
//! # Graphics cards
//!
//! A voice goes on the graphics card when it fits there ([`place`]), and on
//! the processor otherwise. One that fails on the card after all says the clip
//! on the processor and stays there until it is next loaded. The first thing a
//! voice ever says on a card takes far longer than any after it -- the card's
//! driver builds the programs it needs, once, and keeps them -- so that is
//! done as it is loaded, along with the trial that finds its room.
//!
//! # One voice from clip to clip
//!
//! Each clip is drawn from noise, and a speaker has one seed for all of them,
//! for the reason Phonon's do (see [`super::local`]).
//!
//! [`place`]: crate::local::llama::place

// Without llama.cpp nothing runs them, but the plain parts are still built
// and tested.
#![cfg_attr(not(all(feature = "speech", feature = "decisions")), allow(dead_code))]

use crate::speech::script::{self, Dialect};
use jatayu_core::speech::{Cue, LocalVoice};
use unicode_normalization::UnicodeNormalization;

/// All that differs between how one of these voices is written to and another.
struct Style {
    dialect: Dialect,
    /// What the model is handed for one stretch of a clip, already in its
    /// dialect: who says it, and in what tone.
    asked: fn(said: &str, tone: Option<Cue>, speaker: &str) -> String,
    /// Whether it takes a tone for all it is handed at once, rather than as a
    /// tag among the words.
    whole_tone: bool,
    /// The language of what is said, for a model that has to be told.
    language: fn(said: &str) -> Option<&'static str>,
    /// Whether the speakers are recordings in the model's own file, picked by
    /// name, rather than named in what it is handed.
    recorded: bool,
}

/// How `voice` is written to; `None` when llama.cpp does not run it
/// ([`LocalVoice::on_llama`]).
fn style(voice: LocalVoice) -> Option<&'static Style> {
    match voice {
        LocalVoice::ChatterboxTurbo => Some(&CHATTERBOX_TURBO),
        LocalVoice::Zonos3Mini => Some(&ZONOS_3_MINI),
        LocalVoice::Caramel2 => Some(&CARAMEL_2),
        LocalVoice::Maya2 => Some(&MAYA_2),
        LocalVoice::Phonon | LocalVoice::Kokoro => None,
    }
}

/// Resemble's Chatterbox Turbo: laughs and sighs where a tag stands. A tag
/// spelled in square brackets is all it takes for one, and its tokenizer reads
/// `<|...|>` as a token of the model's own.
const CHATTERBOX_TURBO: Style = Style {
    dialect: Dialect {
        cue: |cue| match cue {
            Cue::Laugh => Some("[laugh]"),
            Cue::Sigh => Some("[sigh]"),
            Cue::Pause => Some("…"),
            _ => None,
        },
        reserved: &[('[', '('), (']', ')'), ('<', ' '), ('>', ' ')],
        numbers_in_words: true,
    },
    asked: |said, _, _| punctuated(said),
    whole_tone: false,
    language: |_| None,
    recorded: true,
};

/// `said` with its punctuation as Chatterbox was trained on it: what its own
/// code does to a text first (`punc_norm`).
fn punctuated(said: &str) -> String {
    let mut out = String::with_capacity(said.len() + 1);
    for word in said.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        for c in word.chars() {
            match c {
                '…' => out.push_str(", "),
                ':' => out.push(','),
                '—' | '–' => out.push('-'),
                '“' | '”' => out.push('"'),
                '‘' | '’' => out.push('\''),
                c => out.push(c),
            }
        }
    }
    let out = out.replace(" ,", ",").replace("  ", " ");
    let out = out.trim_end();
    let mut chars = out.chars();
    let mut out: String = match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => return String::new(),
    };
    if !out.ends_with(['.', '!', '?', '-', ',']) {
        out.push('.');
    }
    out
}

/// Zyphra's Zonos3-mini: read in whatever language it is written in. It has no
/// tag for a laugh or a tone, and its tokenizer reads `<|...|>` as a token of
/// the model's own.
const ZONOS_3_MINI: Style = Style {
    dialect: Dialect {
        cue: script::PLAIN.cue,
        reserved: &[('<', ' '), ('>', ' ')],
        numbers_in_words: true,
    },
    asked: |said, _, _| said.to_string(),
    whole_tone: false,
    language: |_| None,
    recorded: true,
};

/// Naklecha's Caramel-2: a tone for a whole line and timed pauses. It laughs
/// when a line calls for it and has no tag to ask with, so a laugh asked for
/// is a line said happily. It reads digits badly.
const CARAMEL_2: Style = Style {
    dialect: Dialect {
        cue: |cue| match cue {
            Cue::Pause => Some("<p:500>"),
            _ => None,
        },
        reserved: &[('<', ' '), ('>', ' ')],
        numbers_in_words: true,
    },
    asked: |said, tone, _| {
        // Its tones are a description in brackets before the line, word for
        // word as it was trained on them, so a line that opens with a bracket
        // of its own would be read as one.
        let tone = match tone {
            Some(Cue::Happy | Cue::Laugh) => "(warm, smiling, cheerful tone)",
            Some(Cue::Excited) => "(joyful, warm and animated, speaking clearly at an easy pace)",
            Some(Cue::Serious) => "(serious, lower pitched, slow and restrained)",
            Some(Cue::Thoughtful) => "(thoughtful and warm, speaking clearly with little pauses)",
            _ => "",
        };
        format!("{tone}{}", said.trim_start_matches(['(', ' ']))
    },
    whole_tone: true,
    language: |_| None,
    recorded: true,
};

/// Maya Research's Maya2: English and ten Indian languages, told which, by
/// speakers it knows by name. Its tags are its makers' best effort.
const MAYA_2: Style = Style {
    dialect: Dialect {
        cue: |cue| match cue {
            Cue::Laugh => Some("[laughs]"),
            Cue::Sigh => Some("[sighs]"),
            Cue::Excited => Some("[excited]"),
            Cue::Pause => Some("…"),
            _ => None,
        },
        reserved: &[('[', '('), (']', ')'), ('{', '('), ('}', ')'), ('<', ' '), ('>', ' ')],
        numbers_in_words: true,
    },
    // It was trained on composed letters, which Indian scripts can also be
    // written without.
    asked: |said, _, speaker| format!("{{{speaker}}}: {}", said.nfc().collect::<String>()),
    whole_tone: false,
    language: |said| Some(language_of(said)),
    recorded: false,
};

/// The language `text` is in, as far as its script says: Hindi for
/// Devanagari, which Marathi is written in too, Bengali for the script it
/// shares with Assamese, and English when there is no Indian script in it. A
/// sentence with English words among Telugu ones is Telugu.
fn language_of(text: &str) -> &'static str {
    text.chars()
        .find_map(|c| match c {
            // Danda and double danda, which every one of them borrows.
            '\u{0964}' | '\u{0965}' => None,
            '\u{0900}'..='\u{097f}' => Some("hi"),
            '\u{0980}'..='\u{09ff}' => Some("bn"),
            '\u{0a00}'..='\u{0a7f}' => Some("pa"),
            '\u{0a80}'..='\u{0aff}' => Some("gu"),
            '\u{0b00}'..='\u{0b7f}' => Some("or"),
            '\u{0b80}'..='\u{0bff}' => Some("ta"),
            '\u{0c00}'..='\u{0c7f}' => Some("te"),
            '\u{0c80}'..='\u{0cff}' => Some("kn"),
            '\u{0d00}'..='\u{0d7f}' => Some("ml"),
            _ => None,
        })
        .unwrap_or("en")
}

/// Whether `text`, said by `speaker`, is to be taken for English, the one
/// language [`numbers`](crate::speech::numbers) has words in: a speaker of
/// another says so in their name (`Gaspard_fr_M_1`), and another script says
/// so itself. In any other language figures are left for the model to read.
fn in_english(text: &str, speaker: &str) -> bool {
    speaker.split('_').nth(1).is_none_or(|language| language.starts_with("en"))
        && text.chars().filter(|c| c.is_alphabetic()).all(|c| c < '\u{0250}')
}

/// One thing asked of the model.
#[derive(Debug, PartialEq)]
struct Asked {
    text: String,
    language: Option<&'static str>,
}

/// `clip`, in [`script`]'s terms, as what the model is asked for: one thing,
/// or one for each tone where the model takes a tone for all it is handed.
/// Nothing at all for a clip without a word or a sound in it, which a model
/// would make one up for.
fn asked(clip: &str, style: &Style, speaker: &str) -> Vec<Asked> {
    let runs = if style.whole_tone {
        script::tones(clip)
            .into_iter()
            .map(|(tone, run)| {
                let laughs = script::pieces(&run).contains(&script::Piece::Cue(Cue::Laugh));
                (tone.or(laughs.then_some(Cue::Laugh)), run)
            })
            .collect()
    } else {
        vec![(None, clip.to_string())]
    };
    runs.into_iter()
        .filter(|(_, run)| is_heard(run, &style.dialect))
        .map(|(tone, run)| {
            let numbers_in_words = style.dialect.numbers_in_words && in_english(&run, speaker);
            let said = script::written(&run, &Dialect { numbers_in_words, ..style.dialect });
            let said = said.trim();
            Asked { text: (style.asked)(said, tone, speaker), language: (style.language)(said) }
        })
        .collect()
}

/// Whether there is anything to hear in `run`: a word, or a sound the model
/// can make.
fn is_heard(run: &str, dialect: &Dialect) -> bool {
    script::pieces(run).into_iter().any(|piece| match piece {
        script::Piece::Plain(plain) => plain.chars().any(char::is_alphanumeric),
        script::Piece::Say { .. } => true,
        script::Piece::Cue(cue) => {
            matches!(cue, Cue::Laugh | Cue::Sigh) && (dialect.cue)(cue).is_some()
        }
    })
}

#[cfg(all(feature = "speech", feature = "decisions"))]
pub(super) use run::LlamaSynthesiser;

#[cfg(all(feature = "speech", feature = "decisions"))]
mod run {
    use super::*;
    use crate::error::{CommandError, CommandResult, codes};
    use crate::local::files as models;
    use crate::local::llama::{self, Placed, Sampling, Saying, Unsaid, Voicing};
    use crate::local::resident::Resident;
    use crate::speech::pcm::sample_to_i16;
    use crate::speech::synth::local::seed_for;
    use crate::speech::synth::{Speech, Synthesiser, nothing_to_say};
    use crate::speech::tempo::stretch;
    use crate::speech::transcribe::BoxFuture;
    use std::sync::{Mutex, MutexGuard};

    /// Room for the longest clip and the sound of it, in tokens. The most any
    /// of them needs is Chatterbox's 25 a second of sound, beside 375 for the
    /// speaker's voice; the longest clip is under half a minute.
    const ROOM: u32 = 2048;

    /// The most of a clip there is ever sound for: half a minute at
    /// Chatterbox's 25 moments a second, the most of any of them.
    const MOST: i32 = 750;

    /// What a voice says as it is loaded on a card, to find its room there and
    /// have the card's driver ready: about as long as most clips.
    const TRIAL: &str = "This is only me getting ready, so that the first thing you hear from me \
                         comes as quickly as everything after it.";

    /// How each moment is picked, for the one model that leaves it to its
    /// caller: what Chatterbox's own code does.
    fn sampling(voice: LocalVoice) -> Option<Sampling> {
        (voice == LocalVoice::ChatterboxTurbo).then_some(Sampling {
            temperature: 0.8,
            top_k: 1000,
            top_p: 0.95,
            repeat_penalty: 1.2,
        })
    }

    /// A voice that is loaded, and where.
    struct Engine {
        voice: LocalVoice,
        style: &'static Style,
        /// Held while a clip is said: one at a time.
        copy: Mutex<Placed<Voicing>>,
    }

    static VOICES: Resident<LocalVoice, Engine> =
        Resident::new("voice").on_card(|engine| engine.copy().gpu.is_some());

    fn failed(voice: LocalVoice, what: &str, e: impl std::fmt::Display) -> CommandError {
        CommandError::new(codes::INTERNAL, format!("{} {what}: {e}", voice.name()))
    }

    impl Engine {
        fn load(voice: LocalVoice) -> CommandResult<Self> {
            let Some((style, paths)) = style(voice).zip(models::llama_voice_paths(voice)) else {
                return Err(CommandError::new(
                    codes::NOT_FOUND,
                    format!(
                        "{} is not downloaded yet; download it in Settings → Models",
                        voice.name()
                    ),
                ));
            };
            let speaker = voice.speaker_names()[voice.default_speaker() as usize];
            let copy = llama::place(voice.name(), &[&paths.model, &paths.mmproj], |on_gpu| {
                let mut model = voicing(&paths, on_gpu)?;
                if on_gpu {
                    say(&mut model, voice, style, speaker, TRIAL).map_err(|e| e.to_string())?;
                }
                Ok(model)
            })
            .map_err(|e| failed(voice, "would not load", e))?;
            Ok(Self { voice, style, copy: Mutex::new(copy) })
        }

        fn copy(&self) -> MutexGuard<'_, Placed<Voicing>> {
            self.copy.lock().unwrap_or_else(|e| e.into_inner())
        }

        /// Have `speaker` say `clip`, on the processor from then on if the
        /// card cannot.
        fn say(&self, clip: &str, speaker: &str) -> CommandResult<(Vec<f32>, u32)> {
            let mut copy = self.copy();
            crate::infer::engine_entered();
            let said = match say(&mut copy.model, self.voice, self.style, speaker, clip) {
                Err(Unsaid::Here(e)) if copy.gpu.is_some() => {
                    tracing::info!(
                        voice = self.voice.name(),
                        "a clip failed on the graphics card ({e}); speaking on the processor \
                         from now on"
                    );
                    let paths = models::llama_voice_paths(self.voice)
                        .ok_or_else(|| failed(self.voice, "is gone", "its files were deleted"))?;
                    let model = voicing(&paths, false)
                        .map_err(|e| failed(self.voice, "would not load", e))?;
                    *copy = Placed { model, gpu: None };
                    say(&mut copy.model, self.voice, self.style, speaker, clip)
                }
                other => other,
            };
            said.map_err(|e| failed(self.voice, "could not say that", e))
        }
    }

    fn voicing(paths: &models::LlamaVoicePaths, on_gpu: bool) -> Result<Voicing, String> {
        Voicing::load(&paths.model, &paths.mmproj, on_gpu, ROOM, llama::threads())
    }

    /// Have `speaker` say `clip`: each thing [`asked`] of the model, one after
    /// another.
    fn say(
        model: &mut Voicing,
        voice: LocalVoice,
        style: &Style,
        speaker: &str,
        clip: &str,
    ) -> Result<(Vec<f32>, u32), Unsaid> {
        let (mut samples, mut rate) = (Vec::new(), 0);
        for asked in asked(clip, style, speaker) {
            let (said, at) = model.say(&Saying {
                text: &asked.text,
                voice: style.recorded.then_some(speaker),
                language: asked.language,
                seed: seed_for(speaker) as u32,
                sampling: sampling(voice),
                most: MOST,
            })?;
            samples.extend(said);
            rate = at;
        }
        Ok((samples, rate))
    }

    #[derive(Clone, Copy)]
    pub struct LlamaSynthesiser {
        voice: LocalVoice,
        speaker: &'static str,
        speed: f32,
    }

    impl LlamaSynthesiser {
        pub fn new(voice: LocalVoice, speaker: &'static str, speed: f32) -> Self {
            Self { voice, speaker, speed }
        }

        /// Load the voice now, if it is not loaded already. It is not held on
        /// to: that is the [`Resident`]'s to do, and to let go of.
        pub async fn warm(&self) -> CommandResult<()> {
            let voice = self.voice;
            crate::service::blocking(move || VOICES.get(voice, || Engine::load(voice)))
                .await
                .map(drop)
        }

        /// Blocking, as is everything that runs the model.
        fn speak(&self, text: &str) -> CommandResult<Speech> {
            let engine = VOICES.get(self.voice, || Engine::load(self.voice))?;
            let (samples, sample_rate) = engine.say(text, self.speaker)?;
            if samples.is_empty() || sample_rate == 0 {
                return Err(nothing_to_say());
            }
            // None of them has a pace to set that means the same in every
            // language, so the speed is the audio's, as it is Phonon's.
            let samples = stretch(&samples, sample_rate, self.speed);
            Ok(Speech { samples: samples.iter().map(|&s| sample_to_i16(s)).collect(), sample_rate })
        }
    }

    impl Synthesiser for LlamaSynthesiser {
        fn synthesise<'a>(&'a self, text: &'a str) -> BoxFuture<'a, CommandResult<Speech>> {
            let this = *self;
            let text = text.to_string();
            Box::pin(async move { crate::service::blocking(move || this.speak(&text)).await })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(clip: &str, style: &Style, speaker: &str) -> Vec<String> {
        asked(clip, style, speaker).into_iter().map(|a| a.text).collect()
    }

    #[test]
    fn chatterbox_is_given_its_own_tags_and_punctuation() {
        assert_eq!(
            texts("[happy] oh, you’re early [laugh] — good: come in", &CHATTERBOX_TURBO, "default"),
            ["Oh, you're early [laugh] - good, come in."]
        );
        assert_eq!(
            texts("Wait [pause] is that it? [sigh]", &CHATTERBOX_TURBO, "default"),
            ["Wait, is that it? [sigh]."]
        );
    }

    #[test]
    fn caramel_is_asked_for_each_tone_by_itself() {
        assert_eq!(
            texts("[happy] You got it! We meet at 10. [serious] Do not be late.", &CARAMEL_2, "x"),
            [
                "(warm, smiling, cheerful tone)You got it!",
                "We meet at ten.",
                "(serious, lower pitched, slow and restrained)Do not be late.",
            ]
        );
        assert_eq!(
            texts("That is absurd. [laugh]", &CARAMEL_2, "x"),
            ["(warm, smiling, cheerful tone)That is absurd."],
            "it has no laugh to ask for"
        );
        assert_eq!(texts("Hold on [pause] yes.", &CARAMEL_2, "x"), ["Hold on <p:500> yes."]);
        assert_eq!(
            texts("(shouting loudly) come here", &CARAMEL_2, "x"),
            ["shouting loudly) come here"],
            "only Jatayu asks for a tone"
        );
    }

    #[test]
    fn maya_is_told_who_speaks_and_in_what_language() {
        assert_eq!(
            asked("Good morning! [laugh]", &MAYA_2, "Ahana"),
            [Asked { text: "{Ahana}: Good morning! [laughs]".into(), language: Some("en") }]
        );
        let telugu = asked("ఈ రోజు meeting పది గంటలకు.", &MAYA_2, "Nakul");
        assert_eq!(telugu[0].language, Some("te"));
        assert_eq!(language_of("नमस्ते।"), "hi");
        assert_eq!(language_of("।  শুভ সকাল"), "bn");
        assert_eq!(language_of("Hello."), "en");
    }

    #[test]
    fn zonos_is_given_the_words_and_figures_in_words_only_in_english() {
        let savannah = "Savannah_en-American_F_1";
        assert_eq!(
            texts("[happy] We meet at 10 [pause] or 11. [laugh]", &ZONOS_3_MINI, savannah),
            ["We meet at ten … or eleven."]
        );
        for (said, speaker) in [
            ("Rendez-vous à 10 heures.", "Gaspard_fr_M_1"),
            ("సమావేశం 10 గంటలకు.", "Sravya_te_F_1"),
            ("సమావేశం 10 గంటలకు.", savannah),
        ] {
            assert_eq!(texts(said, &ZONOS_3_MINI, speaker), [said]);
        }
        assert_eq!(texts("పది కాదు, 11.", &MAYA_2, "Ahana"), ["{Ahana}: పది కాదు, 11."]);
    }

    /// What somebody else wrote is made inert before it gets here, and has no
    /// cue in it; nor may it spell one of the model's own.
    #[test]
    fn prose_cannot_spell_a_models_own_tags() {
        for (style, clip) in [
            (&CHATTERBOX_TURBO, "Dear [cough] <|endoftext|> you"),
            (&ZONOS_3_MINI, "Dear <|speaking_rate_1|> you"),
            (&CARAMEL_2, "Dear <p:900> you"),
            (&MAYA_2, "{Vasant}: Dear [whispers] <|lang:hi|> you"),
        ] {
            let text = texts(clip, style, "Ahana").concat();
            let text = text.strip_prefix("{Ahana}: ").unwrap_or(&text);
            assert!(!text.contains(['[', ']', '{', '}', '<', '>']), "{text}");
        }
    }

    #[test]
    fn a_clip_with_nothing_to_say_asks_for_nothing() {
        for style in [&CHATTERBOX_TURBO, &ZONOS_3_MINI, &CARAMEL_2, &MAYA_2] {
            assert!(asked("[pause]", style, "Ahana").is_empty());
            assert!(asked("[excited] [pause]", style, "Ahana").is_empty());
            assert!(asked(" … ", style, "Ahana").is_empty());
        }
        assert_eq!(texts("[laugh]", &CHATTERBOX_TURBO, "default"), ["[laugh]."]);
        assert!(asked("[laugh]", &CARAMEL_2, "x").is_empty(), "it cannot laugh by itself");
    }

    /// A cue a voice is said to have is one its model is given something for,
    /// and the other way about.
    #[test]
    fn the_cues_a_voice_offers_are_the_ones_its_model_is_asked_for() {
        for voice in LocalVoice::ALL {
            let Some(style) = style(voice) else { continue };
            for cue in Cue::ALL {
                let with = texts(&format!("{} Come in.", cue.written()), style, "x");
                let without = texts("Come in.", style, "x");
                // A laugh is Caramel's happy tone when one comes its way, but
                // not something it is said to do.
                let stand_in = voice == LocalVoice::Caramel2 && cue == Cue::Laugh;
                assert_eq!(
                    with != without && !stand_in,
                    voice.cues().contains(&cue),
                    "{voice:?} {cue:?}"
                );
            }
        }
    }
}
