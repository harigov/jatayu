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

mod steady;

pub use jatayu_models::speech::synth::local;
pub use jatayu_service_base::speech::synth::{HandOver, Speech, Synthesiser};
pub use jatayu_service_engines::speech::synth::{
    GeminiSynthesiser, OpenAiSynthesiser, instructions_for,
};
pub use steady::{MakeBackup, Steady};

use super::script::Book;
use super::transcribe::BoxFuture;
use crate::error::CommandResult;
use jatayu_core::speech::{Cue, SynthesiserConfig, VoiceAccess};
use jatayu_core::usage::{Counts, Meter};
use jatayu_service_base::speech::delivery::{Delivery, rate_of};
use std::sync::Arc;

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
            .with_instructions(instructions_for(&model)),
        ),
        SynthesiserConfig::Compatible { base_url, model, voice } => {
            Arc::new(OpenAiSynthesiser::new(base_url, key, model, voice, speed))
        }
        SynthesiserConfig::Google { model, voice } => {
            Arc::new(GeminiSynthesiser::new(key, model, voice))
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

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_core::speech::LocalVoice;

    #[test]
    fn every_use_of_an_engine_shares_how_fast_it_is_whatever_the_speaker() {
        let phonon = |speaker| SynthesiserConfig::Local { voice: LocalVoice::Phonon, speaker };
        let one = rate_of(engine_of(&phonon(0)));
        assert!(Arc::ptr_eq(&one, &rate_of(engine_of(&phonon(5)))));
        let kokoro = SynthesiserConfig::Local { voice: LocalVoice::Kokoro, speaker: 0 };
        assert!(!Arc::ptr_eq(&one, &rate_of(engine_of(&kokoro))));
    }
}
