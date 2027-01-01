//! The voices on this computer: Phonon 31M, through `ptts`, here, Kokoro 82M,
//! through sherpa-onnx, in [`super::kokoro`], and those llama.cpp runs, in
//! [`super::on_llama`].
//!
//! Everything that needs a model is behind the `speech` feature; a build
//! without it can still be configured with a local voice and is told, when it
//! tries to load one, that it cannot.
//!
//! # One voice from clip to clip
//!
//! Phonon draws each moment of a sentence from noise, and two settings decide
//! how that noise is used. The temperature is how far from the most likely
//! next moment the model may go ([`TEMPERATURE`]): kept low so a voice does
//! not wander in pitch and timbre between clips. The seed is which noise it
//! gets. Seeding each sentence from its own words made every clip begin from
//! a different noise field, and with that the voice moved subtly even within
//! one conversation. Each speaker now has one seed for the life of the app
//! ([`seed_for`]), so every clip it says starts from the same noise; what
//! changes is the words and their reading, not the voice.

use super::Synthesiser;
use crate::error::{CommandError, CommandResult, codes};
#[cfg(feature = "speech")]
use crate::place::{self, Place};
use crate::speech::script::{self, Dialect};
use jatayu_core::speech::{Cue, LocalVoice};
use std::sync::Arc;

/// How far from its most likely next moment of sound Phonon may go. `ptts`
/// uses 0.3 unless told; Phonon's own config asks for 0.8. Measured on three
/// sentences over ten seeds, 0.7 moved a clip's median pitch by up to 3.7
/// semitones and its speaker embedding from the speaker's mean further than
/// 0.3 did (cosine 0.83 against 0.87): 0.3 keeps the voice nearer the same
/// sound from one run to the next while Parakeet hears it as well.
#[cfg_attr(not(feature = "speech"), allow(dead_code))]
const TEMPERATURE: f32 = 0.3;

/// How Phonon is written to: as [`script::PLAIN`], but for a pause, which is
/// a dash on its way to the comma [`script::dashes_as_commas`] makes of one.
/// `ptts` reads an ellipsis as a full stop, which mid-sentence leaves a stop
/// standing on its own.
#[cfg_attr(not(feature = "speech"), allow(dead_code))]
const PHONON: Dialect = Dialect {
    cue: |cue| match cue {
        Cue::Pause => Some("—"),
        _ => None,
    },
    ..script::PLAIN
};

/// `text`, a sentence in [`script`]'s terms, as Phonon is to be given it.
/// Phonon reads letters and nothing else: a marked word is handed over as its
/// respelling, and a dash as a comma, since Phonon reads a dash as a space
/// and a comma is how it is asked to pause.
#[cfg_attr(not(feature = "speech"), allow(dead_code))]
fn for_phonon(text: &str) -> String {
    script::dashes_as_commas(&script::written(text, &PHONON))
}

/// The name `voice` knows speaker number `speaker` by. Settings refuse a
/// number past the last speaker, so one here is a config that skipped them,
/// and is said rather than quietly spoken in somebody else's voice.
#[cfg_attr(not(feature = "speech"), allow(dead_code))]
fn speaker_name(voice: LocalVoice, speaker: u32) -> CommandResult<&'static str> {
    let named = |at: usize| voice.speaker_names().get(at).copied();
    usize::try_from(speaker).ok().and_then(named).ok_or_else(|| {
        CommandError::new(
            codes::INVALID,
            format!("{} has {} speakers, and no speaker {speaker}", voice.name(), voice.speakers()),
        )
    })
}

/// The seed a speaker's noise is drawn from: the speaker's own name. One seed
/// for every clip the speaker says, so the voice starts from the same noise
/// each time; different speakers keep different seeds. FNV-1a, whose every
/// value is fixed by its definition: the standard library's hasher may change
/// between Rust releases, and the promise with it.
#[cfg_attr(not(feature = "speech"), allow(dead_code))]
pub(super) fn seed_for(speaker: &str) -> u64 {
    speaker.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// The voice, loaded, as a [`Synthesiser`]. It is loaded here so that a voice
/// that is missing is found out when speech is asked for, not on its first
/// sentence.
///
/// On a server holding several people Kokoro runs in the ONNX engine worker
/// (`crate::infer`), those on llama.cpp in its own, and this is a voice that
/// asks it; the pronunciations,
/// pauses and pace stay in the caller's `Delivery`, as ever. Phonon stays in
/// this process for now: it keeps a thread pool of its own, and gets a worker
/// kind of its own later by changing only this routing.
#[cfg(feature = "speech")]
pub async fn build(
    voice: LocalVoice,
    speaker: u32,
    speed: f32,
) -> CommandResult<Arc<dyn Synthesiser>> {
    match place::large() {
        Place::Worker(pool) if voice != LocalVoice::Phonon => {
            Ok(Arc::new(in_worker::WorkersVoice::open(pool, voice, speaker, speed).await?))
        }
        Place::Server(server) => {
            speaker_name(voice, speaker)?;
            server.load(voice.id(), speaker).await?;
            Ok(Arc::new(ServersVoice { server, voice, speaker, speed }))
        }
        _ => build_local(voice, speaker, speed).await,
    }
}

/// A voice on a model server. It is handed the sentence as it was written for a
/// voice, cues and respellings with it, and reads it as it would here.
#[cfg(feature = "speech")]
struct ServersVoice {
    server: Arc<crate::remote::Server>,
    voice: LocalVoice,
    speaker: u32,
    speed: f32,
}

#[cfg(feature = "speech")]
impl Synthesiser for ServersVoice {
    fn synthesise<'a>(
        &'a self,
        text: &'a str,
    ) -> crate::speech::transcribe::BoxFuture<'a, CommandResult<super::Speech>> {
        Box::pin(self.server.say(self.voice.id(), self.speaker, self.speed, text))
    }
}

/// Whether `voice` is in memory in this process.
#[cfg(feature = "speech")]
pub fn loaded(voice: LocalVoice) -> bool {
    match voice {
        LocalVoice::Phonon => engine::loaded(voice),
        LocalVoice::Kokoro => super::kokoro::loaded(),
        #[cfg(feature = "decisions")]
        _ => super::on_llama::loaded(voice),
        #[cfg(not(feature = "decisions"))]
        _ => false,
    }
}

/// [`build`], in this process whatever the host: what an engine worker makes
/// when it is asked for a voice.
#[cfg(feature = "speech")]
pub async fn build_local(
    voice: LocalVoice,
    speaker: u32,
    speed: f32,
) -> CommandResult<Arc<dyn Synthesiser>> {
    let name = speaker_name(voice, speaker)?;
    match voice {
        LocalVoice::Phonon => {
            let synthesiser = engine::LocalSynthesiser::new(voice, name, speed);
            synthesiser.warm().await?;
            Ok(Arc::new(synthesiser))
        }
        LocalVoice::Kokoro => {
            let synthesiser = super::kokoro::KokoroSynthesiser::new(speaker, speed);
            synthesiser.warm().await?;
            Ok(Arc::new(synthesiser))
        }
        #[cfg(feature = "decisions")]
        LocalVoice::ChatterboxTurbo
        | LocalVoice::Zonos3Mini
        | LocalVoice::Caramel2
        | LocalVoice::Maya2 => {
            let synthesiser = super::on_llama::LlamaSynthesiser::new(voice, name, speed);
            synthesiser.warm().await?;
            Ok(Arc::new(synthesiser))
        }
        #[cfg(not(feature = "decisions"))]
        LocalVoice::ChatterboxTurbo
        | LocalVoice::Zonos3Mini
        | LocalVoice::Caramel2
        | LocalVoice::Maya2 => Err(CommandError::new(
            codes::UNSUPPORTED,
            format!("this copy of Jatayu cannot run {}", voice.name()),
        )),
    }
}

/// Let go of `voice` if it is in memory in this process. Whether it was free
/// to go. Blocking.
#[cfg(feature = "speech")]
pub fn unload(voice: LocalVoice) -> bool {
    match voice {
        LocalVoice::Phonon => engine::unload(voice),
        LocalVoice::Kokoro => super::kokoro::unload(),
        #[cfg(feature = "decisions")]
        LocalVoice::ChatterboxTurbo
        | LocalVoice::Zonos3Mini
        | LocalVoice::Caramel2
        | LocalVoice::Maya2 => super::on_llama::unload(voice),
        #[cfg(not(feature = "decisions"))]
        LocalVoice::ChatterboxTurbo
        | LocalVoice::Zonos3Mini
        | LocalVoice::Caramel2
        | LocalVoice::Maya2 => true,
    }
}

#[cfg(not(feature = "speech"))]
pub async fn build(
    _voice: LocalVoice,
    _speaker: u32,
    _speed: f32,
) -> CommandResult<Arc<dyn Synthesiser>> {
    Err(CommandError::new(
        codes::UNSUPPORTED,
        "this copy of Jatayu was built without voices that run on this computer",
    ))
}

/// A voice that lives in an engine worker, held under a handle.
#[cfg(feature = "speech")]
mod in_worker {
    use super::LocalVoice;
    use crate::error::{CommandError, CommandResult, codes};
    use crate::infer::wire;
    use crate::infer::{Kind, Pool, Req};
    use crate::speech::synth::{Speech, Synthesiser};
    use crate::speech::transcribe::BoxFuture;
    use std::sync::{Arc, Mutex};

    struct Held {
        pool: &'static Pool,
        voice: LocalVoice,
        speaker: u32,
        speed: f32,
        handle: Mutex<u64>,
    }

    #[derive(serde::Deserialize)]
    struct Opened {
        handle: u64,
    }

    #[derive(serde::Deserialize)]
    struct Said {
        sample_rate: u32,
    }

    pub struct WorkersVoice {
        held: Arc<Held>,
    }

    impl Held {
        /// Which worker has it.
        fn kind(&self) -> Kind {
            if self.voice.on_llama() { Kind::Llama } else { Kind::Onnx }
        }

        fn open_handle(&self) -> CommandResult<u64> {
            let req = Req::SayOpen { voice: self.voice, speaker: self.speaker, speed: self.speed };
            let opened: Opened = self.pool.call(self.kind(), &req, &[])?.parse()?;
            Ok(opened.handle)
        }

        fn handle(&self) -> u64 {
            *self.handle.lock().unwrap_or_else(|e| e.into_inner())
        }

        /// Blocking. A worker restarted since the voice was opened has
        /// forgotten the handle: open another and say it again, once.
        fn say(&self, text: &str) -> CommandResult<Speech> {
            for attempt in 0..2 {
                let req = Req::Say { handle: self.handle(), text: text.to_string() };
                match self.pool.call(self.kind(), &req, &[]) {
                    Ok(reply) => {
                        let said: Said = reply.parse()?;
                        let samples = wire::bytes_to_i16s(&reply.payload).ok_or_else(|| {
                            CommandError::new(
                                codes::INTERNAL,
                                "the engine’s speech was not understood",
                            )
                        })?;
                        return Ok(Speech { samples, sample_rate: said.sample_rate });
                    }
                    Err(e) if crate::infer::is_stale(&e) && attempt == 0 => {
                        let fresh = self.open_handle()?;
                        *self.handle.lock().unwrap_or_else(|e| e.into_inner()) = fresh;
                    }
                    Err(e) => return Err(e),
                }
            }
            Err(crate::infer::stale())
        }
    }

    impl Drop for Held {
        fn drop(&mut self) {
            self.pool.notify(self.kind(), &Req::Close { handle: self.handle() });
        }
    }

    impl WorkersVoice {
        /// Get the voice ready in the worker, which loads it if need be.
        pub async fn open(
            pool: &'static Pool,
            voice: LocalVoice,
            speaker: u32,
            speed: f32,
        ) -> CommandResult<Self> {
            let held = crate::blocking(move || {
                let held = Held { pool, voice, speaker, speed, handle: Mutex::new(0) };
                let handle = held.open_handle()?;
                *held.handle.lock().unwrap_or_else(|e| e.into_inner()) = handle;
                Ok(held)
            })
            .await?;
            Ok(Self { held: Arc::new(held) })
        }
    }

    impl Synthesiser for WorkersVoice {
        fn synthesise<'a>(&'a self, text: &'a str) -> BoxFuture<'a, CommandResult<Speech>> {
            let held = self.held.clone();
            let text = text.to_string();
            Box::pin(async move { crate::blocking(move || held.say(&text)).await })
        }
    }
}

#[cfg(feature = "speech")]
mod engine {
    use super::LocalVoice;
    use super::{TEMPERATURE, for_phonon, seed_for};
    use crate::error::{CommandError, CommandResult, codes};
    use crate::local::files as models;
    use crate::local::resident::Resident;
    use crate::speech::pcm::sample_to_i16;
    use crate::speech::synth::{Speech, Synthesiser, nothing_to_say};
    use crate::speech::tempo::stretch;
    use crate::speech::transcribe::BoxFuture;
    use std::sync::{Mutex, Once};

    /// Cap on worker threads handed to the model, for the reasons
    /// `speech::local` caps its own: one voice is one person's
    /// conversation, and should not take every core there is.
    const MAX_THREADS: usize = 4;

    /// A voice that is loaded.
    ///
    /// `ptts` can be used from several threads, but the `Mutex` has one
    /// sentence made at a time all the same, as `speech::local::Recogniser`'s
    /// does for sherpa-onnx: a conversation can have a sentence being made
    /// while the next is asked for, and the model's worker threads have one
    /// job at a time to give, so two sentences would only fight over them.
    struct Engine {
        tts: Mutex<ptts::synth::Synth>,
        /// The speakers that have said something, or been got ready to,
        /// since this load: see [`LocalSynthesiser::warm`].
        primed: Mutex<Vec<&'static str>>,
    }

    impl Engine {
        fn is_primed(&self, speaker: &str) -> bool {
            self.primed.lock().unwrap_or_else(|e| e.into_inner()).contains(&speaker)
        }

        fn primed(&self, speaker: &'static str) {
            let mut primed = self.primed.lock().unwrap_or_else(|e| e.into_inner());
            if !primed.contains(&speaker) {
                primed.push(speaker);
            }
        }
    }

    static VOICES: Resident<LocalVoice, Engine> = Resident::new("voice");

    /// See [`super::unload`].
    pub fn unload(voice: LocalVoice) -> bool {
        VOICES.forget(&voice)
    }

    pub fn loaded(voice: LocalVoice) -> bool {
        VOICES.is_loaded(&voice)
    }

    /// Give the model its worker threads, the first time one is wanted and
    /// never again.
    ///
    /// `xn`, which runs the model, would otherwise build its pool by itself,
    /// a thread to a core as `RAYON_NUM_THREADS` or the machine says, and the
    /// way to size it, `xn::set_num_threads`, sets an environment variable,
    /// which is not safe in a process that has other threads running. So the
    /// pool is started here, at the width wanted, on threads of this app's own
    /// making. Its workers are permanent: they spin for a moment after work
    /// and then park, costing nothing while no voice is speaking. The thread
    /// that asks for a sentence is one of the pool's, so there is one worker
    /// fewer than `threads`.
    ///
    /// A worker that cannot be started is a panic, not an error: the pool waits
    /// on every worker it was promised, so one short would leave the first
    /// sentence waiting for ever. A machine that cannot start four threads has
    /// bigger troubles than a voice.
    fn start_workers() {
        static STARTED: Once = Once::new();
        STARTED.call_once(|| {
            let threads = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1)
                .clamp(1, MAX_THREADS);
            xn::threadpool::start_pool_with(
                xn::threadpool::PoolConfig { workers: threads - 1, spin_budget: None },
                |job| {
                    std::thread::Builder::new()
                        .name("voice-worker".into())
                        .spawn(job)
                        .expect("starting a thread for the voice on this computer");
                },
            );
        });
    }

    /// `what` went wrong, in `error`'s words.
    fn failed(what: &str, error: ptts::Error) -> CommandError {
        CommandError::new(codes::INTERNAL, format!("{what}: {error}"))
    }

    fn load(_voice: LocalVoice) -> CommandResult<Engine> {
        let paths = models::phonon_paths().ok_or_else(|| {
            CommandError::new(
                codes::NOT_FOUND,
                "Phonon is not downloaded yet; download it in Settings → Models",
            )
        })?;
        start_workers();

        let config = ptts::checkpoint::read_config(&paths.config)
            .map_err(|e| failed("could not read the voice on this computer", e))?;
        let mut builder =
            ptts::synth::Synth::builder(config, &paths.weights, ptts::preprocess::Lang::En)
                .tokenizer_file(&paths.tokenizer)
                .temperature(TEMPERATURE)
                .quant(ptts::synth::Quant::Q80)
                .device(ptts::synth::DeviceKind::Cpu);
        for (name, file) in &paths.speakers {
            builder = builder.add_voice(*name, file);
        }
        let tts =
            builder.build().map_err(|e| failed("could not load the voice on this computer", e))?;
        Ok(Engine { tts: Mutex::new(tts), primed: Mutex::new(Vec::new()) })
    }

    #[derive(Clone, Copy)]
    pub struct LocalSynthesiser {
        voice: LocalVoice,
        /// One of [`PHONON_SPEAKERS`](jatayu_core::speech::PHONON_SPEAKERS).
        speaker: &'static str,
        speed: f32,
    }

    impl LocalSynthesiser {
        pub fn new(voice: LocalVoice, speaker: &'static str, speed: f32) -> Self {
            Self { voice, speaker, speed }
        }

        /// Load the voice now, if it is not loaded already, and start getting
        /// this speaker ready behind it. It is not held on to: that is the
        /// [`Resident`]'s to do, and to let go of.
        ///
        /// A speaker's first sentence after a load costs about 300 ms more
        /// than any after it, measured on a 12-core desktop: `ptts` primes
        /// each speaker the first time it is asked for one. Priming it here,
        /// in the background, spends that while voice mode waits for the
        /// person to speak rather than in its first reply; a caller that asks
        /// for a sentence at once just waits for it under the lock, as it
        /// would have anyway. Priming is a session `ptts` builds and this
        /// drops at once, which allocates its whole cache; so a speaker that
        /// has been primed, or has spoken, since the load is not primed again
        /// -- Listen builds a synthesiser on every change of speed.
        pub async fn warm(&self) -> CommandResult<()> {
            let voice = self.voice;
            let engine = crate::blocking(move || VOICES.get(voice, || load(voice))).await?;
            let speaker = self.speaker;
            if engine.is_primed(speaker) {
                return Ok(());
            }
            tokio::spawn(crate::blocking(move || {
                let tts = engine.tts.lock().unwrap_or_else(|e| e.into_inner());
                if engine.is_primed(speaker) {
                    return Ok(());
                }
                let options = ptts::synth::SpeechOptions::default().voice(speaker);
                match tts.session_default(&options) {
                    Ok(_) => engine.primed(speaker),
                    Err(error) => {
                        tracing::warn!(error = %error, speaker, "could not get the voice's speaker ready")
                    }
                }
                Ok(())
            }));
            Ok(())
        }

        /// Blocking, as is everything that runs the model.
        fn speak(&self, text: &str) -> CommandResult<Speech> {
            let text = for_phonon(text);
            if text.trim().is_empty() {
                return Err(nothing_to_say());
            }
            let engine = VOICES.get(self.voice, || load(self.voice))?;
            // Left to itself, ptts cuts what it is handed into pieces of
            // about one long sentence (50 tokens) and makes each afresh from
            // the speaker's voice, knowing nothing of the piece before: the
            // fresh start the narrator joins sentences to avoid. Told the most
            // it says well in one go, it leaves a clip whole: one is at most
            // MAX_CLIP characters, about 70 tokens.
            let options = ptts::synth::SpeechOptions::default()
                .voice(self.speaker)
                .seed(seed_for(self.speaker))
                .max_tokens_per_chunk(ptts::plan::MAX_FIT_TOKENS);
            let (pcm, sample_rate) = {
                let tts = engine.tts.lock().unwrap_or_else(|e| e.into_inner());
                let pcm = tts
                    .say_with(&text, &options)
                    .map_err(|e| failed("the voice on this computer could not say that", e))?;
                engine.primed(self.speaker);
                (pcm, tts.sample_rate())
            };
            // The model has no pace of its own to set, so the speed is the
            // audio's: sped up or slowed down without the voice changing pitch.
            // At the voice's own pace this hands the audio back as it was.
            let pcm = stretch(&pcm, sample_rate, self.speed);
            let samples: Vec<i16> = pcm.iter().map(|&s| sample_to_i16(s)).collect();
            if samples.is_empty() || sample_rate == 0 {
                return Err(CommandError::new(
                    codes::INTERNAL,
                    "the voice on this computer made no sound",
                ));
            }
            Ok(Speech { samples, sample_rate })
        }
    }

    impl Synthesiser for LocalSynthesiser {
        fn made_here(&self) -> bool {
            true
        }

        fn synthesise<'a>(&'a self, text: &'a str) -> BoxFuture<'a, CommandResult<Speech>> {
            let this = *self;
            let text = text.to_string();
            Box::pin(async move { crate::blocking(move || this.speak(&text)).await })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pause_is_a_comma_and_other_cues_are_not_read() {
        assert_eq!(for_phonon("Wait [pause] then [laugh] go."), "Wait, then go.");
        assert_eq!(for_phonon("Done. [pause] Next."), "Done. Next.");
        assert_eq!(for_phonon("Ask {Siobhan|shiv-AWN} [sigh]."), "Ask shiv-awn.");
    }

    #[test]
    fn a_speaker_number_is_the_name_at_that_place() {
        assert_eq!(speaker_name(LocalVoice::Phonon, 0).unwrap(), "Harper");
        assert_eq!(speaker_name(LocalVoice::Phonon, 24).unwrap(), "Alfie");
        assert_eq!(speaker_name(LocalVoice::Maya2, 5).unwrap(), "Anirban");
    }

    #[test]
    fn a_speaker_keeps_one_seed_for_every_clip_it_says() {
        let harper = seed_for("Harper");
        assert_eq!(harper, seed_for("Harper"), "the same speaker, the same noise");
        assert_ne!(harper, seed_for("Everly"), "another speaker starts from other noise");
        // FNV-1a's own published value: no toolchain can move it.
        assert_eq!(seed_for("a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn a_speaker_number_that_is_not_there_is_refused() {
        for speaker in [25, u32::MAX] {
            let err = speaker_name(LocalVoice::Phonon, speaker).unwrap_err();
            assert_eq!(err.code, codes::INVALID);
            assert!(err.message.contains("25 speakers"), "{}", err.message);
        }
    }

    /// The settings pane lists each voice's speakers by hand; its lists must
    /// name them in this order, or choosing one would speak as another.
    #[test]
    fn the_settings_pane_lists_the_speakers_in_this_order() {
        let pane = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../ui/src/lib/models/local-voices.ts");
        let text = std::fs::read_to_string(&pane).expect("the settings pane is in the tree");
        // The rows of a list, `['name', 'accent', ...]`, each as its strings.
        let rows = |list: &str| -> Vec<Vec<&str>> {
            text.split_once(&format!("const {list}: Speaker[]"))
                .and_then(|(_, rest)| rest.split_once("] as ["))
                .unwrap_or_else(|| panic!("local-voices.ts has no {list}"))
                .0
                .split("['")
                .skip(1)
                .map(|row| row.split('\'').step_by(2).collect())
                .collect()
        };
        // What `LOCAL_VOICES` says of a voice, after `field`.
        let (_, voices) = text.split_once("const LOCAL_VOICES").expect("local-voices.ts's voices");
        let field = |voice: LocalVoice, field: &str| -> &str {
            voices
                .split_once(&format!("\n  {}: {{", voice.id()))
                .and_then(|(_, entry)| entry.split_once(&format!("{field}: ")))
                .and_then(|(_, rest)| rest.split([',', ' ']).next())
                .unwrap_or_else(|| panic!("LOCAL_VOICES gives {} no {field}", voice.id()))
        };

        for voice in LocalVoice::ALL {
            let list = field(voice, "speakers");
            let names: Vec<&str> = rows(list).iter().map(|row| row[0]).collect();
            assert_eq!(names, voice.speaker_names(), "local-voices.ts's {list}");
            let default = field(voice, "defaultSpeaker");
            assert_eq!(default, voice.default_speaker().to_string(), "{}'s first", voice.id());
        }

        let phonon = rows("PHONON_SPEAKERS");
        let american = phonon.iter().take_while(|row| row[1] == "American").count();
        assert_eq!(american, 12, "the American voices come first, then the British");
        assert!(phonon[american..].iter().all(|row| row[1] == "British"));
        for row in rows("KOKORO_SPEAKERS") {
            let accent = if row[0].starts_with('b') { "British" } else { "American" };
            assert_eq!(row[1], accent, "{}'s accent", row[0]);
        }
    }
}
