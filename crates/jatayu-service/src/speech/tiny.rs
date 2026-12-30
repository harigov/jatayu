//! TinyASR: a small recogniser that runs on the processor, about 120 MB of
//! memory a pack, run by the pure-Rust `tinyasr` crate (`vendor/tinyasr`).
//!
//! It recognises in exactly one language at a time, given before it starts,
//! and it comes as packs, one for each group of languages
//! ([`crate::local::files::PACKS`]). So everything here begins by settling
//! which language: the one asked for, or the only one that is downloaded, or
//! the one `tinylid` hears among those that are.
//!
//! Words to expect are boosted during its beam search, as Parakeet's are; it
//! reads no prompt, so it cannot write one back.

use crate::error::{CommandError, CommandResult, codes};
use crate::local::files::{Pack, pack_for};
use jatayu_core::speech::primary_language;

#[cfg(feature = "speech")]
pub use engine::Tiny;

/// Why `language` cannot be heard with what is downloaded: its pack is not
/// here, or TinyASR has none.
pub(crate) fn missing(language: &str) -> CommandError {
    match pack_for(language) {
        Some(pack) => CommandError::new(
            codes::NOT_FOUND,
            format!(
                "TinyASR for {} isn’t downloaded yet. Download it in Settings → Models.",
                pack.name()
            ),
        ),
        None => CommandError::new(
            codes::INVALID,
            format!(
                "TinyASR doesn’t know the language “{language}”. Choose another speech model in \
                 Settings → Models."
            ),
        ),
    }
}

/// How to hear a stretch of audio.
#[cfg_attr(not(feature = "speech"), allow(dead_code))]
enum Choice {
    /// With this pack, as this one of its codes.
    Heard(&'static Pack, &'static str),
    /// Ask `tinylid` which of these codes it is.
    Detect(Vec<&'static str>),
}

/// The first of the `installed` packs that has `language`, and its code for
/// it.
#[cfg_attr(not(feature = "speech"), allow(dead_code))]
fn holding(
    installed: &[&'static Pack],
    language: &str,
) -> CommandResult<(&'static Pack, &'static str)> {
    installed
        .iter()
        .find_map(|&pack| Some((pack, pack.code_for(language)?)))
        .ok_or_else(|| missing(language))
}

/// What to do with audio said to be in `language`, or in no language anybody
/// named, given the `installed` packs.
#[cfg_attr(not(feature = "speech"), allow(dead_code))]
fn choose(installed: &[&'static Pack], language: Option<&str>) -> CommandResult<Choice> {
    if let Some(language) = language {
        let (pack, code) = holding(installed, language)?;
        return Ok(Choice::Heard(pack, code));
    }
    let known: Vec<&'static str> =
        installed.iter().flat_map(|pack| pack.languages.iter().copied()).collect();
    let (Some(&pack), Some(&first)) = (installed.first(), known.first()) else {
        return Err(CommandError::new(codes::NOT_FOUND, "TinyASR isn’t downloaded yet"));
    };
    // One language, however many ways of writing it: nothing to tell apart.
    let only = primary_language(first);
    if known.iter().all(|code| primary_language(code) == only) {
        return Ok(Choice::Heard(pack, first));
    }
    Ok(Choice::Detect(known))
}

#[cfg(feature = "speech")]
mod engine {
    use super::{Choice, choose, holding};
    use crate::error::{CommandError, CommandResult, codes};
    use crate::local::files::{Pack, installed_packs};
    use std::sync::Mutex;

    /// How many packs are kept in memory: somebody who speaks two languages
    /// goes between them without a pack being read again each time.
    const KEPT: usize = 2;

    /// TinyASR's loaded packs, and `tinylid` once it has been needed. One at
    /// a time is heard, as with the other recognisers.
    pub struct Tiny {
        loaded: Mutex<Loaded>,
    }

    #[derive(Default)]
    struct Loaded {
        /// The one used last is last.
        packs: Vec<(&'static str, tinyasr::Models)>,
        language_id: Option<tinyasr::lid::Model>,
    }

    fn threads() -> usize {
        crate::speech::local::worker_threads() as usize
    }

    fn not_loaded(what: &str, why: impl std::fmt::Display) -> CommandError {
        CommandError::new(codes::INTERNAL, format!("could not load TinyASR’s {what}: {why}"))
    }

    impl Loaded {
        /// `pack`'s models, read from disk when they are not in memory,
        /// letting go of the pack unused longest.
        fn models(&mut self, pack: &'static Pack) -> CommandResult<&tinyasr::Models> {
            match self.packs.iter().position(|(id, _)| *id == pack.id()) {
                Some(at) => {
                    let used = self.packs.remove(at);
                    self.packs.push(used);
                }
                None => {
                    // Before the next is read, so that there are never more.
                    if self.packs.len() == KEPT {
                        self.packs.remove(0);
                    }
                    let paths = pack.paths();
                    let mut models = tinyasr::Models::load_file(&paths.recogniser, &paths.vad)
                        .map_err(|e| not_loaded(pack.name(), e))?;
                    models.set_threads(threads());
                    self.packs.push((pack.id(), models));
                }
            }
            Ok(&self.packs[self.packs.len() - 1].1)
        }

        /// `tinylid`, from `pack`'s copy of it: every pack's is the same.
        fn language_id(&mut self, pack: &'static Pack) -> CommandResult<&tinyasr::lid::Model> {
            let model = match self.language_id.take() {
                Some(model) => model,
                None => {
                    let paths = pack.paths();
                    let failed = |why: &str| not_loaded("language detector", why);
                    let mut model =
                        tinyasr::lid::Model::from_file(&paths.language_id).map_err(failed)?;
                    let vad =
                        std::fs::read(&paths.vad).map_err(|e| failed(e.to_string().as_str()))?;
                    model.set_vad(&vad).map_err(failed)?;
                    model.set_threads(threads());
                    model
                }
            };
            Ok(self.language_id.insert(model))
        }
    }

    impl Tiny {
        /// Ready to listen, with the pack read already when there is only one
        /// it could be. Blocking.
        pub fn load() -> CommandResult<Self> {
            let mut loaded = Loaded::default();
            if let [only] = installed_packs().as_slice() {
                loaded.models(only)?;
            }
            Ok(Self { loaded: Mutex::new(loaded) })
        }

        /// The words in `samples`, 16 kHz mono, heard in `language` or in
        /// whichever downloaded language it sounds like, told to expect
        /// `expected`. Nothing when no language can be heard in it. Blocking.
        pub fn transcribe(
            &self,
            samples: &[f32],
            language: Option<&str>,
            expected: &[String],
        ) -> CommandResult<String> {
            let installed = installed_packs();
            let mut loaded = self.loaded.lock().unwrap_or_else(|e| e.into_inner());
            crate::infer::engine_entered();
            let (pack, code) = match choose(&installed, language)? {
                Choice::Heard(pack, code) => (pack, code),
                Choice::Detect(candidates) => {
                    // `choose` detects only among packs that are here.
                    let detector = loaded.language_id(installed[0])?;
                    let Some((heard, _)) = detector.detect(samples, &candidates) else {
                        return Ok(String::new());
                    };
                    holding(&installed, &heard)?
                }
            };
            let models = loaded.models(pack)?;
            let mut transcription =
                tinyasr::Transcription::new(models, code, tinyasr::DEFAULT_BEAM)
                    .map_err(|e| CommandError::new(codes::INTERNAL, e))?;
            let phrases: Vec<&str> = expected.iter().map(String::as_str).collect();
            transcription.set_context_phrases(&phrases, tinyasr::DEFAULT_CONTEXT_SCORE);
            transcription.push(samples);
            transcription.finish();
            Ok(text_of(transcription.flatten()))
        }
    }

    /// The words as one line: a space between them, but for those written
    /// without one (Chinese characters, Khmer syllables).
    fn text_of(words: impl Iterator<Item = tinyasr::Word>) -> String {
        let mut text = String::new();
        for word in words {
            if !word.join && !text.is_empty() {
                text.push(' ');
            }
            text.push_str(&word.text);
        }
        text
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn word(text: &str, join: bool) -> tinyasr::Word {
            tinyasr::Word { text: text.into(), start: 0.0, end: 0.0, join }
        }

        #[test]
        fn words_are_spaced_except_where_the_writing_has_no_spaces() {
            let spaced = [word("add", false), word("milk", false)];
            assert_eq!(text_of(spaced.into_iter()), "add milk");
            let joined = [word("牛", false), word("奶", true)];
            assert_eq!(text_of(joined.into_iter()), "牛奶");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::files::pack;

    fn packs(ids: &[&str]) -> Vec<&'static Pack> {
        ids.iter().map(|id| pack(id).expect("a pack")).collect()
    }

    #[test]
    fn a_named_language_is_heard_with_the_pack_that_is_downloaded() {
        // Not the pack English would be fetched from, but the one here.
        let here = packs(&["tinyAsr.en-ru-uk"]);
        let Ok(Choice::Heard(pack, code)) = choose(&here, Some("en-GB")) else {
            panic!("English is downloaded")
        };
        assert_eq!((pack.id(), code), ("tinyAsr.en-ru-uk", "en"));
    }

    #[test]
    fn a_language_that_is_not_downloaded_or_not_known_is_named() {
        let here = packs(&["tinyAsr.en-es-it-pt"]);
        let Err(error) = choose(&here, Some("te")) else { panic!("Telugu is not downloaded") };
        assert_eq!(error.code, codes::NOT_FOUND);
        assert!(error.message.contains("Telugu"), "{}", error.message);
        let Err(error) = choose(&here, Some("sw")) else { panic!("there is no Swahili") };
        assert_eq!(error.code, codes::INVALID);
        assert!(error.message.contains("“sw”"), "{}", error.message);
    }

    #[test]
    fn with_one_language_downloaded_there_is_nothing_to_detect() {
        let Ok(Choice::Heard(_, code)) = choose(&packs(&["tinyAsr.zh"]), None) else {
            panic!("two ways of writing Chinese are one language")
        };
        assert_eq!(code, "zh-Hans");
    }

    #[test]
    fn with_several_the_language_is_detected_among_what_is_downloaded() {
        let here = packs(&["tinyAsr.fr-de", "tinyAsr.ta-te-kn-ml"]);
        let Ok(Choice::Detect(among)) = choose(&here, None) else { panic!("six languages") };
        assert_eq!(among, ["fr", "de", "ta", "te", "kn", "ml"]);
    }

    #[test]
    fn with_nothing_downloaded_there_is_nothing_to_hear_with() {
        assert!(choose(&[], None).is_err());
        assert!(choose(&[], Some("en")).is_err());
    }
}
