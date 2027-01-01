//! A model server, asked for what this computer would otherwise run itself.
//!
//! The other end is `jatayu-model-server`, in a container or in another Jatayu.
//! Not the client for OpenAI in `jatayu-service-engines`, though the routes are
//! OpenAI's: that one sends what every provider understands, which leaves out
//! what makes these models good at what Jatayu does -- the words to expect, a
//! second hearing, the acting cues in a sentence, who is waiting. See [`wire`].
//!
//! Three rules:
//!
//! - **Exact.** A Jatayu names the model it was set to use and is told when that
//!   is missing. It is a stranger's tool that gets another in its place.
//! - **Never a copy of its own.** A server that does not answer is an error that
//!   says so. Loading gigabytes here instead, unasked, is what somebody who
//!   chose a server does not want.
//! - **Loading is not work.** A model is loaded with [`Server::load`], which may
//!   take minutes; the limits on the rest are for the work alone.
//!
//! # Questions that cannot wait
//!
//! "Is it downloaded", "is it in memory" are asked from code that is not async
//! and must not wait for a network ([`Server::model`]). They are answered from
//! the status last read, and asking sets off another reading when that is old.
//! Until the first has arrived nothing is known, and nothing is then taken to be
//! missing: the request itself says what is wrong.
//!
//! # A runtime of its own
//!
//! A [`Recogniser`](crate::speech::local::Recogniser) is called from threads that
//! block, and the rest from tasks. Both hand their request to one small runtime
//! kept for this, so that a connection is never tied to a runtime that has gone.

pub mod wire;

use crate::decision::{Choice, ChoiceOption};
use crate::error::{CommandError, CommandResult, codes};
use crate::infer::wire::RecMode;
use crate::speech::synth::Speech;
use crate::speech::wav;
use jatayu_core::llm::{LLMProviderConfig, is_home_network_http, is_loopback};
use jatayu_core::meeting::SAMPLE_RATE;
use jatayu_core::speech::words::Expected;
use serde::de::DeserializeOwned;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use wire::{Heard, Loaded, ModelStatus, Refusal, Status};

/// How long a status is believed before asking for it sets off another reading.
const FRESH: Duration = Duration::from_secs(10);
/// How long after it answered a model is taken to be still in memory there.
const STILL_LOADED: Duration = Duration::from_secs(5 * 60);

const CONNECT: Duration = Duration::from_secs(5);
/// For what the server answers at once.
const PROMPT: Duration = Duration::from_secs(15);
/// Several gigabytes off a slow disk.
const LOADING: Duration = Duration::from_secs(5 * 60);
/// For one decision, one sentence said, or one clip heard, with others before it.
const WORK: Duration = Duration::from_secs(2 * 60);
/// A connection that fails this soon after a request was sent on it was dead
/// already, and the request was not begun.
const AT_ONCE: Duration = Duration::from_millis(500);
/// A picture may take ten minutes on a processor (`images::local`).
const PICTURE: Duration = Duration::from_secs(11 * 60);
/// The most of an answer that is read: a picture, or a minute of speech.
const MAX_ANSWER: usize = 64 * 1024 * 1024;

/// Where a model server is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    /// `http://studio.local:7396`, without the `/v1`.
    pub url: String,
    pub key: String,
}

impl Address {
    /// `url` and `key` as somebody typed them. The address is held to the same
    /// rules as a chat model's: https, unless it is this computer or one on the
    /// home network, because the key and the audio go with the request.
    pub fn new(url: &str, key: &str) -> CommandResult<Self> {
        let url = url.trim().trim_end_matches('/');
        let url = url.strip_suffix("/v1").unwrap_or(url).to_string();
        let invalid = |why: &str| CommandError::new(codes::INVALID, why);
        if url.is_empty() {
            return Err(invalid(
                "Put in the model server’s address, such as http://studio.local:7396.",
            ));
        }
        LLMProviderConfig { base_url: Some(url.clone()), ..Default::default() }.validate()?;
        let parsed = reqwest::Url::parse(&url).map_err(|_| invalid("that is not an address"))?;
        if parsed.host_str().is_none() || parsed.query().is_some() {
            return Err(invalid("that is not an address"));
        }
        Ok(Self { url, key: key.trim().to_string() })
    }

    /// Whether it is this computer: a container here, and nothing leaves it.
    pub fn is_here(&self) -> bool {
        is_loopback(&self.url)
    }

    /// The computer and port, for a sentence.
    fn host(&self) -> &str {
        self.url.split_once("://").map_or(self.url.as_str(), |(_, rest)| rest)
    }
}

/// A model server that has been chosen. See this module's doc.
pub struct Server {
    address: Address,
    http: reqwest::Client,
    seen: Mutex<Seen>,
}

/// What was last learned of the server.
#[derive(Default)]
struct Seen {
    status: Option<Arc<Status>>,
    read_at: Option<Instant>,
    reading: bool,
    /// Why it could not be reached, when that is the last thing that happened.
    unreachable: Option<String>,
    /// When each model last answered.
    answered: Vec<(String, Instant)>,
}

impl Seen {
    /// The server is not there, which is why `why` is said. Whatever was in its
    /// memory is not in it when it is back.
    fn gone(&mut self, why: String) {
        self.unreachable = Some(why);
        self.answered.clear();
        if let Some(status) = &mut self.status {
            for model in &mut Arc::make_mut(status).models {
                model.loaded = false;
            }
        }
    }
}

fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("model-server-client")
            .enable_all()
            .build()
            .expect("two threads can be started")
    })
}

/// Stops the request when whoever asked has gone.
struct Asked<T>(tokio::task::JoinHandle<T>);

impl<T> Drop for Asked<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// `request`, sent from the runtime kept for it.
async fn sent<T: Send + 'static>(
    request: impl Future<Output = CommandResult<T>> + Send + 'static,
) -> CommandResult<T> {
    let mut asked = Asked(runtime().spawn(request));
    (&mut asked.0).await.map_err(|e| {
        CommandError::new(codes::INTERNAL, format!("the request to the model server failed: {e}"))
    })?
}

/// [`sent`], from a thread that blocks.
fn waited<T: Send + 'static>(
    request: impl Future<Output = CommandResult<T>> + Send + 'static,
) -> CommandResult<T> {
    let (answer, answered) = std::sync::mpsc::sync_channel(1);
    runtime().spawn(async move {
        let _ = answer.send(request.await);
    });
    answered.recv().unwrap_or_else(|_| {
        Err(CommandError::new(codes::INTERNAL, "the request to the model server was dropped"))
    })
}

impl Server {
    /// Not asked anything yet: [`Self::refresh`] does that.
    pub fn new(address: Address) -> CommandResult<Arc<Self>> {
        let mut http = reqwest::Client::builder()
            .connect_timeout(CONNECT)
            // The key goes to the address that was typed and no other.
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(crate::http::USER_AGENT);
        if address.is_here() || is_home_network_http(&address.url) {
            http = http.no_proxy();
        }
        let http = http.build().map_err(|e| {
            CommandError::new(codes::NETWORK, format!("could not start the fetcher: {e}"))
        })?;
        Ok(Arc::new(Self { address, http, seen: Mutex::default() }))
    }

    pub fn address(&self) -> &Address {
        &self.address
    }

    fn seen(&self) -> MutexGuard<'_, Seen> {
        self.seen.lock().unwrap_or_else(|e| e.into_inner())
    }

    // ── What is known without waiting ──────────────────────────────────────

    /// `id` as the server last said it was; `None` when it has not said
    /// anything, or has no such model. Never waits: see this module's doc.
    pub fn model(self: &Arc<Self>, id: &str) -> Option<ModelStatus> {
        self.status()?.model(id).cloned()
    }

    fn status(self: &Arc<Self>) -> Option<Arc<Status>> {
        let (status, old) = {
            let mut seen = self.seen();
            let old = !seen.reading && seen.read_at.is_none_or(|at| at.elapsed() > FRESH);
            seen.reading |= old;
            (seen.status.clone(), old)
        };
        if old {
            let server = self.clone();
            runtime().spawn(async move {
                let _ = server.read_status().await;
            });
        }
        status
    }

    /// Why the server could not be reached, when it could not.
    pub fn unreachable(self: &Arc<Self>) -> Option<String> {
        self.status();
        self.seen().unreachable.clone()
    }

    /// Whether `id` is in the server's memory, as far as is known.
    pub fn loaded(self: &Arc<Self>, id: &str) -> bool {
        // First, because it has the status read again when that is old.
        let said = self.model(id).is_some_and(|m| m.loaded);
        let lately = |(model, at): &(String, Instant)| model == id && at.elapsed() < STILL_LOADED;
        said || self.seen().answered.iter().any(lately)
    }

    /// Read the server's status now. What a page that lists its models does
    /// first, and what a check of the address is.
    pub async fn refresh(self: &Arc<Self>) -> CommandResult<Arc<Status>> {
        let server = self.clone();
        sent(async move { server.read_status().await }).await
    }

    async fn read_status(&self) -> CommandResult<Arc<Status>> {
        let asked_at = Instant::now();
        let request = self.http.get(self.url("jatayu/status")).timeout(PROMPT);
        let status = self.json::<Status>(request).await.map(Arc::new);
        let mut seen = self.seen();
        seen.reading = false;
        // A failure is old as soon as it is answered too, or every question in
        // the meantime would ask again.
        seen.read_at = Some(Instant::now());
        if let Ok(status) = &status {
            seen.status = Some(status.clone());
            // What it says now is truer than that something answered before.
            let in_memory = |id: &str| status.model(id).is_some_and(|m| m.loaded);
            seen.answered.retain(|(id, at)| *at > asked_at || in_memory(id));
        }
        status
    }

    // ── Asking ─────────────────────────────────────────────────────────────

    /// Have `id` in memory there, loading it if need be.
    pub async fn load(self: &Arc<Self>, id: &str, speaker: u32) -> CommandResult<Loaded> {
        sent(self.clone().loading(id.to_string(), speaker)).await
    }

    /// [`Self::load`], from a thread that blocks.
    pub fn load_waiting(self: &Arc<Self>, id: &str) -> CommandResult<Loaded> {
        waited(self.clone().loading(id.to_string(), 0))
    }

    async fn loading(self: Arc<Self>, id: String, speaker: u32) -> CommandResult<Loaded> {
        let request = self
            .http
            .post(self.url(&format!("jatayu/models/{id}/load")))
            .json(&wire::Load { speaker })
            .timeout(LOADING);
        let loaded = self.json(request).await?;
        self.answered(&id);
        Ok(loaded)
    }

    /// One clip, heard by the recogniser `id`. Blocks.
    pub fn hear(
        self: &Arc<Self>,
        id: &str,
        samples: &[i16],
        language: Option<&str>,
        expected: &Expected,
        how: RecMode,
    ) -> CommandResult<Heard> {
        let (server, id) = (self.clone(), id.to_string());
        let clip = wav::encode(samples, SAMPLE_RATE);
        // As long again as the clip, for a processor that only just keeps up.
        let limit =
            WORK + Duration::from_millis(2 * crate::speech::pcm::duration_ms(samples.len()));
        let more = wire::Hear { how, boosted: expected.boosted.clone() };
        let (language, prompt) = (language.map(str::to_string), expected.prompt.clone());
        waited(async move {
            let form = || {
                let more = serde_json::to_string(&more).unwrap_or_default();
                let file = reqwest::multipart::Part::bytes(clip.clone())
                    .file_name("clip.wav")
                    .mime_str("audio/wav")
                    .expect("a mime type");
                let mut form = reqwest::multipart::Form::new()
                    .part("file", file)
                    .text("model", id.clone())
                    .text("jatayu", more);
                if let Some(language) = &language {
                    form = form.text("language", language.clone());
                }
                if !prompt.is_empty() {
                    form = form.text("prompt", prompt.clone());
                }
                form
            };
            let url = server.url("audio/transcriptions");
            let heard =
                server.again(|| server.http.post(&url).multipart(form()).timeout(limit)).await?;
            let heard = server.read_json(heard).await?;
            server.answered(&id);
            Ok(heard)
        })
    }

    /// `script`, a sentence in the terms of [`crate::speech::script`], said by
    /// the voice `id`.
    pub async fn say(
        self: &Arc<Self>,
        id: &str,
        speaker: u32,
        speed: f32,
        script: &str,
    ) -> CommandResult<Speech> {
        let body = serde_json::json!({
            "model": id,
            "input": script,
            "response_format": "wav",
            "speed": speed,
            "jatayu": wire::Say { script: true, speaker },
        });
        let (server, id) = (self.clone(), id.to_string());
        sent(async move {
            let url = server.url("audio/speech");
            let said = server.again(|| server.http.post(&url).json(&body).timeout(WORK)).await?;
            let said = server.read(said).await?;
            server.answered(&id);
            wav::decode(&said)
                .map_err(|e| CommandError::new(codes::PROVIDER, format!("The model server {e}.")))
        })
        .await
    }

    /// Which of `options` fits `state`, by the decision model `id`.
    pub async fn choose(
        self: &Arc<Self>,
        id: &str,
        state: &str,
        instructions: &str,
        options: &[ChoiceOption],
        interactive: bool,
    ) -> CommandResult<Choice> {
        const QUESTION: &str = "choice";
        let choices: Vec<_> = options
            .iter()
            .map(|o| serde_json::json!({ "value": o.name.trim(), "description": o.description }))
            .collect();
        let body = serde_json::json!({
            "model": id,
            "input": state,
            "questions": [{
                "type": "choice",
                "name": QUESTION,
                "instructions": instructions,
                "choices": choices,
            }],
            "jatayu": wire::Decide { interactive },
        });
        let (server, id) = (self.clone(), id.to_string());
        sent(async move {
            let url = server.url("decisions");
            let answer = server.again(|| server.http.post(&url).json(&body).timeout(WORK)).await?;
            let answer: serde_json::Value = server.read_json(answer).await?;
            server.answered(&id);
            let answer = &answer["answers"][0];
            let name = answer["choice"].as_str().ok_or_else(|| {
                CommandError::new(codes::PROVIDER, "The model server’s answer named no choice.")
            })?;
            let probability = answer["probabilities"]
                .as_array()
                .and_then(|all| all.iter().find(|p| p["value"].as_str() == Some(name)))
                .and_then(|p| p["probability"].as_f64());
            Ok(Choice {
                name: name.to_string(),
                confidence: answer["confidence"].as_f64(),
                probability,
            })
        })
        .await
    }

    /// The picture `id` makes of `prompt`, a PNG of `width` by `height`.
    pub async fn paint(
        self: &Arc<Self>,
        id: &str,
        prompt: &str,
        (width, height): (u32, u32),
    ) -> CommandResult<Vec<u8>> {
        use base64::Engine;
        let body = serde_json::json!({
            "model": id,
            "prompt": prompt,
            "size": format!("{width}x{height}"),
            "response_format": "b64_json",
        });
        let (server, id) = (self.clone(), id.to_string());
        sent(async move {
            let url = server.url("images/generations");
            let made = server.again(|| server.http.post(&url).json(&body).timeout(PICTURE)).await?;
            let made: serde_json::Value = server.read_json(made).await?;
            server.answered(&id);
            made["data"][0]["b64_json"]
                .as_str()
                .and_then(|b64| base64::engine::general_purpose::STANDARD.decode(b64).ok())
                .ok_or_else(|| {
                    CommandError::new(codes::UNREADABLE, "The model server sent no picture.")
                })
        })
        .await
    }

    /// Start `id` downloading there.
    pub async fn download(self: &Arc<Self>, id: &str) -> CommandResult<()> {
        self.change(reqwest::Method::POST, format!("jatayu/models/{id}/download")).await
    }

    /// Stop `id`'s download there.
    pub async fn cancel(self: &Arc<Self>, id: &str) -> CommandResult<()> {
        self.change(reqwest::Method::DELETE, format!("jatayu/models/{id}/download")).await
    }

    /// Delete `id`'s files there.
    pub async fn delete(self: &Arc<Self>, id: &str) -> CommandResult<()> {
        self.change(reqwest::Method::DELETE, format!("jatayu/models/{id}")).await
    }

    /// Something that changes what the server has, after which its status is
    /// read again so that the next question is answered rightly.
    async fn change(self: &Arc<Self>, method: reqwest::Method, path: String) -> CommandResult<()> {
        let server = self.clone();
        sent(async move {
            let request = server.http.request(method, server.url(&path)).timeout(PROMPT);
            let answer = server.again(|| request.try_clone().expect("it has no body")).await?;
            server.read(answer).await?;
            server.read_status().await.map(drop)
        })
        .await
    }

    // ── The requests themselves ────────────────────────────────────────────

    fn url(&self, path: &str) -> String {
        format!("{}/v1/{path}", self.address.url)
    }

    /// `id` has just answered, so it is in memory there.
    fn answered(&self, id: &str) {
        let mut seen = self.seen();
        seen.answered.retain(|(model, _)| model != id);
        seen.answered.push((id.to_string(), Instant::now()));
    }

    /// Send `request`, and once more when the connection failed [`AT_ONCE`]: one
    /// kept open from before the server was restarted fails so. One that fails
    /// later was being answered, and minutes of work are not asked for twice.
    async fn again(
        &self,
        request: impl Fn() -> reqwest::RequestBuilder,
    ) -> CommandResult<reqwest::Response> {
        let send = || request().bearer_auth(&self.address.key).header(wire::EXACT, "1").send();
        let asked_at = Instant::now();
        let answer = match send().await {
            Err(e) if !e.is_timeout() && asked_at.elapsed() < AT_ONCE => send().await,
            answer => answer,
        };
        let mut seen = self.seen();
        match answer {
            Ok(answer) => {
                seen.unreachable = None;
                Ok(answer)
            }
            Err(e) if e.is_timeout() && !e.is_connect() => Err(CommandError::new(
                codes::TIMED_OUT,
                format!("The model server at {} took too long.", self.address.host()),
            )),
            Err(e) => {
                tracing::warn!(error = %crate::http::strip_url(&e.to_string()), "the model server did not answer");
                let why = format!(
                    "The model server at {} isn’t answering. Check that it is running, or choose \
                     In Jatayu in Settings → Models.",
                    self.address.host()
                );
                seen.gone(why.clone());
                Err(CommandError::new(codes::UNREACHABLE, why))
            }
        }
    }

    async fn read(&self, answer: reqwest::Response) -> CommandResult<Vec<u8>> {
        let status = answer.status();
        let body = crate::http::read_capped(answer, MAX_ANSWER, || {
            "The model server’s answer was too large to read.".into()
        })
        .await?;
        if status.is_success() {
            return Ok(body.to_vec());
        }
        Err(self.refused(status, &body))
    }

    async fn read_json<T: DeserializeOwned>(&self, answer: reqwest::Response) -> CommandResult<T> {
        let body = self.read(answer).await?;
        serde_json::from_slice(&body).map_err(|_| self.not_one())
    }

    async fn json<T: DeserializeOwned>(
        &self,
        request: reqwest::RequestBuilder,
    ) -> CommandResult<T> {
        let answer = self.again(|| request.try_clone().expect("it can be sent twice")).await?;
        self.read_json(answer).await
    }

    fn not_one(&self) -> CommandError {
        CommandError::new(
            codes::PROVIDER,
            format!("What answers at {} is not a Jatayu model server.", self.address.host()),
        )
    }

    /// The server's own sentence and code, when it sent one.
    fn refused(&self, status: reqwest::StatusCode, body: &[u8]) -> CommandError {
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return CommandError::new(
                codes::FORBIDDEN,
                format!(
                    "The model server at {} didn’t accept the key. Copy it again in Settings → \
                     Models.",
                    self.address.host()
                ),
            );
        }
        let Ok(Refusal { error }) = serde_json::from_slice(body) else {
            return self.not_one();
        };
        let known = |code: &String| codes::ALL.iter().find(|known| *known == code).copied();
        let code = error.code.as_ref().and_then(known).unwrap_or(codes::PROVIDER);
        CommandError::new(code, error.message)
    }
}

#[cfg(test)]
mod tests;
