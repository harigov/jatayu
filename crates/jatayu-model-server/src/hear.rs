//! Words out of sound.
//!
//! What a program sends is any sound file there is, of any length. It is decoded
//! here, its speech cut out and heard in pieces, by the same loop Jatayu hears an
//! episode with ([`recording`](jatayu_models::speech::recording)). A short clip is
//! somebody who has just spoken, and is heard before what nobody is waiting for; a
//! long one is heard after them, a piece at a time.
//!
//! What a Jatayu sends is one clip, cut already, with how it is to be heard
//! ([`wire::Hear`]).

use crate::Shared;
use crate::captions;
use crate::pick::{self, answered_by};
use crate::refuse::{Answer, Refused};
use axum::extract::multipart::{Field, MultipartError, MultipartRejection};
use axum::extract::{Multipart, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::sse::{Event, Sse};
use axum::response::{IntoResponse, Json, Response};
use jatayu_core::meeting::LocalModel;
use jatayu_core::meeting::vocab::MAX_PROMPT_BYTES;
use jatayu_core::news::transcript::TimedText;
use jatayu_core::speech::words::{Expected, MAX_BOOSTED};
use jatayu_models::error::{CommandError, codes};
use jatayu_models::remote::wire::{self, Heard};
use serde_json::json;
use std::convert::Infallible;
use std::ops::ControlFlow;
use std::sync::Arc;
use tempfile::NamedTempFile;
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;

/// Three hours of an ordinary MP3.
pub(crate) const MAX_UPLOAD: usize = 200 * 1024 * 1024;

/// What the answer is written as.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Form {
    #[default]
    Json,
    Text,
    Verbose,
    Srt,
    Vtt,
}

/// A transcription, as it was asked for.
#[derive(Default)]
struct Asked {
    file: Option<NamedTempFile>,
    model: Option<String>,
    language: Option<String>,
    expected: Expected,
    form: Form,
    stream: bool,
    /// Said by a Jatayu.
    jatayu: Option<wire::Hear>,
}

impl Asked {
    async fn read(mut form: Multipart) -> Answer<Self> {
        let mut asked = Self::default();
        while let Some(field) = form.next_field().await.map_err(unreadable)? {
            // `languages[]` and `languages` are the same to whoever sends them.
            let name = field.name().unwrap_or("").trim_end_matches("[]").to_string();
            match name.as_str() {
                "file" => asked.file = Some(kept(field).await?),
                "model" => asked.model = Some(text(field).await?),
                "language" | "languages" => {
                    // The first of several: ours are told one, or none.
                    let said = language(&text(field).await?);
                    asked.language = asked.language.take().or(said);
                }
                "prompt" => asked.expected.prompt = cut(text(field).await?, MAX_PROMPT_BYTES),
                "keywords" => {
                    let word = text(field).await?.split_whitespace().collect::<Vec<_>>().join(" ");
                    let boosted = &mut asked.expected.boosted;
                    if !word.is_empty() && word.len() <= 80 && boosted.len() < MAX_BOOSTED {
                        boosted.push(word);
                    }
                }
                "response_format" => {
                    asked.form = match text(field).await?.as_str() {
                        "text" => Form::Text,
                        // Who spoke is not said, so it is this without them.
                        "verbose_json" | "diarized_json" => Form::Verbose,
                        "srt" => Form::Srt,
                        "vtt" => Form::Vtt,
                        _ => Form::Json,
                    }
                }
                "stream" => asked.stream = text(field).await?.eq_ignore_ascii_case("true"),
                "jatayu" => {
                    let said = text(field).await?;
                    asked.jatayu = Some(serde_json::from_str(&said).map_err(|e| {
                        Refused::invalid("jatayu", format!("That could not be read: {e}."))
                    })?);
                }
                // Temperature and the rest: not something ours can be told.
                _ => {}
            }
        }
        Ok(asked)
    }
}

fn unreadable(e: MultipartError) -> Refused {
    if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
        return Refused::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            codes::TOO_LARGE,
            format!("A recording can be at most {} MB.", MAX_UPLOAD >> 20),
        );
    }
    Refused::new(e.status(), codes::INVALID, format!("That could not be read: {e}."))
}

async fn text(field: Field<'_>) -> Answer<String> {
    Ok(field.text().await.map_err(unreadable)?.trim().to_string())
}

/// An upload on disk, in a file nobody else can read, gone when this is dropped. Its
/// own name is used for the last few letters, which say what kind it is.
async fn kept(mut field: Field<'_>) -> Answer<NamedTempFile> {
    let extension = field
        .file_name()
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, extension)| extension)
        .filter(|e| !e.is_empty() && e.len() <= 8 && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    let failed = |e: std::io::Error| {
        Refused::from(CommandError::new(codes::IO, format!("Could not keep the recording: {e}.")))
    };
    let file = tempfile::Builder::new()
        .prefix("jatayu-heard-")
        .suffix(&extension)
        .tempfile()
        .map_err(failed)?;
    let mut out = tokio::fs::File::from_std(file.reopen().map_err(failed)?);
    while let Some(chunk) = field.chunk().await.map_err(unreadable)? {
        out.write_all(&chunk).await.map_err(failed)?;
    }
    out.flush().await.map_err(failed)?;
    Ok(file)
}

/// A language's code as our recognisers are told it: `en`, `pt-BR`. What is not one --
/// "auto", a name in words -- is a language still to be found out.
fn language(said: &str) -> Option<String> {
    let primary = said.split(['-', '_']).next().unwrap_or("");
    let code = (2..=3).contains(&primary.len()) && said.len() <= 16;
    (code && said.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .then(|| said.to_string())
}

fn cut(mut text: String, bytes: usize) -> String {
    let mut end = bytes.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text
}

pub(crate) async fn transcribe(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    form: Result<Multipart, MultipartRejection>,
) -> Answer<Response> {
    let place = shared.lines.hear.join()?;
    let form = form.map_err(|e| Refused::invalid("file", format!("Send a form: {e}.")))?;
    let mut asked = Asked::read(form).await?;
    let file = asked
        .file
        .take()
        .filter(|f| f.as_file().metadata().is_ok_and(|m| m.len() > 0))
        .ok_or_else(|| Refused::invalid("file", "There is no recording to hear."))?;
    let (exact, defaults) = (pick::is_exact(&headers), shared.defaults().await);
    let picked =
        |language| pick::pick::<LocalModel>(asked.model.as_deref(), exact, language, &defaults);
    // One that hears the language if there is one, or else what there is, which then
    // says for itself what it cannot do.
    let model = picked(asked.language.as_deref())
        .or_else(|refused| if exact { Err(refused) } else { picked(None) })?;

    if let Some(more) = asked.jatayu.take() {
        let heard = work::one_clip(model, file, asked, more).await?;
        return Ok((answered_by(model), Json(heard)).into_response());
    }
    if asked.stream && matches!(asked.form, Form::Json | Form::Text) {
        let streamed = streamed(shared, model, file, asked, place);
        return Ok((answered_by(model), streamed).into_response());
    }
    let (said, duration_ms) =
        work::recording(model, &file, &asked, &mut |_| ControlFlow::Continue(())).await?;
    let plain =
        |kind: &'static str, text: String| ([(header::CONTENT_TYPE, kind)], text).into_response();
    let answer = match asked.form {
        Form::Json => Json(json!({
            "text": captions::text(&said),
            "usage": { "type": "duration", "seconds": duration_ms.div_ceil(1000) },
        }))
        .into_response(),
        Form::Verbose => {
            Json(captions::verbose(&said, asked.language.as_deref(), duration_ms)).into_response()
        }
        Form::Text => plain("text/plain; charset=utf-8", captions::text(&said) + "\n"),
        Form::Srt => plain("application/x-subrip; charset=utf-8", captions::srt(&said)),
        Form::Vtt => plain("text/vtt; charset=utf-8", captions::vtt(&said)),
    };
    Ok((answered_by(model), answer).into_response())
}

/// The words as they are heard, a piece at a time, as OpenAI streams them.
fn streamed(
    shared: Arc<Shared>,
    model: LocalModel,
    file: NamedTempFile,
    asked: Asked,
    place: tokio::sync::OwnedSemaphorePermit,
) -> impl IntoResponse {
    let (send, heard) = mpsc::unbounded_channel::<serde_json::Value>();
    tokio::spawn(async move {
        let _place = place;
        let mut so_far = String::new();
        let mut each = |said: &[TimedText]| {
            let more = captions::text(said);
            if more.is_empty() {
                return ControlFlow::Continue(());
            }
            let delta = format!("{}{more}", captions::between(&so_far, &more));
            so_far.push_str(&delta);
            // Nobody is listening any more.
            match send.send(json!({ "type": "transcript.text.delta", "delta": delta })) {
                Ok(()) => ControlFlow::Continue(()),
                Err(_) => ControlFlow::Break(()),
            }
        };
        let outcome = tokio::select! {
            outcome = work::recording(model, &file, &asked, &mut each) => outcome,
            () = shared.stopped() => return,
        };
        let _ = send.send(match outcome {
            Ok(_) => json!({ "type": "transcript.text.done", "text": so_far }),
            Err(e) => json!({ "type": "error", "error": { "message": e.message, "code": e.code } }),
        });
    });
    let events = futures::stream::unfold(heard, |mut heard| async move {
        let event = heard.recv().await?;
        Some((Ok::<_, Infallible>(Event::default().data(event.to_string())), heard))
    });
    Sse::new(events)
}

#[cfg(feature = "speech")]
mod work {
    use super::*;
    use jatayu_models::blocking;
    use jatayu_models::error::CommandResult;
    use jatayu_models::speech::recording::{Hearing, Stretch, listen};
    use jatayu_models::speech::transcribe::Hints;
    use jatayu_models::speech::transcribe::local::LocalTranscriber;
    use jatayu_models::speech::{SAMPLE_RATE, decode, local, wav};
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

    /// Somebody who has just spoken, and not a recording of something: what a
    /// recogniser hears in one go.
    const SHORT_MS: u64 = 30_000;

    /// One clip of a Jatayu's, heard as it says.
    pub(super) async fn one_clip(
        model: LocalModel,
        file: NamedTempFile,
        asked: Asked,
        more: wire::Hear,
    ) -> CommandResult<Heard> {
        let recogniser = local::recogniser_async(model).await?;
        blocking(move || {
            let invalid = |why: String| CommandError::new(codes::INVALID, why);
            let bytes = std::fs::read(file.path()).map_err(|e| {
                CommandError::new(codes::IO, format!("Could not read the clip: {e}."))
            })?;
            let clip = wav::decode(&bytes).map_err(|e| invalid(format!("The clip {e}.")))?;
            if clip.sample_rate != SAMPLE_RATE {
                return Err(invalid(format!("A clip is sent at {SAMPLE_RATE} Hz.")));
            }
            let expected = Expected { boosted: more.boosted, ..asked.expected };
            let language = asked.language.as_deref();
            let heard = recogniser.transcribe_as(&clip.samples, language, &expected, more.how)?;
            Ok(Heard {
                text: heard.text,
                jatayu: wire::HeardMore {
                    token_timestamps_ms: heard.token_timestamps_ms,
                    confidence: heard.confidence,
                },
            })
        })
        .await
    }

    /// A whole recording, and how long it is in milliseconds. `each` is handed what
    /// was said as it is heard, and may end it.
    pub(super) async fn recording(
        model: LocalModel,
        file: &NamedTempFile,
        asked: &Asked,
        each: &mut (dyn FnMut(&[TimedText]) -> ControlFlow<()> + Send),
    ) -> CommandResult<(Vec<TimedText>, u64)> {
        let path = file.path().to_path_buf();
        let waiting = blocking(move || is_short(&path)).await?;
        let transcriber = Box::new(LocalTranscriber::new(model));
        let language = asked.language.clone();
        let hearing = Hearing {
            waiting,
            ..Hearing::new(transcriber, language.clone(), model.as_str().into())
        };
        let hints = Hints::new(language, asked.expected.clone());
        let (reached, stop) = (AtomicU64::new(0), AtomicBool::new(false));
        let whole = Arc::new(Stretch::default());
        let said = listen(
            &Arc::new(hearing),
            &hints,
            file.path(),
            &whole,
            &reached,
            &stop,
            &mut |said, _| each(said),
        )
        .await?;
        Ok((said, reached.load(Ordering::Relaxed)))
    }

    /// Found out by decoding as much: a browser's recording does not say how long it is.
    fn is_short(path: &Path) -> CommandResult<bool> {
        let read =
            decode::decode_file(path, SHORT_MS as u32 + 1_000, &mut |_| ControlFlow::Break(()))?;
        Ok(read.duration_ms <= SHORT_MS)
    }
}

#[cfg(not(feature = "speech"))]
mod work {
    use super::*;
    use jatayu_models::error::CommandResult;

    fn not_built<T>() -> CommandResult<T> {
        Err(CommandError::new(
            codes::UNSUPPORTED,
            "This model server was not built to hear speech.",
        ))
    }

    pub(super) async fn one_clip(
        _: LocalModel,
        _: NamedTempFile,
        _: Asked,
        _: wire::Hear,
    ) -> CommandResult<Heard> {
        not_built()
    }

    pub(super) async fn recording(
        _: LocalModel,
        _: &NamedTempFile,
        _: &Asked,
        _: &mut (dyn FnMut(&[TimedText]) -> ControlFlow<()> + Send),
    ) -> CommandResult<(Vec<TimedText>, u64)> {
        not_built()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_is_a_code_or_still_to_be_found_out() {
        for code in ["en", "pt-BR", "yue", "zh_Hans"] {
            assert_eq!(language(code).as_deref(), Some(code));
        }
        for not_one in ["", "auto", "english", "e", "en; rm", "en-aaaaaaaaaaaaaaaa"] {
            assert_eq!(language(not_one), None, "{not_one}");
        }
    }

    #[test]
    fn a_prompt_is_cut_between_letters() {
        assert_eq!(cut("naïve".into(), 3), "na");
        assert_eq!(cut("short".into(), 100), "short");
    }
}
