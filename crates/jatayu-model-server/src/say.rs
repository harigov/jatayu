//! Sound out of words.
//!
//! What a program sends is as it was written, markdown and all. It is made fit to be
//! said and said a few sentences at a time, as an article read aloud is
//! ([`record`](jatayu_models::speech::record)); brackets in it are only brackets.
//!
//! What a Jatayu sends is one sentence in the terms a voice is handed
//! ([`script`](jatayu_models::speech::script)), with its cues and its respellings, and
//! it puts the pauses round it itself.

use crate::Shared;
use crate::pick::{self, Defaults, answered_by};
use crate::refuse::{Answer, Refused};
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Json, Response};
use jatayu_core::speech::LocalVoice;
use jatayu_models::remote::wire;
use serde::Deserialize;
use serde_json::Value;
use std::sync::Arc;

/// Twenty minutes or so of speech.
const MAX_CHARS: usize = 20_000;

/// What the sound is sent as. We have no encoder for MP3, AAC or FLAC: who asks for one
/// gets a WAV, which says it is one, and which what plays them plays too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    Wav,
    Opus,
    Pcm,
}

#[derive(Deserialize)]
pub(crate) struct Ask {
    #[serde(default)]
    model: Option<String>,
    input: String,
    /// A name, or an object with an `id`.
    #[serde(default)]
    voice: Value,
    #[serde(default)]
    speed: Option<f32>,
    #[serde(default)]
    response_format: Option<String>,
    #[serde(default)]
    jatayu: Option<wire::Say>,
}

/// The speaker of `voice` that is asked for by name, in any case; or the one the
/// person chose, when it is their voice; or the one it starts with. A name of
/// somebody else's -- `alloy` -- is not an error.
fn speaker(voice: LocalVoice, asked: &Value, defaults: &Defaults) -> u32 {
    let asked = asked.as_str().or_else(|| asked["id"].as_str()).unwrap_or("").trim();
    let named = voice.speaker_names().iter().position(|n| n.eq_ignore_ascii_case(asked));
    named
        .and_then(|at| u32::try_from(at).ok())
        .or_else(|| defaults.speaker.filter(|_| defaults.voice == Some(voice)))
        .filter(|&s| s < voice.speakers())
        .unwrap_or_else(|| voice.default_speaker())
}

fn form(asked: Option<&str>) -> Form {
    match asked.unwrap_or("").to_ascii_lowercase().as_str() {
        "opus" => Form::Opus,
        "pcm" => Form::Pcm,
        _ => Form::Wav,
    }
}

pub(crate) async fn speak(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    ask: Result<Json<Ask>, JsonRejection>,
) -> Answer<Response> {
    let _place = shared.lines.say.join()?;
    let Json(ask) = ask.map_err(|e| Refused::invalid("input", e.body_text()))?;
    if ask.input.trim().is_empty() {
        return Err(Refused::invalid("input", "There is nothing to say."));
    }
    if ask.input.chars().count() > MAX_CHARS {
        return Err(Refused::invalid(
            "input",
            format!("That is too long to say at once: at most {MAX_CHARS} characters."),
        ));
    }
    let defaults = shared.defaults().await;
    let exact = pick::is_exact(&headers);
    let voice = pick::pick::<LocalVoice>(ask.model.as_deref(), exact, None, &defaults)?;
    let speed = ask.speed.filter(|s| s.is_finite()).unwrap_or(1.0).clamp(0.5, 2.0);
    let form = form(ask.response_format.as_deref());
    let (bytes, kind) = match &ask.jatayu {
        Some(say) if say.script => {
            work::one_sentence(voice, say.speaker, speed, &ask.input, form).await?
        }
        said => {
            let speaker = match said {
                Some(say) => say.speaker,
                None => speaker(voice, &ask.voice, &defaults),
            };
            work::text(voice, speaker, speed, &ask.input, form).await?
        }
    };
    Ok((answered_by(voice), [(header::CONTENT_TYPE, kind)], bytes).into_response())
}

#[cfg(feature = "speech")]
mod work {
    use super::*;
    use jatayu_models::blocking;
    use jatayu_models::error::{CommandError, CommandResult, codes};
    use jatayu_models::speech::delivery::Delivery;
    use jatayu_models::speech::record::{at_rate, clips, encode, line_sentences, say_clip};
    use jatayu_models::speech::script::Book;
    use jatayu_models::speech::synth::local::build;
    use jatayu_models::speech::synth::{Speech, nothing_to_say};
    use jatayu_models::speech::wav;

    /// What OpenAI's `pcm` is: mono, 16 bits, the low byte first, at this rate.
    const PCM_RATE: u32 = 24_000;

    pub(super) async fn one_sentence(
        voice: LocalVoice,
        speaker: u32,
        speed: f32,
        script: &str,
        form: Form,
    ) -> CommandResult<(Vec<u8>, &'static str)> {
        let said = build(voice, speaker, speed).await?.synthesise(script).await?;
        written(said, form).await
    }

    /// Dropped when whoever asked has gone, which ends it after the clip being said.
    pub(super) async fn text(
        voice: LocalVoice,
        speaker: u32,
        speed: f32,
        text: &str,
        form: Form,
    ) -> CommandResult<(Vec<u8>, &'static str)> {
        let delivery = Delivery {
            voice: build(voice, speaker, speed).await?,
            book: Book::new(&[]),
            speed,
            rate: Arc::default(),
            cues: voice.cues(),
            sounds_like: None,
        };
        let sentences = line_sentences(text);
        let mut all: Option<Speech> = None;
        for clip in clips(&sentences) {
            for speech in say_clip(&delivery, clip).await? {
                match &mut all {
                    None => all = Some(speech),
                    Some(all) => all.samples.extend(at_rate(speech, all.sample_rate)?),
                }
            }
        }
        written(all.ok_or_else(nothing_to_say)?, form).await
    }

    async fn written(speech: Speech, form: Form) -> CommandResult<(Vec<u8>, &'static str)> {
        blocking(move || {
            Ok(match form {
                Form::Wav => (wav::encode(&speech.samples, speech.sample_rate), "audio/wav"),
                Form::Pcm => {
                    let samples = at_rate(speech, PCM_RATE)?;
                    (samples.iter().flat_map(|s| s.to_le_bytes()).collect(), "audio/pcm")
                }
                Form::Opus => {
                    let encoded = encode(&speech.samples, speech.sample_rate, "")
                        .map_err(|e| CommandError::new(codes::INTERNAL, e.message))?;
                    let kind = encoded.mime();
                    (encoded.bytes, kind)
                }
            })
        })
        .await
    }
}

#[cfg(not(feature = "speech"))]
mod work {
    use super::*;
    use jatayu_models::error::{CommandError, CommandResult, codes};

    fn not_built<T>() -> CommandResult<T> {
        Err(CommandError::new(codes::UNSUPPORTED, "This model server was not built to speak."))
    }

    pub(super) async fn one_sentence(
        _: LocalVoice,
        _: u32,
        _: f32,
        _: &str,
        _: Form,
    ) -> CommandResult<(Vec<u8>, &'static str)> {
        not_built()
    }

    pub(super) async fn text(
        _: LocalVoice,
        _: u32,
        _: f32,
        _: &str,
        _: Form,
    ) -> CommandResult<(Vec<u8>, &'static str)> {
        not_built()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_speaker_is_found_by_name_and_another_s_name_is_the_usual_one() {
        let kokoro = LocalVoice::Kokoro;
        let defaults = Defaults { voice: Some(kokoro), speaker: Some(2), ..Defaults::default() };
        let first = kokoro.speaker_names()[1].to_uppercase();
        assert_eq!(speaker(kokoro, &json!(first), &defaults), 1);
        assert_eq!(speaker(kokoro, &json!({ "id": first }), &defaults), 1);
        for nobody in [json!("alloy"), json!(null), json!(7)] {
            assert_eq!(speaker(kokoro, &nobody, &defaults), 2, "{nobody}");
        }
        // The speaker that was chosen is of the voice that was chosen.
        let another = LocalVoice::Phonon;
        assert_eq!(speaker(another, &json!("alloy"), &defaults), another.default_speaker());
        let past_the_last = Defaults { speaker: Some(9_999), ..defaults };
        assert_eq!(speaker(kokoro, &json!("alloy"), &past_the_last), kokoro.default_speaker());
    }

    #[test]
    fn what_we_cannot_write_is_a_wav() {
        for asked in [None, Some("mp3"), Some("aac"), Some("flac"), Some("wav")] {
            assert_eq!(form(asked), Form::Wav, "{asked:?}");
        }
        assert_eq!(form(Some("opus")), Form::Opus);
        assert_eq!(form(Some("pcm")), Form::Pcm);
    }
}
