//! The one HTTP client rig is handed, and what it writes into a chat request
//! on the way out: the prompt-cache breakpoints, Anthropic's dialect,
//! OpenRouter's privacy and a turn's pictures. See [`CacheMarks`].

use super::meter::{Probe, SseTap, counts_from_body, quota_error};
use super::pool::{PLAIN, Shared, sent_once_more, shared_for};
use bytes::Bytes;
use futures::StreamExt;
use jatayu_core::llm::openrouter;
use jatayu_core::usage::{Counts, Meter};
use rig_agent::core::http_client::sse::BoxedStream;
use rig_agent::core::http_client::{
    self, HttpClientExt, LazyBody, MultipartForm, Request, Response, StreamingResponse,
};
use rig_agent::core::wasm_compat::WasmCompatSend;
use serde_json::Value;

/// rig's HTTP client, writing prompt-cache breakpoints into a conversation's
/// chat requests when its provider wants them.
///
/// Most providers cache on their own, from the start of a request up to the
/// first thing that differs from one they have seen: OpenAI, DeepSeek, Z.ai's
/// GLM, xAI, Moonshot, and Gemini 2.5 and later. All they need is a request
/// that starts the same way each time, which is `system_prompt`'s and
/// `turn_note`'s business, not this one's. Anthropic's Claude, and Qwen on
/// Alibaba, cache nothing unless the request marks where a cacheable part
/// ends -- a `cache_control` on a content block -- and reading a request
/// that does not costs the full price every turn.
///
/// So the marks go where somebody reads them, which is decided once, from
/// the endpoint and the model, when the connection is opened:
///
/// - a Claude model, wherever it is served -- only a gateway that speaks
///   Anthropic's dialect serves one under that name;
/// - anything sent to OpenRouter, which passes them to the providers that
///   want them, translates them for OpenAI's newest models and lets the
///   rest cache as they would have -- except Gemini, which reads only the
///   last mark, the turn's own message, and so would be made to write a
///   cache every turn that the next turn cannot use;
/// - anything sent to Alibaba's own endpoints, which is Qwen.
///
/// Not to OpenAI, DeepSeek or Z.ai directly, whose own APIs have no such
/// field, cache without one, and may refuse a field they do not know -- and
/// not to a model on this machine, which has no cache to fill. Where nothing
/// is marked, a request goes as it came, unread.
///
/// See [`mark_cache_breakpoints`] for where they go.
#[derive(Clone, Debug)]
pub struct CacheMarks {
    /// The client its requests go out on, looked up for each one.
    shared: &'static Shared,
    /// Whether this connection's chat requests are marked.
    on: bool,
    /// Where this connection's chat requests are counted, when it is the
    /// server's shared model a person is using rather than their own.
    ///
    /// Counted here, in the one place every chat request leaves from, and
    /// not in the request's own parameters: those are set once and a second
    /// setting replaces the first, so a tag put there would silently undo
    /// the model's temperature and effort. `None` -- a personal install, or a
    /// person's own key -- leaves requests and answers exactly as they were,
    /// unread.
    meter: Option<Meter>,
    /// Whether this connection goes to Anthropic's own OpenAI-compatible
    /// endpoint, which refuses some of what other servers accept: see
    /// [`speak_to_anthropic`]. Every chat request on it is rewritten, a
    /// one-shot's as much as a conversation's.
    anthropic: bool,
}

impl Default for CacheMarks {
    fn default() -> Self {
        Self { shared: &PLAIN, on: false, meter: None, anthropic: false }
    }
}

/// The host of `endpoint`, lower-cased; empty when it is not a URL.
fn host_of_endpoint(endpoint: &str) -> String {
    reqwest::Url::parse(endpoint)
        .ok()
        .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
        .unwrap_or_default()
}

/// Whether `endpoint` is Anthropic's own API, not a gateway that serves a
/// Claude model.
fn is_anthropic(endpoint: &str) -> bool {
    host_of_endpoint(endpoint) == "api.anthropic.com"
}

/// Make a chat request one Anthropic's OpenAI-compatible endpoint accepts.
///
/// Its documentation lists what it answers with a 400 or ignores: a
/// `temperature` below 1 and a `top_p` on the current models, a
/// `reasoning_effort` (ignored), and a forced tool call -- `tool_choice`
/// `"required"` or a named function -- on the newest models. None of them
/// is something this app needs from Claude: the model is asked for its
/// defaults, and a turn that wanted a tool is left to choose (`"auto"`),
/// where the quick asks already read an answer written out as JSON text.
/// Returns whether anything was changed.
fn speak_to_anthropic(body: &mut Value) -> bool {
    let Some(map) = body.as_object_mut() else { return false };
    let mut changed = false;
    for field in ["temperature", "top_p", "reasoning_effort"] {
        changed |= map.remove(field).is_some();
    }
    let forced = match map.get("tool_choice") {
        Some(Value::String(choice)) => choice == "required",
        Some(Value::Object(choice)) => {
            choice.get("type").and_then(Value::as_str) == Some("function")
        }
        _ => false,
    };
    if forced {
        map.insert("tool_choice".into(), Value::String("auto".into()));
        changed = true;
    }
    changed
}

impl CacheMarks {
    /// The marks for a conversation with `model` at `endpoint`.
    pub fn for_conversation(endpoint: &str, model: &str) -> Self {
        let host = host_of_endpoint(endpoint);
        let on_host = |domain: &str| host == domain || host.ends_with(&format!(".{domain}"));
        let model = model.to_lowercase();
        // Anthropic's compatibility layer ignores `cache_control`, so a mark
        // there is a field it does not read; a Claude served anywhere else
        // is marked as before.
        let on = !is_anthropic(endpoint)
            && (model.contains("claude")
                || (on_host("openrouter.ai") && !model.contains("gemini"))
                || on_host("aliyuncs.com"));
        Self { shared: shared_for(endpoint), on, meter: None, anthropic: is_anthropic(endpoint) }
    }

    /// A connection that marks nothing, to `endpoint`: what a one-shot
    /// request goes out on.
    pub(super) fn unmarked(endpoint: &str) -> Self {
        Self {
            shared: shared_for(endpoint),
            on: false,
            meter: None,
            anthropic: is_anthropic(endpoint),
        }
    }

    /// These marks, counting their chat requests against `meter` if there
    /// is one.
    pub(super) fn metered(mut self, meter: Option<Meter>) -> Self {
        self.meter = meter;
        self
    }

    /// The meter, if this request is one that is counted: a chat request on
    /// a metered connection.
    fn meter_for(&self, path: &str) -> Option<Meter> {
        self.meter.clone().filter(|_| path.ends_with("/chat/completions"))
    }

    /// `req`, with its breakpoints written in if this connection marks and
    /// it is a chat request. Anything else -- or a body that is not JSON --
    /// goes as it came.
    fn marked<T: Into<Bytes>>(&self, req: Request<T>) -> Request<Bytes> {
        let (mut parts, body) = req.into_parts();
        let body: Bytes = body.into();
        let chat = parts.uri.path().ends_with("/chat/completions");
        // Every JSON body to OpenRouter, a chat request or not, is asked to
        // go only to providers that keep nothing: see `keep_private`.
        let private = openrouter::is_openrouter(&parts.uri.to_string());
        let pictured = crate::sights::may_mark(&body);
        if !(private || (chat && (self.on || self.anthropic || pictured))) {
            return Request::from_parts(parts, body);
        }
        let Ok(mut json) = serde_json::from_slice::<Value>(&body) else {
            return Request::from_parts(parts, body);
        };
        let mut changed = false;
        if chat {
            if self.anthropic {
                changed |= speak_to_anthropic(&mut json);
            }
            if self.on {
                changed |= mark_cache_breakpoints(&mut json);
            }
            // After the marks, which go by where the turn's own message is.
            if pictured {
                changed |= crate::sights::show(&mut json);
            }
        }
        if private && json.is_object() {
            openrouter::keep_private(&mut json);
            changed = true;
        }
        if !changed {
            return Request::from_parts(parts, body);
        }
        // The length changed; reqwest works it out again from the body.
        parts.headers.remove(http::header::CONTENT_LENGTH);
        let body = serde_json::to_vec(&json).map(Bytes::from).unwrap_or(body);
        Request::from_parts(parts, body)
    }
}

impl HttpClientExt for CacheMarks {
    fn send<T, U>(
        &self,
        req: Request<T>,
    ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + WasmCompatSend + 'static
    where
        T: Into<Bytes>,
        T: WasmCompatSend,
        U: From<Bytes>,
        U: WasmCompatSend + 'static,
    {
        let shared = self.shared;
        let meter = self.meter_for(req.uri().path());
        let req = self.marked(req);
        async move {
            let Some(meter) = meter else {
                return sent_once_more(shared, req, |client, req| async move {
                    client.send::<Bytes, U>(req).await
                })
                .await;
            };
            let probe = Probe::of(req.body());
            if let Err(refused) = meter.admit(probe.heavy) {
                return Err(quota_error(refused));
            }
            match sent_once_more(shared, req, |client, req| async move {
                client.send::<Bytes, Bytes>(req).await
            })
            .await
            {
                Ok(response) => {
                    let (parts, body) = response.into_parts();
                    let body: LazyBody<U> = Box::pin(async move {
                        let bytes = body.await?;
                        meter.record(&counts_from_body(&bytes, &probe));
                        Ok(U::from(bytes))
                    });
                    Ok(Response::from_parts(parts, body))
                }
                Err(error) => {
                    meter.record(&Counts { requests: 1, ..Counts::default() });
                    Err(error)
                }
            }
        }
    }

    fn send_multipart<U>(
        &self,
        req: Request<MultipartForm>,
    ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + WasmCompatSend + 'static
    where
        U: From<Bytes>,
        U: WasmCompatSend + 'static,
    {
        sent_once_more(self.shared, req, |client, req| async move {
            client.send_multipart::<U>(req).await
        })
    }

    fn send_streaming<T>(
        &self,
        req: Request<T>,
    ) -> impl Future<Output = http_client::Result<StreamingResponse>> + WasmCompatSend
    where
        T: Into<Bytes> + WasmCompatSend,
    {
        let shared = self.shared;
        let meter = self.meter_for(req.uri().path());
        let req = self.marked(req);
        async move {
            let Some(meter) = meter else {
                return sent_once_more(shared, req, |client, req| async move {
                    client.send_streaming(req).await
                })
                .await;
            };
            let probe = Probe::of(req.body());
            if let Err(refused) = meter.admit(probe.heavy) {
                return Err(quota_error(refused));
            }
            match sent_once_more(shared, req, |client, req| async move {
                client.send_streaming(req).await
            })
            .await
            {
                Ok(response) => {
                    let mut tap = SseTap::new(meter, probe);
                    Ok(response.map(|body| {
                        let counted = body.inspect(move |item| {
                            if let Ok(bytes) = item {
                                tap.feed(bytes);
                            }
                        });
                        let counted: BoxedStream = Box::pin(counted);
                        counted
                    }))
                }
                Err(error) => {
                    meter.record(&Counts { requests: 1, ..Counts::default() });
                    Err(error)
                }
            }
        }
    }
}

/// Mark where the parts of a chat request that the next one will repeat
/// end, for a provider that caches only what it is told to. Whether it
/// marked anything.
///
/// Three marks, of the four Anthropic allows:
///
/// - **The system prompt.** Tool schemas are read ahead of it, so this one
///   covers the twenty thousand tokens or so that are the same in every
///   conversation, and survives the history window moving on.
/// - **The thread so far** -- the message before this turn's own, usually
///   the last reply. The next turn's thread runs on past it, and a provider
///   looks back from a mark for a place it has cached before.
/// - **This turn's message.** Every step of a turn that calls tools repeats
///   everything up to it, so the second step onwards reads it from the
///   cache. The next turn does not: it replays this message without its
///   `turn_note`. So a turn that calls nothing pays the write premium on
///   its own message -- only that, the rest having been read from the mark
///   before it -- for the steps a turn that does call something saves.
///
/// Nothing after this turn's message is marked. rig sends a tool result as
/// a string, which not every provider takes as blocks, and a call made
/// without words would need an empty text block, which Anthropic refuses.
pub fn mark_cache_breakpoints(body: &mut Value) -> bool {
    let Some(messages) = body.get_mut("messages").and_then(Value::as_array_mut) else {
        return false;
    };
    let role = |m: &Value| m["role"].as_str().unwrap_or_default().to_string();
    let system = messages.iter().position(|m| role(m) == "system");
    let this_turn = messages.iter().rposition(|m| role(m) == "user");
    let before = this_turn
        .and_then(|i| i.checked_sub(1))
        .filter(|&i| matches!(role(&messages[i]).as_str(), "user" | "assistant"));
    let mut marked = false;
    for i in [system, before, this_turn].into_iter().flatten() {
        marked |= mark_message(&mut messages[i]);
    }
    marked
}

/// Put a breakpoint on the last block of `message`, turning text sent as a
/// plain string into the one block it stands for. Nothing to mark -- no
/// content, or an empty string -- is left alone.
fn mark_message(message: &mut Value) -> bool {
    let breakpoint = serde_json::json!({ "type": "ephemeral" });
    match message.get_mut("content") {
        Some(Value::String(text)) if !text.is_empty() => {
            let text = std::mem::take(text);
            message["content"] = serde_json::json!([
                { "type": "text", "text": text, "cache_control": breakpoint }
            ]);
            true
        }
        Some(Value::Array(blocks)) => match blocks.last_mut().and_then(Value::as_object_mut) {
            Some(block) => {
                block.insert("cache_control".into(), breakpoint);
                true
            }
            None => false,
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::meter::tests::{Tally, meter};
    use crate::llm::pool::tests::model_server;
    use crate::llm::pool::{built, direct};
    use std::time::Duration;

    #[test]
    fn only_a_chat_request_on_a_metered_connection_is_counted() {
        let tally = std::sync::Arc::new(Tally::default());
        let plain = CacheMarks::default();
        assert!(plain.meter_for("/v1/chat/completions").is_none());
        let metered = CacheMarks::default().metered(Some(meter(&tally)));
        assert!(metered.meter_for("/v1/chat/completions").is_some());
        assert!(metered.meter_for("/v1/models").is_none());
    }

    fn chat(model: &str, messages: Value) -> Value {
        serde_json::json!({ "model": model, "messages": messages, "stream": true })
    }

    fn sent(marks: &CacheMarks, body: &Value) -> Value {
        let req = Request::builder()
            .method("POST")
            .uri("https://example.org/api/v1/chat/completions")
            .header(http::header::CONTENT_LENGTH, "1")
            .body(serde_json::to_vec(body).unwrap())
            .unwrap();
        let req = marks.marked(req);
        if req.headers().contains_key(http::header::CONTENT_LENGTH) {
            assert_eq!(req.body().as_ref(), serde_json::to_vec(body).unwrap(), "untouched");
        }
        serde_json::from_slice(req.body()).unwrap()
    }

    fn marked_at(body: &Value) -> Vec<usize> {
        let messages = body["messages"].as_array().unwrap();
        (0..messages.len()).filter(|&i| messages[i].to_string().contains("cache_control")).collect()
    }

    #[test]
    fn the_system_prompt_the_thread_so_far_and_this_turn_are_marked() {
        let mut body = chat(
            "anthropic/claude-sonnet-4.5",
            serde_json::json!([
                { "role": "system", "content": "You are the assistant." },
                { "role": "user", "content": "one" },
                { "role": "assistant", "content": "Noted." },
                { "role": "user", "content": [
                    { "type": "text", "text": "<application_note>…</application_note> two" },
                    { "type": "image_url", "image_url": { "url": "data:image/png;base64,AA" } },
                ] },
                { "role": "assistant", "content": null, "tool_calls": [] },
                { "role": "tool", "tool_call_id": "call_1", "content": "{}" },
            ]),
        );
        assert!(mark_cache_breakpoints(&mut body));
        assert_eq!(marked_at(&body), [0, 2, 3]);
        let system = &body["messages"][0]["content"][0];
        assert_eq!(system["text"], "You are the assistant.", "a string becomes its one block");
        assert_eq!(system["cache_control"]["type"], "ephemeral");
        let this_turn = body["messages"][3]["content"].as_array().unwrap();
        assert!(this_turn[0].get("cache_control").is_none(), "only the last block");
        assert_eq!(this_turn[1]["cache_control"]["type"], "ephemeral");
        assert_eq!(body["messages"][5]["content"], "{}", "a tool result goes as it came");
    }

    #[test]
    fn a_first_turn_marks_the_system_prompt_and_its_own_message_once_each() {
        let mut body = chat(
            "claude",
            serde_json::json!([
                { "role": "system", "content": "rules" },
                { "role": "user", "content": "hello" },
            ]),
        );
        assert!(mark_cache_breakpoints(&mut body));
        assert_eq!(marked_at(&body), [0, 1]);
        assert_eq!(body.to_string().matches("cache_control").count(), 2);

        let mut empty = chat("claude", serde_json::json!([]));
        assert!(!mark_cache_breakpoints(&mut empty));
    }

    #[test]
    fn marks_go_to_openrouter_and_to_claude_and_nowhere_else() {
        let messages = serde_json::json!([
            { "role": "system", "content": "rules" },
            { "role": "user", "content": "hello" },
        ]);
        let marks = CacheMarks::for_conversation;
        for model in ["deepseek/deepseek-v3.2", "z-ai/glm-4.6", "anthropic/claude-opus-4.1"] {
            let openrouter = marks("https://openrouter.ai/api/v1", model);
            assert_eq!(marked_at(&sent(&openrouter, &chat(model, messages.clone()))), [0, 1]);
        }
        let qwen = marks("https://dashscope-intl.aliyuncs.com/compatible-mode/v1", "qwen-max");
        assert_eq!(marked_at(&sent(&qwen, &chat("qwen-max", messages.clone()))), [0, 1]);

        // DeepSeek, Z.ai and OpenAI cache by themselves, and have no field
        // for a mark.
        for (endpoint, model) in [
            ("https://api.deepseek.com/v1", "deepseek-chat"),
            ("https://api.z.ai/api/paas/v4", "glm-4.6"),
            ("https://api.openai.com/v1", "gpt-5.1"),
            ("http://127.0.0.1:11434/v1", "qwen3:32b"),
            // Gemini reads only the last mark, which never repeats.
            ("https://openrouter.ai/api/v1", "google/gemini-2.5-pro"),
            ("https://notopenrouter.ai/v1", "deepseek-chat"),
            // Anthropic's own compatibility layer ignores cache_control.
            ("https://api.anthropic.com/v1", "claude-sonnet-5-5"),
        ] {
            let body = chat(model, messages.clone());
            assert_eq!(sent(&marks(endpoint, model), &body), body, "{endpoint} {model}");
        }

        // A gateway serving Claude by that name speaks Anthropic's dialect.
        let gateway = marks("https://llm.example.org/v1", "claude-sonnet-4-5");
        assert_eq!(
            marked_at(&sent(&gateway, &chat("claude-sonnet-4-5", messages.clone()))),
            [0, 1]
        );

        // And a one-shot request is never marked, wherever it goes.
        let one_shot = CacheMarks::default();
        let body = chat("anthropic/claude-opus-4.1", messages);
        assert_eq!(sent(&one_shot, &body), body);
    }

    #[test]
    fn what_anthropic_s_compatible_endpoint_refuses_is_taken_out_of_every_chat_request() {
        let body = serde_json::json!({
            "model": "claude-sonnet-5-5",
            "temperature": 0.2,
            "top_p": 0.9,
            "reasoning_effort": "high",
            "tool_choice": "required",
            "messages": [{ "role": "user", "content": "hi" }],
        });
        let expected = serde_json::json!({
            "model": "claude-sonnet-5-5",
            "tool_choice": "auto",
            "messages": [{ "role": "user", "content": "hi" }],
        });
        // A conversation and a one-shot are rewritten alike.
        let conversation = CacheMarks::for_conversation("https://api.anthropic.com/v1", "claude");
        assert_eq!(sent(&conversation, &body), expected);
        let one_shot = CacheMarks::unmarked("https://api.anthropic.com/v1");
        assert_eq!(sent(&one_shot, &body), expected);

        let named = serde_json::json!({ "tool_choice": { "type": "function", "function": { "name": "answer" } } });
        let mut named = named;
        assert!(speak_to_anthropic(&mut named));
        assert_eq!(named["tool_choice"], "auto");
        let mut auto = serde_json::json!({ "tool_choice": "auto", "temperature": 1 });
        assert!(speak_to_anthropic(&mut auto));
        assert_eq!(auto, serde_json::json!({ "tool_choice": "auto" }));
        let mut plain = serde_json::json!({ "tool_choice": "none" });
        assert!(!speak_to_anthropic(&mut plain));

        // Anyone else keeps what was asked, forced tools included.
        let elsewhere = CacheMarks::unmarked("https://api.openai.com/v1");
        assert_eq!(sent(&elsewhere, &body), body);
    }

    /// A request whose connection breaks after it was written -- the provider
    /// may have it, and be working on it -- is not sent a second time: the
    /// failure is handed back rather than paid for twice. (A connection that
    /// went stale across a sleep is never used: the client is built afresh
    /// after one, see `a_client_is_built_again_after_a_sleep_or_a_long_wait`.)
    /// A connection that cannot be opened at all is tried once more, on a
    /// client built afresh.
    #[tokio::test]
    async fn a_request_cut_off_after_it_was_sent_is_not_sent_again() {
        use std::sync::atomic::Ordering;
        static OURS: Shared = Shared::new(direct);
        let (endpoint, accepted) = model_server(true).await;
        let marks = CacheMarks { shared: &OURS, on: false, meter: None, anthropic: false };
        let within = |what| tokio::time::timeout(Duration::from_secs(20), what);
        let ask = || {
            Request::builder()
                .method("POST")
                .uri(format!("{endpoint}/chat/completions"))
                .body(Bytes::from_static(b"{}"))
                .unwrap()
        };

        let sent = within(marks.send::<Bytes, Bytes>(ask())).await.unwrap().expect("answered");
        assert_eq!(sent.into_body().await.unwrap(), "ok");
        tokio::time::sleep(Duration::from_millis(100)).await;
        // The server reads this one whole, then hangs up without answering.
        assert!(within(marks.send::<Bytes, Bytes>(ask())).await.unwrap().is_err());
        assert_eq!(accepted.load(Ordering::SeqCst), 1, "not sent again on a new connection");

        // Nobody there at all: tried twice, and the failure handed back.
        let (_, before) = OURS.get().unwrap();
        let gone = {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            listener.local_addr().unwrap()
        };
        let req = Request::builder().uri(format!("http://{gone}/v1/models")).body(Bytes::new());
        assert!(within(marks.send::<Bytes, Bytes>(req.unwrap())).await.unwrap().is_err());
        assert_eq!(OURS.get().unwrap().1, before + 1, "the second try on a client built afresh");
    }

    /// A client that cannot be built is not replaced by a plain one, which
    /// would follow redirects anywhere and resolve to any address: nothing
    /// is sent, and the failure says why.
    #[tokio::test]
    async fn a_client_that_cannot_be_built_sends_nothing() {
        use std::sync::atomic::Ordering;
        static OURS: Shared = Shared::new(|| built(reqwest::Client::builder().user_agent("\n")));
        let (endpoint, accepted) = model_server(false).await;
        let marks = CacheMarks { shared: &OURS, on: false, meter: None, anthropic: false };
        let req = Request::builder().uri(format!("{endpoint}/models")).body(Bytes::new());

        let failed = match marks.send::<Bytes, Bytes>(req.unwrap()).await {
            Ok(_) => panic!("sent on a client that could not be built"),
            Err(failed) => failed,
        };

        assert!(failed.to_string().contains("could not start the fetcher"), "{failed}");
        assert_eq!(accepted.load(Ordering::SeqCst), 0, "nothing reached the server");
    }

    #[test]
    fn everything_sent_to_openrouter_keeps_to_providers_that_keep_nothing() {
        let body = chat("anthropic/claude-sonnet-5.5", serde_json::json!([]));
        let send = |marks: &CacheMarks, uri: &str, body: &Value| -> Value {
            let req = Request::builder()
                .method("POST")
                .uri(uri)
                .body(serde_json::to_vec(body).unwrap())
                .unwrap();
            serde_json::from_slice(marks.marked(req).body()).unwrap()
        };
        let url = "https://openrouter.ai/api/v1/chat/completions";
        for marks in [
            CacheMarks::default(),
            CacheMarks::unmarked(url),
            CacheMarks::for_conversation(url, "anthropic/claude-sonnet-5.5"),
        ] {
            let out = send(&marks, url, &body);
            assert_eq!(out["provider"]["data_collection"], "deny");
        }
        // One that said "allow" is overridden, and its other settings kept.
        let mut allowed = body.clone();
        allowed["provider"] = serde_json::json!({ "data_collection": "allow", "sort": "price" });
        let out = send(&CacheMarks::default(), url, &allowed);
        assert_eq!(out["provider"]["data_collection"], "deny");
        assert_eq!(out["provider"]["sort"], "price");
        // Not a chat request, and still private.
        let out = send(&CacheMarks::default(), "https://openrouter.ai/api/v1/images", &body);
        assert_eq!(out["provider"]["data_collection"], "deny");
        // Nobody else is sent a field they do not know.
        let out = send(&CacheMarks::default(), "https://api.openai.com/v1/chat/completions", &body);
        assert!(out.get("provider").is_none());
    }

    #[test]
    fn a_request_that_is_not_a_chat_goes_as_it_came() {
        let marks = CacheMarks::for_conversation("https://openrouter.ai/api/v1", "z-ai/glm-4.6");
        let req = Request::builder()
            .uri("https://openrouter.ai/api/v1/embeddings")
            .body(b"{\"messages\":[{\"role\":\"user\",\"content\":\"x\"}]}".to_vec())
            .unwrap();
        let body = marks.marked(req).into_body();
        assert!(!String::from_utf8_lossy(&body).contains("cache_control"));
    }
}
