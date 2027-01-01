//! From words to audio.
//!
//! Three kinds of voice, one [`Synthesiser`]:
//!
//! - **OpenAI, or anything that speaks its dialect** ([`remote`]).
//!   `POST {base}/audio/speech` with the words, a model and a voice, answered
//!   with a WAV. OpenAI's own voices, and open-source ones run as a server of
//!   their own (Kokoro-FastAPI, Speaches, LocalAI), are the same request at
//!   different addresses, as [`crate::speech::transcribe::openai`] is for
//!   transcription. `wav` is asked for rather than `mp3` or `opus` because it
//!   is the one format that can be read here without a codec; reading it is
//!   [`crate::speech::wav`]'s.
//! - **Gemini's speech models** ([`gemini`]): `generateContent` asked for
//!   audio, one of Google's prebuilt voices by name, read as WAV or bare PCM.
//! - **A voice on this computer** ([`local`], feature `speech`): Gradium's
//!   Phonon 31M, run by `ptts`, hexgrad's Kokoro 82M, run by sherpa-onnx
//!   ([`kokoro`]), or one of three that act, run by llama.cpp ([`on_llama`]):
//!   Chatterbox Turbo, Caramel-2 and Maya2. Held in a
//!   [`Resident`](crate::local::resident::Resident), so it is loaded for the
//!   first sentence and let go of once nobody has needed a voice for a while.
//!
//! What is said, and who hears it, is the caller's: this turns one piece of
//! text into one stretch of audio.
//!
//! Every voice is built inside a [`Delivery`], which is what makes them say
//! things the same way: the words the person has said how to say marked for
//! the voice, and the pause after each sentence cut to the one its ending
//! asks for ([`pace`]). The text a voice is handed is a sentence in
//! [`script`](crate::speech::script)'s terms -- prose, and perhaps a
//! `{word|respelling}` or a cue such as `[laugh]` -- which each voice says in
//! its own way, or leaves out.

mod gemini;
mod kokoro;
pub(crate) mod local;
mod on_llama;
mod pace;
mod remote;
mod steady;

pub use gemini::GeminiSynthesiser;
pub use remote::OpenAiSynthesiser;
pub use steady::{MakeBackup, Steady};

use super::script::{self, Book, LINE_END};
use super::transcribe::BoxFuture;
use crate::error::{CommandError, CommandResult, codes};
use jatayu_core::speech::{Cue, SynthesiserConfig, VoiceAccess};
use jatayu_core::usage::{Counts, Meter};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::Duration;
use tokio::time::Instant;

/// A stretch of synthesised speech, mono.
#[derive(Debug, Clone, PartialEq)]
pub struct Speech {
    pub samples: Vec<i16>,
    pub sample_rate: u32,
}

/// Where the pieces of a clip go as they are made
/// ([`Synthesiser::synthesise_in_pieces`]). Called from the task that is making
/// it, which it must not hold up.
pub type HandOver<'a> = &'a (dyn Fn(Speech) + Send + Sync);

/// Turns words into speech.
///
/// A voice says what it is handed in one go, up to
/// [`MAX_CLIP`](crate::speech::text::MAX_CLIP) characters: where speech is
/// cut is the [narrator](crate::speech::narrate)'s to decide, since a voice
/// starts afresh wherever it is cut -- the same pitch and the same fall, like
/// a list being read out -- and the narrator hands over as much at once as
/// there is time to make. A voice whose engine cuts text into pieces of its
/// own is told not to below that: Phonon's `ptts` makes pieces of about one
/// long sentence unless told otherwise, and Kokoro's run of phonemes is cut
/// only past what a clip comes to.
pub trait Synthesiser: Send + Sync {
    fn synthesise<'a>(&'a self, text: &'a str) -> BoxFuture<'a, CommandResult<Speech>>;

    /// [`Synthesiser::synthesise`], a piece at a time: every piece but the last
    /// goes to `hand_over` as it is made, and the last, which may have nothing
    /// in it, is the answer. One after another they are the clip, all at one
    /// sample rate. A voice that makes a clip all at once answers with the whole
    /// of it, which is what this does until it is said otherwise; one that wraps
    /// another passes this on.
    ///
    /// Dropping the future stops the making, for a voice that can stop: the
    /// words of a reply that has been talked over are not made for nobody, in
    /// front of the next one's.
    fn synthesise_in_pieces<'a>(
        &'a self,
        text: &'a str,
        hand_over: HandOver<'a>,
    ) -> BoxFuture<'a, CommandResult<Speech>> {
        let _ = hand_over;
        self.synthesise(text)
    }

    /// How many characters a second this voice has been making into speech
    /// on this computer, once it has been timed: what the narrator sizes a
    /// clip by. A voice from [`build_synthesiser`] times itself; any other
    /// answers `None`, and one that wraps another answers for it.
    fn rate(&self) -> Option<f64> {
        None
    }

    /// Whether it hands a clip over as it is made
    /// ([`Synthesiser::synthesise_in_pieces`]), so that how long a clip is has
    /// little to do with how soon it is heard. May change from clip to clip: a
    /// voice that is not keeping ahead of being heard is better whole. One that
    /// wraps another answers for it.
    fn in_pieces(&self) -> bool {
        false
    }

    /// How long this voice has been taking to have the first of a clip ready,
    /// where it hands clips over in pieces and has been timed at it.
    fn first_sound(&self) -> Option<Duration> {
        None
    }

    /// Whether it is on this computer and nobody else's: speech nobody may
    /// ever hear costs nothing to have ready. One that wraps another answers
    /// for it.
    fn made_here(&self) -> bool {
        false
    }

    /// What a clip of `text` can be told apart by from every other clip there
    /// is: two that say the same are the same sound, whoever asked for them,
    /// and one may be kept in place of the other. `None` for a voice that
    /// cannot say.
    fn kept_as(&self, text: &str) -> Option<String> {
        let _ = text;
        None
    }

    /// Whether what it makes now is made by another voice than the one
    /// chosen, standing in while that one is failing ([`Steady`]): not to be
    /// kept as the chosen voice's. One that wraps another answers for it.
    fn standing_in(&self) -> bool {
        false
    }

    /// What it can be asked to do besides say words, which is what the
    /// assistant is told it may write for it
    /// ([`SynthesiserConfig::cues`]). A voice from [`build_synthesiser`]
    /// answers for its own; one that wraps another answers for it.
    fn cues(&self) -> &'static [Cue] {
        &[]
    }
}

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

/// The least sound a clip must have to say how far ahead of being heard a
/// voice keeps. Shorter than [`MIN_TIMED`] asks for, so that the phrases made
/// before anybody has asked anything count.
const MIN_PACED: Duration = Duration::from_secs(1);

/// How many seconds of sound a voice must make in one for its clips to be
/// heard as they are made. A slower one -- a large voice on a processor, or a
/// computer busy with something else -- would stop in the middle of sentences
/// to wait for itself, where whole clips only put the wait between them.
const KEEPS_AHEAD: f64 = 1.2;

/// How fast a voice has been making speech: characters made a second.
///
/// The middle of the last [`TIMED`] clips timed, the slower of the two middles
/// when there are an even number. A clip that took longer than it should --
/// the model loaded again after a rest, a wait behind other speech, a retry
/// over the network -- moves nothing, and neither does one that came back
/// quicker; a computer that has become busy shows within three clips, which
/// the [narrator](crate::speech::narrate)'s margin is there to cover.
#[derive(Debug, Clone, Default, PartialEq)]
struct Rate {
    rates: VecDeque<f64>,
    /// How long the first piece of a clip has taken to come, of a voice that
    /// hands clips over in pieces.
    first_sounds: VecDeque<Duration>,
    /// Seconds of sound made in a second.
    paces: VecDeque<f64>,
}

impl Rate {
    fn timed(&mut self, chars: usize, took: Duration) {
        let rate = (chars as f64 / took.as_secs_f64().max(f64::MIN_POSITIVE)).min(MAX_RATE);
        keep_latest(&mut self.rates, rate);
    }

    fn heard_after(&mut self, took: Duration) {
        keep_latest(&mut self.first_sounds, took);
    }

    fn lasts(&mut self, sound: Duration, took: Duration) {
        if sound >= MIN_PACED {
            let pace = sound.as_secs_f64() / took.as_secs_f64().max(f64::MIN_POSITIVE);
            keep_latest(&mut self.paces, pace);
        }
    }

    fn rate(&self) -> Option<f64> {
        slower_middle(&self.rates)
    }

    /// Whether a clip can be heard while it is being made. Believed of a
    /// voice until it has shown otherwise.
    fn keeps_ahead(&self) -> bool {
        slower_middle(&self.paces).is_none_or(|pace| pace >= KEEPS_AHEAD)
    }

    /// The middle of the last few, the slower of the two middles.
    fn first_sound(&self) -> Option<Duration> {
        let mut times: Vec<Duration> = self.first_sounds.iter().copied().collect();
        times.sort_unstable();
        times.get(times.len() / 2).copied()
    }
}

/// The middle of `kept`, or the lower of the two middles.
fn slower_middle(kept: &VecDeque<f64>) -> Option<f64> {
    let mut kept: Vec<f64> = kept.iter().copied().collect();
    kept.sort_by(f64::total_cmp);
    kept.get(kept.len().saturating_sub(1) / 2).copied()
}

/// Add `latest` to the last [`TIMED`] kept.
fn keep_latest<T>(kept: &mut VecDeque<T>, latest: T) {
    if kept.len() == TIMED {
        kept.pop_front();
    }
    kept.push_back(latest);
}

/// How fast each voice has been. Every use of a voice in this process -- a
/// voice session, Listen at its own speed, a podcast's hosts -- is built
/// afresh, and shares this, so each starts knowing. Kept by engine rather
/// than by speaker or speed: what a clip costs is the model's.
static RATES: LazyLock<Mutex<HashMap<String, Arc<Mutex<Rate>>>>> = LazyLock::new(Mutex::default);

fn rate_of(engine: String) -> Arc<Mutex<Rate>> {
    RATES.lock().unwrap_or_else(|e| e.into_inner()).entry(engine).or_default().clone()
}

/// Which engine `config` speaks with, as far as how fast it is goes. No key
/// is in it.
fn engine_of(config: &SynthesiserConfig) -> String {
    match config {
        SynthesiserConfig::Local { voice, .. } => format!("{voice:?}"),
        SynthesiserConfig::OpenAi { model, .. } => format!("OpenAI {model}"),
        SynthesiserConfig::Google { model, .. } => format!("Google {model}"),
        SynthesiserConfig::Compatible { base_url, model, .. } => format!("{base_url} {model}"),
        SynthesiserConfig::Builtin { voice } => {
            format!("built in {}", voice.as_deref().unwrap_or_default())
        }
    }
}

/// The configured voice, as a [`Synthesiser`].
///
/// A local voice is loaded here, so that the person is told it is missing
/// when they first ask for speech rather than after, and so that the seconds
/// it takes belong to whatever is starting up.
pub async fn build_synthesiser(access: VoiceAccess) -> CommandResult<Arc<dyn Synthesiser>> {
    let book = Book::new(&access.pronunciations);
    build_synthesiser_with(access, book).await
}

/// [`build_synthesiser`], reading the person's pronunciations from `book`
/// as each sentence is said rather than from `access`, so that a change to
/// them reaches a voice already in use. See
/// [`Service::pronunciations`](crate::service::Service::pronunciations).
pub async fn build_synthesiser_with(
    access: VoiceAccess,
    book: Book,
) -> CommandResult<Arc<dyn Synthesiser>> {
    let VoiceAccess { config, key, pronunciations: _, meter } = access;
    let speed = config.speed;
    let rate = rate_of(engine_of(&config.synthesiser));
    let cues = config.synthesiser.cues();
    let sounds_like = Some(format!("{:?} at {speed}", config.synthesiser));
    let voice: Arc<dyn Synthesiser> = match config.synthesiser {
        SynthesiserConfig::Local { voice, speaker } => local::build(voice, speaker, speed).await?,
        SynthesiserConfig::OpenAi { model, voice } => Arc::new(
            OpenAiSynthesiser::new(
                crate::speech::transcribe::OPENAI_BASE_URL,
                key,
                model.clone(),
                voice,
                speed,
            )
            .with_instructions(remote::instructions_for(&model)),
        ),
        SynthesiserConfig::Compatible { base_url, model, voice } => {
            Arc::new(OpenAiSynthesiser::new(base_url, key, model, voice, speed))
        }
        SynthesiserConfig::Google { model, voice } => {
            Arc::new(gemini::GeminiSynthesiser::new(key, model, voice))
        }
        SynthesiserConfig::Builtin { voice } => crate::speech::builtin::synthesiser(voice, speed)?,
    };
    // Under the delivery, so that what is counted is what the provider was
    // asked to say -- the words with the pronunciations marked -- and a
    // refusal comes before anything is sent.
    let voice: Arc<dyn Synthesiser> = match meter {
        Some(meter) => Arc::new(MeteredSynth { inner: voice, meter }),
        None => voice,
    };
    Ok(Arc::new(Delivery { voice, book, speed, rate, cues, sounds_like }))
}

/// [`build_synthesiser_with`], for a voice of a connected device's own,
/// asked of it through `engines`
/// ([`ClientSpeech`](crate::speech::access::ClientSpeech)). Timed apart from
/// this computer's: the audio has the connection to cross.
pub(crate) fn build_client_synthesiser(
    access: VoiceAccess,
    book: Book,
    engines: Option<Arc<dyn crate::speech::builtin::BuiltinSpeech>>,
) -> CommandResult<Arc<dyn Synthesiser>> {
    let speed = access.config.speed;
    let rate = rate_of(format!("their {}", engine_of(&access.config.synthesiser)));
    let cues = access.config.synthesiser.cues();
    let voice = match access.config.synthesiser {
        SynthesiserConfig::Builtin { voice } => voice,
        _ => None,
    };
    let voice = crate::speech::builtin::synthesiser_of(engines, voice, speed)?;
    Ok(Arc::new(Delivery { voice, book, speed, rate, cues, sounds_like: None }))
}

/// A voice that asks the meter before each request and counts the characters
/// it was given after: the server's shared voice, used by one person.
struct MeteredSynth {
    inner: Arc<dyn Synthesiser>,
    meter: Meter,
}

impl MeteredSynth {
    /// Have `asked` made of the voice, on the meter.
    async fn metered(
        &self,
        text: &str,
        asked: BoxFuture<'_, CommandResult<Speech>>,
    ) -> CommandResult<Speech> {
        self.meter.admit(false).map_err(crate::error::quota_reached)?;
        let spoken = asked.await;
        // What was asked for is counted even when the request failed:
        // the request was made. The characters only when it worked.
        let chars = if spoken.is_ok() { text.chars().count() as u64 } else { 0 };
        self.meter.record(&Counts { requests: 1, chars, ..Counts::default() });
        spoken
    }
}

impl Synthesiser for MeteredSynth {
    fn synthesise<'a>(&'a self, text: &'a str) -> BoxFuture<'a, CommandResult<Speech>> {
        Box::pin(self.metered(text, self.inner.synthesise(text)))
    }

    fn synthesise_in_pieces<'a>(
        &'a self,
        text: &'a str,
        hand_over: HandOver<'a>,
    ) -> BoxFuture<'a, CommandResult<Speech>> {
        Box::pin(self.metered(text, self.inner.synthesise_in_pieces(text, hand_over)))
    }

    fn rate(&self) -> Option<f64> {
        self.inner.rate()
    }

    fn in_pieces(&self) -> bool {
        self.inner.in_pieces()
    }

    fn made_here(&self) -> bool {
        self.inner.made_here()
    }

    fn cues(&self) -> &'static [Cue] {
        self.inner.cues()
    }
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
struct Delivery {
    voice: Arc<dyn Synthesiser>,
    book: Book,
    speed: f32,
    rate: Arc<Mutex<Rate>>,
    cues: &'static [Cue],
    /// The voice, its speaker and its speed, for [`Synthesiser::kept_as`]:
    /// `None` for one on somebody's device, which may be another tomorrow.
    /// No key is in it.
    sounds_like: Option<String>,
}

impl Delivery {
    /// Say `text`, whole, or in pieces to `hand_over` -- whole even so while
    /// the voice is too slow to be listened to as it goes ([`KEEPS_AHEAD`]).
    async fn deliver(&self, text: &str, hand_over: Option<HandOver<'_>>) -> CommandResult<Speech> {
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
        let marked = self.book.mark(&words);
        let pacer = Mutex::new(pace::Pacer::new(pause));
        let handed = AtomicUsize::new(0);
        let hand_over = hand_over.filter(|_| self.times().keeps_ahead());
        let last = match hand_over {
            None => self.voice.synthesise(&marked).await?,
            Some(hand_over) => {
                let first = AtomicBool::new(true);
                let paced = |piece: Speech| {
                    if first.swap(false, Ordering::Relaxed) {
                        self.times().heard_after(started.elapsed());
                    }
                    handed.fetch_add(piece.samples.len(), Ordering::Relaxed);
                    let ready = pacer.lock().unwrap_or_else(|e| e.into_inner()).push(piece);
                    if let Some(ready) = ready {
                        hand_over(ready);
                    }
                };
                self.voice.synthesise_in_pieces(&marked, &paced).await?
            }
        };
        let took = started.elapsed();
        let chars = words.chars().count();
        if chars >= MIN_TIMED {
            self.times().timed(chars, took);
        }
        let samples = handed.into_inner() + last.samples.len();
        let sound = samples as f64 / f64::from(last.sample_rate.max(1));
        self.times().lasts(Duration::from_secs_f64(sound), took);
        Ok(pacer.into_inner().unwrap_or_else(|e| e.into_inner()).finish(last))
    }

    fn times(&self) -> MutexGuard<'_, Rate> {
        self.rate.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Synthesiser for Delivery {
    fn synthesise<'a>(&'a self, text: &'a str) -> BoxFuture<'a, CommandResult<Speech>> {
        Box::pin(self.deliver(text, None))
    }

    fn synthesise_in_pieces<'a>(
        &'a self,
        text: &'a str,
        hand_over: HandOver<'a>,
    ) -> BoxFuture<'a, CommandResult<Speech>> {
        Box::pin(self.deliver(text, Some(hand_over)))
    }

    fn rate(&self) -> Option<f64> {
        self.times().rate()
    }

    fn in_pieces(&self) -> bool {
        self.voice.in_pieces() && self.times().keeps_ahead()
    }

    fn first_sound(&self) -> Option<Duration> {
        self.times().first_sound()
    }

    fn made_here(&self) -> bool {
        self.voice.made_here()
    }

    fn kept_as(&self, text: &str) -> Option<String> {
        let voice = self.sounds_like.as_ref()?;
        Some(format!("{voice}: {}", self.book.mark(text)))
    }

    fn cues(&self) -> &'static [Cue] {
        self.cues
    }
}

/// The rate silence made here is at: anything does, whoever plays it
/// resamples.
const SILENCE_RATE: u32 = 24_000;

/// What every voice answers to words with nothing in them.
fn nothing_to_say() -> CommandError {
    CommandError::new(codes::INVALID, "there is nothing to say")
}

#[cfg(test)]
mod tests {
    use super::*;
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
            sounds_like: Some("Phonon".into()),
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
            sounds_like: None,
        };
        assert_eq!(voice.rate(), None);
        voice.synthesise("Okay, one sec.").await.unwrap();
        assert_eq!(voice.rate(), None, "a phrase is mostly the cost of asking");
        voice.synthesise("You have the dentist at nine in the morning.").await.unwrap();
        assert_eq!(voice.rate(), Some(100.0));
    }

    /// A voice that makes two seconds of sound, a second at a time, each of
    /// which takes it this many milliseconds.
    struct Streams(AtomicUsize);

    impl Streams {
        async fn second(&self) -> Speech {
            tokio::time::sleep(Duration::from_millis(self.0.load(Ordering::Relaxed) as u64)).await;
            Speech { samples: vec![1000; 24_000], sample_rate: 24_000 }
        }
    }

    impl Synthesiser for Streams {
        fn synthesise<'a>(&'a self, _text: &'a str) -> BoxFuture<'a, CommandResult<Speech>> {
            Box::pin(async move {
                let mut all = self.second().await;
                all.samples.extend(self.second().await.samples);
                Ok(all)
            })
        }

        fn synthesise_in_pieces<'a>(
            &'a self,
            _text: &'a str,
            hand_over: HandOver<'a>,
        ) -> BoxFuture<'a, CommandResult<Speech>> {
            Box::pin(async move {
                hand_over(self.second().await);
                Ok(self.second().await)
            })
        }

        fn in_pieces(&self) -> bool {
            true
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_voice_that_cannot_keep_ahead_of_itself_is_heard_whole_until_it_can() {
        let streams = Arc::new(Streams(AtomicUsize::new(400)));
        let voice = Delivery {
            voice: streams.clone(),
            book: Book::new(&[]),
            speed: 1.0,
            rate: Arc::default(),
            cues: &[],
            sounds_like: None,
        };
        let pieces = async || {
            let handed = AtomicUsize::new(0);
            let count = |_: Speech| {
                handed.fetch_add(1, Ordering::Relaxed);
            };
            let last = voice.synthesise_in_pieces("Nothing is due today.", &count).await.unwrap();
            assert!(!last.samples.is_empty());
            handed.into_inner()
        };
        assert!(voice.in_pieces(), "believed until it shows otherwise");
        assert_eq!(pieces().await, 1);

        // A busy computer: a second of sound takes more than one to make.
        streams.0.store(1300, Ordering::Relaxed);
        assert_eq!(pieces().await, 1, "nobody knows yet");
        assert!(!voice.in_pieces());
        assert_eq!(pieces().await, 0);

        // It has time again, and shows it on whole clips.
        streams.0.store(400, Ordering::Relaxed);
        for _ in 0..3 {
            pieces().await;
        }
        assert!(voice.in_pieces());
        assert_eq!(pieces().await, 1);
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

    #[test]
    fn every_use_of_an_engine_shares_how_fast_it_is_whatever_the_speaker() {
        let phonon = |speaker| SynthesiserConfig::Local { voice: LocalVoice::Phonon, speaker };
        let one = rate_of(engine_of(&phonon(0)));
        assert!(Arc::ptr_eq(&one, &rate_of(engine_of(&phonon(5)))));
        let kokoro = SynthesiserConfig::Local { voice: LocalVoice::Kokoro, speaker: 0 };
        assert!(!Arc::ptr_eq(&one, &rate_of(engine_of(&kokoro))));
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
