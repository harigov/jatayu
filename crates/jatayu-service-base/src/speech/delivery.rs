//! How every voice is made to say things the same way: the words the person
//! has said how to say marked for it, the pause after each sentence cut to the
//! one its ending asks for, and how fast it makes speech timed.

use super::pace;
use super::script::{self, Book, LINE_END};
use super::synth::{Speech, Synthesiser, nothing_to_say};
use super::transcribe::BoxFuture;
use crate::error::CommandResult;
use jatayu_core::speech::Cue;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tokio::time::Instant;

/// The fewest characters a clip must have to be timed: a phrase of a few
/// words is mostly what it costs to ask a voice for anything at all, and
/// would make the voice look slower than it is at a sentence.
const MIN_TIMED: usize = 30;

/// The fastest a voice is believed to be, in characters a second, however
/// fast a clip came back: a clock too coarse to time it would have it making
/// speech in no time.
const MAX_RATE: f64 = 1000.0;

/// How many of the clips timed last a voice's rate is read from.
const TIMED: usize = 5;

/// How fast a voice has been making speech: characters made a second.
///
/// The middle of the last [`TIMED`] clips timed, the slower of the two middles
/// when there are an even number. A clip that took longer than it should --
/// the model loaded again after a rest, a wait behind other speech, a retry
/// over the network -- moves nothing, and neither does one that came back
/// quicker; a computer that has become busy shows within three clips, which
/// the narrator (`jatayu_service::speech::narrate`)'s margin is there to cover.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rate(VecDeque<f64>);

impl Rate {
    fn timed(&mut self, chars: usize, took: Duration) {
        let rate = (chars as f64 / took.as_secs_f64().max(f64::MIN_POSITIVE)).min(MAX_RATE);
        if self.0.len() == TIMED {
            self.0.pop_front();
        }
        self.0.push_back(rate);
    }

    fn rate(&self) -> Option<f64> {
        let mut rates: Vec<f64> = self.0.iter().copied().collect();
        rates.sort_by(f64::total_cmp);
        rates.get(rates.len().saturating_sub(1) / 2).copied()
    }
}

/// How fast each voice has been. Every use of a voice in this process -- a
/// voice session, Listen at its own speed, a podcast's hosts -- is built
/// afresh, and shares this, so each starts knowing. Kept by engine rather
/// than by speaker or speed: what a clip costs is the model's.
static RATES: LazyLock<Mutex<HashMap<String, Arc<Mutex<Rate>>>>> = LazyLock::new(Mutex::default);

pub fn rate_of(engine: String) -> Arc<Mutex<Rate>> {
    RATES.lock().unwrap_or_else(|e| e.into_inner()).entry(engine).or_default().clone()
}

/// A voice as everything that talks uses it.
///
/// Hands the voice each sentence with the person's pronunciations marked in
/// it and the line-end mark taken off, and hands back the audio with the
/// voice's own silence round it replaced by the pause the sentence's ending
/// asks for -- shorter at a faster speed, as everything else is. And times
/// the voice ([`Synthesiser::rate`]).
///
/// A sentence with no words and nothing this voice can act -- a tone with
/// nothing to colour, a pause, a laugh a voice cannot make -- is not handed
/// over: it is a beat of silence, longer for a pause. Not an error, since
/// nothing went wrong: the narrator would sound its trouble tone for one.
pub struct Delivery {
    pub voice: Arc<dyn Synthesiser>,
    pub book: Book,
    pub speed: f32,
    pub rate: Arc<Mutex<Rate>>,
    pub cues: &'static [Cue],
}

impl Synthesiser for Delivery {
    fn synthesise<'a>(&'a self, text: &'a str) -> BoxFuture<'a, CommandResult<Speech>> {
        Box::pin(async move {
            let ended_line = text.trim_end().ends_with(LINE_END);
            let words: String = text.chars().filter(|&c| c != LINE_END).collect();
            let shown = script::shown(&words);
            let speed = self.speed.clamp(0.5, 2.0);
            if shown.trim().is_empty() {
                let cues: Vec<Cue> = script::pieces(&words)
                    .into_iter()
                    .filter_map(|piece| match piece {
                        script::Piece::Cue(cue) => Some(cue),
                        _ => None,
                    })
                    .collect();
                if cues.is_empty() {
                    return Err(nothing_to_say());
                }
                let heard = |cue: &Cue| matches!(cue, Cue::Laugh | Cue::Sigh);
                if !cues.iter().any(|cue| heard(cue) && self.cues.contains(cue)) {
                    let beat = if cues.contains(&Cue::Pause) { "…" } else { "" };
                    let pause = script::pause_after_shown(beat, ended_line).div_f32(speed);
                    let nothing = Speech { samples: Vec::new(), sample_rate: SILENCE_RATE };
                    return Ok(pace::paced(nothing, pause));
                }
            }
            let pause = script::pause_after_shown(&shown, ended_line).div_f32(speed);
            let started = Instant::now();
            let speech = self.voice.synthesise(&self.book.mark(&words)).await?;
            let chars = words.chars().count();
            if chars >= MIN_TIMED {
                self.rate.lock().unwrap_or_else(|e| e.into_inner()).timed(chars, started.elapsed());
            }
            Ok(pace::paced(speech, pause))
        })
    }

    fn rate(&self) -> Option<f64> {
        self.rate.lock().unwrap_or_else(|e| e.into_inner()).rate()
    }

    fn cues(&self) -> &'static [Cue] {
        self.cues
    }
}

/// The rate silence made here is at: anything does, whoever plays it
/// resamples.
const SILENCE_RATE: u32 = 24_000;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::codes;
    use jatayu_core::speech::{LocalVoice, Pronunciation};

    /// A voice that keeps what it was handed and says a short tone with a
    /// long silence after it, as Phonon would.
    #[derive(Default)]
    struct Heard(Mutex<Vec<String>>);

    impl Synthesiser for Heard {
        fn synthesise<'a>(&'a self, text: &'a str) -> BoxFuture<'a, CommandResult<Speech>> {
            self.0.lock().unwrap().push(text.to_string());
            Box::pin(async move {
                let mut samples: Vec<i16> =
                    (0..2400).map(|i| if i % 20 < 10 { 6000 } else { -6000 }).collect();
                samples.extend(vec![0; 12_000]);
                Ok(Speech { samples, sample_rate: 24_000 })
            })
        }
    }

    fn delivery(heard: Arc<Heard>, speed: f32) -> Delivery {
        let pronunciations = [Pronunciation::new("Nguyen", "win").unwrap()];
        Delivery {
            voice: heard,
            book: Book::new(&pronunciations),
            speed,
            rate: Arc::default(),
            cues: LocalVoice::Phonon.cues(),
        }
    }

    /// A voice that takes a hundredth of a second over each character.
    struct Slow;

    impl Synthesiser for Slow {
        fn synthesise<'a>(&'a self, text: &'a str) -> BoxFuture<'a, CommandResult<Speech>> {
            Box::pin(async move {
                tokio::time::sleep(Duration::from_millis(10) * text.chars().count() as u32).await;
                Ok(Speech { samples: vec![1000; 2400], sample_rate: 24_000 })
            })
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_voice_is_timed_by_the_sentences_it_makes_and_not_by_a_few_words() {
        let voice = Delivery {
            voice: Arc::new(Slow),
            book: Book::new(&[]),
            speed: 1.0,
            rate: Arc::default(),
            cues: &[],
        };
        assert_eq!(voice.rate(), None);
        voice.synthesise("Okay, one sec.").await.unwrap();
        assert_eq!(voice.rate(), None, "a phrase is mostly the cost of asking");
        voice.synthesise("You have the dentist at nine in the morning.").await.unwrap();
        assert_eq!(voice.rate(), Some(100.0));
    }

    #[test]
    fn a_rate_is_the_middle_of_the_last_clips_so_one_slow_clip_moves_nothing() {
        let second = Duration::from_secs(1);
        let mut rate = Rate::default();
        assert_eq!(rate.rate(), None);
        rate.timed(100, second);
        assert_eq!(rate.rate(), Some(100.0), "the first clip timed is believed");
        rate.timed(140, second);
        assert_eq!(rate.rate(), Some(100.0), "the slower of two");
        rate.timed(130, second);
        rate.timed(135, second);
        rate.timed(10, second);
        assert_eq!(rate.rate(), Some(130.0), "a model loaded again moves nothing");
        rate.timed(40, second);
        rate.timed(40, second);
        assert_eq!(rate.rate(), Some(40.0), "a computer that has become busy shows");

        let mut instant = Rate::default();
        instant.timed(40, Duration::ZERO);
        assert_eq!(instant.rate(), Some(MAX_RATE), "made in no time");
    }

    #[tokio::test]
    async fn a_voice_is_handed_the_sentence_with_the_person_s_words_marked() {
        let heard = Arc::new(Heard::default());
        let voice = delivery(heard.clone(), 1.0);
        voice.synthesise("Ask Nguyen and {Siobhan|shiv-AWN}.¶").await.unwrap();
        assert_eq!(*heard.0.lock().unwrap(), ["Ask {Nguyen|win} and {Siobhan|shiv-AWN}."]);
        // Nothing but the line end is nothing to say, and is not handed over.
        let err = voice.synthesise(" ¶").await.unwrap_err();
        assert_eq!(err.code, codes::INVALID);
        assert_eq!(heard.0.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_cue_alone_that_the_voice_cannot_do_is_a_beat_of_silence() {
        let heard = Arc::new(Heard::default());
        let voice = delivery(heard.clone(), 1.0);
        let tone = voice.synthesise("[happy]").await.unwrap();
        let pause = voice.synthesise("[pause]¶").await.unwrap();
        assert!(!tone.samples.is_empty() && tone.samples.iter().all(|&s| s == 0));
        assert!(pause.samples.len() > tone.samples.len());
        assert!(voice.synthesise("[laugh]").await.is_ok());
        assert!(heard.0.lock().unwrap().is_empty(), "the voice is asked for none of it");

        let actor = Delivery { cues: &[Cue::Laugh], ..delivery(heard.clone(), 1.0) };
        actor.synthesise("[laugh]").await.unwrap();
        assert_eq!(*heard.0.lock().unwrap(), ["[laugh]"]);
    }

    #[tokio::test]
    async fn the_pause_after_is_the_sentence_s_and_shorter_when_faster() {
        let length = |speech: &Speech| speech.samples.len() as f32 / speech.sample_rate as f32;
        let heard = Arc::new(Heard::default());
        let normal = delivery(heard.clone(), 1.0);
        let sentence = length(&normal.synthesise("Done.").await.unwrap());
        let line = length(&normal.synthesise("Done.¶").await.unwrap());
        // 0.1 s of tone and the trimmed tail, then the pause: never the
        // voice's own half second.
        assert!((0.45..0.55).contains(&sentence), "{sentence}");
        assert!(line > sentence + 0.2, "{line} after a line, {sentence} after a sentence");
        let quick = length(&delivery(heard, 2.0).synthesise("Done.").await.unwrap());
        assert!(quick < sentence - 0.1, "{quick} at twice the speed, {sentence} at its own");
    }
}
