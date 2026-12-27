//! The browser extension's routes -- save a link, save a page as a note, ask
//! the assistant about a page, read a page for it -- and what `hello` adds
//! for them, over real sockets: the shell's loopback listener against a
//! [`Forward`] that writes down what it was handed, and the sharing
//! server's TLS router against a real vault.
//!
//! What is checked is what an extension depends on: which token reaches
//! which route, that nothing is read before the token checked out, that the
//! command and arguments that reach the vault are the right ones, and that
//! the ask route's stream starts with the conversation and can never be
//! talked out of being read-only. And for a turn lent the panel's tab: that
//! a call goes down the stream, only its own connection's answer comes back
//! to it, and closing the stream is noticed.

use futures::future::BoxFuture;
use jatayu_core::screentime::{CollectorConfig, IngestReport};
use jatayu_server::auth::Registry;
use jatayu_server::screentime::{self, Forward, HeartbeatBody};
use jatayu_service::agent::{AgentEvent, Sink};
use jatayu_service::tab::{Tab, TabCall};
use jatayu_service::{CommandError, CommandResult, Ctx, Scope, Service};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::oneshot;

const ORIGIN: &str = "chrome-extension://abcdefghijklmnop";

// ---- the loopback listener ---------------------------------------------------

#[derive(Default)]
struct Fake {
    calls: Mutex<Vec<(&'static str, Value)>>,
    asks: Mutex<Vec<Value>>,
    /// Fail an ask with this before it says anything.
    refuse_ask: Mutex<Option<CommandError>>,
    /// Fail an ask with this after it said something.
    fail_ask_late: Mutex<Option<String>>,
    /// Whether each ask was lent a tab.
    lent: Mutex<Vec<bool>>,
    /// Give the next ask's tab to the test, and keep the turn running until
    /// the test ends it.
    hand: Mutex<Option<oneshot::Sender<Handed>>>,
}

/// A running turn, as the test holds it.
struct Handed {
    tab: Option<Arc<dyn Tab>>,
    end: oneshot::Sender<()>,
}

impl Forward for Fake {
    fn device(&self) -> String {
        "laptop".into()
    }

    fn record(&self, _body: HeartbeatBody) -> BoxFuture<'static, CommandResult<IngestReport>> {
        Box::pin(async { Ok(IngestReport { accepted: 0, rejected: 0, spans: 0 }) })
    }

    fn config(&self) -> BoxFuture<'static, CommandResult<CollectorConfig>> {
        Box::pin(async {
            Ok(CollectorConfig {
                idle_minutes: 5,
                keep_titles: false,
                limits: Vec::new(),
                off: false,
            })
        })
    }

    fn heard(&self, _collector: &str) {}

    fn call(
        &self,
        _ctx: Ctx,
        command: &'static str,
        args: Value,
    ) -> BoxFuture<'static, CommandResult<Value>> {
        self.calls.lock().unwrap().push((command, args));
        Box::pin(async move {
            Ok(match command {
                "clip_link" => json!({ "itemId": "item-1", "existed": false }),
                "wanted_page" => json!({ "id": "p1", "url": "https://example.com/a" }),
                "answer_page" => json!(true),
                _ => json!({ "noteId": "note-1", "title": "A page" }),
            })
        })
    }

    fn ask(
        &self,
        _ctx: Ctx,
        args: Value,
        sink: Sink,
        tab: Option<Arc<dyn Tab>>,
    ) -> BoxFuture<'static, CommandResult<()>> {
        self.asks.lock().unwrap().push(args);
        self.lent.lock().unwrap().push(tab.is_some());
        let hand = self.hand.lock().unwrap().take();
        let refuse = self.refuse_ask.lock().unwrap().take();
        let late = self.fail_ask_late.lock().unwrap().take();
        Box::pin(async move {
            if let Some(e) = refuse {
                return Err(e);
            }
            sink(AgentEvent::Started { message_id: "m1".into() });
            sink(AgentEvent::Delta { text: "Hello".into() });
            if let Some(hand) = hand {
                let (end, ended) = oneshot::channel();
                let _ = hand.send(Handed { tab, end });
                let _ = ended.await;
            }
            match late {
                Some(message) => Err(CommandError::new("internal", message)),
                None => Ok(()),
            }
        })
    }
}

struct Loopback {
    _dir: tempfile::TempDir,
    registry: Arc<Registry>,
    fake: Arc<Fake>,
    running: jatayu_server::Running<Arc<screentime::Listener>>,
    base: String,
    http: reqwest::Client,
}

impl Loopback {
    async fn start() -> Loopback {
        let dir = tempfile::tempdir().unwrap();
        let registry = Arc::new(Registry::open(dir.path().join("devices.json")).unwrap());
        let fake = Arc::new(Fake::default());
        let running =
            screentime::start(fake.clone(), registry.clone(), "127.0.0.1:0".parse().unwrap())
                .await
                .unwrap();
        let base = format!("http://127.0.0.1:{}", running.address.port());
        Loopback { _dir: dir, registry, fake, running, base, http: reqwest::Client::new() }
    }

    fn token(&self, scopes: Vec<Scope>, mcp: bool) -> String {
        self.registry.issue("Chrome extension", scopes, mcp).unwrap().0
    }

    fn post(&self, path: &str, token: Option<&str>) -> reqwest::RequestBuilder {
        let mut request = self.http.post(format!("{}{path}", self.base)).header("origin", ORIGIN);
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        request
    }
}

#[tokio::test]
async fn link_and_note_forward_their_command_and_arguments_and_answer_what_it_did() {
    let l = Loopback::start().await;
    let token = l.token(vec![Scope::Heartbeats, Scope::Clip], false);

    let link = json!({ "url": "https://example.com/a", "title": "A" });
    let response = l.post("/v1/extension/link", Some(&token)).json(&link).send().await.unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["access-control-allow-origin"], ORIGIN);
    assert_eq!(
        response.json::<Value>().await.unwrap(),
        json!({ "itemId": "item-1", "existed": false })
    );

    let note = json!({ "url": "https://example.com/a", "html": "<p>hi</p>" });
    let response = l.post("/v1/extension/note", Some(&token)).json(&note).send().await.unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.json::<Value>().await.unwrap()["noteId"], "note-1");

    let calls = l.fake.calls.lock().unwrap().clone();
    assert_eq!(calls, vec![("clip_link", link), ("clip_page", note)]);
    l.running.stop_and_wait().await;
}

#[tokio::test]
async fn a_browser_asks_for_a_page_to_read_and_brings_it_back_through_the_shell() {
    let l = Loopback::start().await;
    let token = l.token(vec![Scope::Heartbeats, Scope::Ask], false);
    let post = async |path: &str, body: &Value| {
        let response = l.post(path, Some(&token)).json(body).send().await.unwrap();
        assert_eq!(response.status(), 200, "{path}");
        assert_eq!(response.headers()["access-control-allow-origin"], ORIGIN);
        response.json::<Value>().await.unwrap()
    };
    assert_eq!(
        post("/v1/extension/wanted", &json!({})).await,
        json!({ "wanted": { "id": "p1", "url": "https://example.com/a" } })
    );
    let page = json!({ "id": "p1", "ok": false, "error": "The page didn\u{2019}t load." });
    assert_eq!(post("/v1/extension/page", &page).await, json!({ "taken": true }));
    let calls = l.fake.calls.lock().unwrap().clone();
    assert_eq!(calls, vec![("wanted_page", json!({})), ("answer_page", page)]);

    // Neither is for a token that only saves pages.
    let clip = l.token(vec![Scope::Clip], false);
    for path in ["/v1/extension/wanted", "/v1/extension/page"] {
        let response = l.post(path, Some(&clip)).json(&json!({})).send().await.unwrap();
        assert_eq!(response.status(), 403, "{path}");
    }
    l.running.stop_and_wait().await;
}

#[tokio::test]
async fn each_route_wants_its_own_scope_and_a_mcp_token_must_name_it() {
    let l = Loopback::start().await;
    let heartbeats = l.token(vec![Scope::Heartbeats], false);
    let clip = l.token(vec![Scope::Clip], false);
    let ask = l.token(vec![Scope::Ask], false);
    let mcp_everything = l.token(vec![Scope::All], true);
    let mcp_naming = l.token(vec![Scope::Clip, Scope::Ask], true);
    let paired = l.token(vec![Scope::All], false);
    let body = json!({ "url": "https://example.com", "prompt": "hi" });

    let routes = ["/v1/extension/link", "/v1/extension/note", "/v1/extension/ask"];
    // 401: no token, an unknown one.
    for route in routes {
        for token in [None, Some("not-a-token")] {
            let response = l.post(route, token).json(&body).send().await.unwrap();
            assert_eq!(response.status(), 401, "{route} {token:?}");
            assert_eq!(response.json::<Value>().await.unwrap()["code"], "unauthorized");
        }
    }
    // 403: a token without the scope.
    for (route, tokens) in [
        (routes[0], [&heartbeats, &ask, &mcp_everything]),
        (routes[1], [&heartbeats, &ask, &mcp_everything]),
        (routes[2], [&heartbeats, &clip, &mcp_everything]),
    ] {
        for token in tokens {
            let response = l.post(route, Some(token)).json(&body).send().await.unwrap();
            assert_eq!(response.status(), 403, "{route}");
            assert_eq!(response.json::<Value>().await.unwrap()["code"], "forbidden");
        }
    }
    assert!(l.fake.calls.lock().unwrap().is_empty() && l.fake.asks.lock().unwrap().is_empty());

    // And the ones that may.
    for (route, token) in [
        (routes[0], &clip),
        (routes[0], &mcp_naming),
        (routes[0], &paired),
        (routes[2], &ask),
        (routes[2], &mcp_naming),
        (routes[2], &paired),
    ] {
        let response = l.post(route, Some(token)).json(&body).send().await.unwrap();
        assert_eq!(response.status(), 200, "{route}");
    }
    l.running.stop_and_wait().await;
}

#[tokio::test]
async fn a_web_page_is_refused_and_an_extension_is_given_cors() {
    let l = Loopback::start().await;
    let token = l.token(vec![Scope::Heartbeats, Scope::Clip, Scope::Ask], false);
    let body = json!({ "url": "https://example.com" });
    for route in ["/v1/extension/link", "/v1/extension/note", "/v1/extension/ask"] {
        let response = l
            .http
            .post(format!("{}{route}", l.base))
            .header("origin", "https://evil.example")
            .header("authorization", format!("Bearer {token}"))
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 403, "{route}");
        assert!(response.headers().get("access-control-allow-origin").is_none());

        let preflight = l
            .http
            .request(reqwest::Method::OPTIONS, format!("{}{route}", l.base))
            .header("origin", ORIGIN)
            .header("access-control-request-method", "POST")
            .send()
            .await
            .unwrap();
        assert_eq!(preflight.status(), 204, "{route}");
        assert_eq!(preflight.headers()["access-control-allow-origin"], ORIGIN);
    }
    assert!(l.fake.calls.lock().unwrap().is_empty());
    l.running.stop_and_wait().await;
}

#[tokio::test]
async fn bodies_past_their_caps_are_too_large_and_are_not_read_without_a_token() {
    let l = Loopback::start().await;
    let token = l.token(vec![Scope::Heartbeats, Scope::Clip, Scope::Ask], false);
    let big = |n: usize| format!(r#"{{"url":"https://example.com","html":"{}"}}"#, "x".repeat(n));

    // Just over each cap.
    for (route, size) in [
        ("/v1/extension/link", 64 * 1024 + 1),
        ("/v1/extension/note", 8 * 1024 * 1024 + 1),
        ("/v1/extension/ask", 1024 * 1024 + 1),
    ] {
        let response = l.post(route, Some(&token)).body(big(size)).send().await.unwrap();
        assert_eq!(response.status(), 413, "{route}");
        assert_eq!(response.json::<Value>().await.unwrap()["code"], "too_large");
    }
    // Under the cap passes the size check: the note is as big as it may be.
    let response =
        l.post("/v1/extension/note", Some(&token)).body(big(1024 * 1024)).send().await.unwrap();
    assert_eq!(response.status(), 200);

    // Without a token the same body is turned away before it is read.
    let response = l.post("/v1/extension/note", None).body(big(9 * 1024 * 1024)).send().await;
    if let Ok(response) = response {
        assert_eq!(response.status(), 401);
    }
    l.running.stop_and_wait().await;
}

#[tokio::test]
async fn a_body_that_is_not_what_the_extension_sends_is_bad() {
    let l = Loopback::start().await;
    let token = l.token(vec![Scope::Clip, Scope::Ask], false);
    for (route, body) in [
        ("/v1/extension/link", "not json"),
        ("/v1/extension/link", "[1]"),
        ("/v1/extension/note", ""),
        ("/v1/extension/ask", r#"{"prompt":"  "}"#),
        ("/v1/extension/ask", r#"{"conversationId":"nope","prompt":"hi"}"#),
        ("/v1/extension/ask", r#"{"prompt":"hi","page":"x"}"#),
    ] {
        let response = l.post(route, Some(&token)).body(body).send().await.unwrap();
        assert_eq!(response.status(), 400, "{route} {body:?}");
        assert_eq!(response.json::<Value>().await.unwrap()["code"], "invalid");
    }
    assert!(l.fake.calls.lock().unwrap().is_empty() && l.fake.asks.lock().unwrap().is_empty());
    l.running.stop_and_wait().await;
}

async fn lines(response: reqwest::Response) -> Vec<Value> {
    response.text().await.unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

#[tokio::test]
async fn ask_streams_the_conversation_first_and_is_always_read_only() {
    let l = Loopback::start().await;
    let token = l.token(vec![Scope::Heartbeats, Scope::Ask], false);

    // No conversation given: one is made, and the turn is told its id.
    let page =
        json!({ "url": "https://example.com", "title": "T", "text": "body", "selection": "" });
    let response = l
        .post("/v1/extension/ask", Some(&token))
        .json(&json!({
            "prompt": "what is this?", "page": page, "readOnly": false,
            "attachments": [], "onScreen": { "x": 1 },
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["content-type"], "application/x-ndjson");
    assert_eq!(response.headers()["access-control-allow-origin"], ORIGIN);
    let got = lines(response).await;
    assert_eq!(got[0]["type"], "conversation");
    let made = got[0]["id"].as_str().unwrap().to_string();
    assert_eq!(got[1]["type"], "started");
    assert_eq!(got[2], json!({ "type": "delta", "text": "Hello" }));
    assert_eq!(got.len(), 3);

    let sent = l.fake.asks.lock().unwrap().pop().unwrap();
    assert_eq!(sent["conversationId"], made);
    assert_eq!(sent["readOnly"], true, "the body's `false` is not taken");
    assert_eq!(sent["prompt"], "what is this?");
    assert_eq!(sent["page"], page);
    assert!(sent.get("onScreen").is_none() && sent.get("attachments").is_none());

    // A given conversation is kept.
    let given = jatayu_core::ConversationId::new().to_string();
    let response = l
        .post("/v1/extension/ask", Some(&token))
        .json(&json!({ "conversationId": given, "prompt": "and?" }))
        .send()
        .await
        .unwrap();
    let got = lines(response).await;
    assert_eq!(got[0], json!({ "type": "conversation", "id": given }));
    let sent = l.fake.asks.lock().unwrap().pop().unwrap();
    assert_eq!(sent["conversationId"], given);
    assert!(sent.get("page").is_none());
    l.running.stop_and_wait().await;
}

#[tokio::test]
async fn ask_failing_before_it_speaks_is_a_status_and_after_it_is_a_last_line() {
    let l = Loopback::start().await;
    let token = l.token(vec![Scope::Ask], false);

    *l.fake.refuse_ask.lock().unwrap() = Some(CommandError::new("locked", "locked"));
    let response = l
        .post("/v1/extension/ask", Some(&token))
        .json(&json!({ "prompt": "hi" }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 409);
    assert_eq!(response.json::<Value>().await.unwrap()["code"], "locked");

    *l.fake.fail_ask_late.lock().unwrap() = Some("the model went away".into());
    let response = l
        .post("/v1/extension/ask", Some(&token))
        .json(&json!({ "prompt": "hi" }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let got = lines(response).await;
    assert_eq!(got.last().unwrap(), &json!({ "type": "failed", "message": "the model went away" }));
    l.running.stop_and_wait().await;
}

#[tokio::test]
async fn hello_says_what_the_token_can_do() {
    let l = Loopback::start().await;
    let cases = [
        (vec![Scope::Heartbeats], false, json!(["heartbeats"])),
        (vec![Scope::Heartbeats, Scope::Clip], false, json!(["heartbeats", "clip"])),
        (vec![Scope::Heartbeats, Scope::Ask], false, json!(["heartbeats", "ask", "act", "read"])),
        (vec![Scope::All], false, json!(["heartbeats", "clip", "ask", "act", "read"])),
        // Held by `All` is not named: an MCP token gets only what it names.
        (vec![Scope::All], true, json!(null)),
        (vec![Scope::Heartbeats, Scope::Clip], true, json!(["heartbeats", "clip"])),
    ];
    for (scopes, mcp, expected) in cases {
        let token = l.token(scopes.clone(), mcp);
        let response = l
            .http
            .get(format!("{}/v1/screentime/hello", l.base))
            .header("authorization", format!("Bearer {token}"))
            .send()
            .await
            .unwrap();
        if expected.is_null() {
            assert_eq!(response.status(), 403, "{scopes:?}");
            continue;
        }
        assert_eq!(response.status(), 200, "{scopes:?}");
        let hello: Value = response.json().await.unwrap();
        assert_eq!(hello["can"], expected, "{scopes:?}");
        assert_eq!(hello["limits"], json!([]));
    }
    l.running.stop_and_wait().await;
}

// ---- a turn lent the panel's tab ---------------------------------------------

/// The ask route's answer, read a line at a time while the turn runs.
struct Reading {
    response: reqwest::Response,
    buffered: Vec<u8>,
}

impl Reading {
    async fn line(&mut self) -> Option<Value> {
        loop {
            if let Some(end) = self.buffered.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = self.buffered.drain(..=end).collect();
                return Some(serde_json::from_slice(&line).unwrap());
            }
            let chunk = tokio::time::timeout(Duration::from_secs(10), self.response.chunk())
                .await
                .expect("a line in time")
                .unwrap()?;
            self.buffered.extend_from_slice(&chunk);
        }
    }
}

/// Ask with `act`, and take hold of the running turn and its stream, read up
/// to what the turn has said so far.
async fn lend(l: &Loopback, token: &str) -> (Reading, Arc<dyn Tab>, oneshot::Sender<()>) {
    let (hand, handed) = oneshot::channel();
    *l.fake.hand.lock().unwrap() = Some(hand);
    let response = l
        .post("/v1/extension/ask", Some(token))
        .json(&json!({ "prompt": "press it", "act": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let mut reading = Reading { response, buffered: Vec::new() };
    for expected in ["conversation", "started", "delta"] {
        assert_eq!(reading.line().await.unwrap()["type"], expected);
    }
    let Handed { tab, end } = handed.await.unwrap();
    (reading, tab.expect("a tab"), end)
}

async fn result(l: &Loopback, token: Option<&str>, body: &Value) -> (u16, Value) {
    let response = l.post("/v1/extension/result", token).json(body).send().await.unwrap();
    (response.status().as_u16(), response.json().await.unwrap())
}

fn click() -> TabCall {
    TabCall {
        tool: jatayu_service::tab::CLICK,
        arguments: json!({ "element": "e12" }),
        private: false,
    }
}

#[tokio::test]
async fn only_act_true_lends_the_turn_a_tab() {
    let l = Loopback::start().await;
    let token = l.token(vec![Scope::Ask], false);
    let cases = [
        (json!({ "prompt": "hi" }), false),
        (json!({ "prompt": "hi", "act": false }), false),
        (json!({ "prompt": "hi", "act": "true" }), false),
        (json!({ "prompt": "hi", "act": 1 }), false),
        (json!({ "prompt": "hi", "act": null }), false),
        (json!({ "prompt": "hi", "act": true }), true),
    ];
    for (body, lent) in cases {
        let response = l.post("/v1/extension/ask", Some(&token)).json(&body).send().await.unwrap();
        lines(response).await;
        assert_eq!(l.fake.lent.lock().unwrap().pop(), Some(lent), "{body}");
        let sent = l.fake.asks.lock().unwrap().pop().unwrap();
        assert_eq!(sent["readOnly"], true);
        assert!(sent.get("act").is_none());
    }
    l.running.stop_and_wait().await;
}

#[tokio::test]
async fn a_call_goes_down_the_stream_and_its_answer_comes_back_once() {
    let l = Loopback::start().await;
    let token = l.token(vec![Scope::Ask], false);
    let other = l.token(vec![Scope::Ask], false);
    let (mut reading, tab, end) = lend(&l, &token).await;

    let asked = tokio::spawn(tab.run(click()));
    let line = reading.line().await.unwrap();
    let id = line["callId"].as_str().unwrap().to_string();
    assert!(id.len() >= 32, "{id}");
    assert_eq!(
        line,
        json!({
            "type": "tab", "callId": id, "tool": "tab_click",
            "arguments": { "element": "e12" },
        })
    );
    let answer = json!({ "callId": id, "ok": true, "result": { "done": "Clicked “Next”." } });

    // Not by nobody, not by a token that may not ask, not by another
    // connection -- and not by a body that is wrong.
    let clip = l.token(vec![Scope::Clip], false);
    assert_eq!(result(&l, None, &answer).await.0, 401);
    assert_eq!(result(&l, Some(&clip), &answer).await.0, 403);
    assert_eq!(result(&l, Some(&other), &answer).await, (200, json!({ "taken": false })));
    for wrong in [
        json!([1]),
        json!({ "ok": true, "result": {} }),
        json!({ "callId": id }),
        json!({ "callId": id, "ok": "true", "result": {} }),
        json!({ "callId": id, "ok": true }),
        json!({ "callId": id, "ok": true, "result": "done" }),
        json!({ "callId": id, "ok": false }),
    ] {
        let (status, refusal) = result(&l, Some(&token), &wrong).await;
        assert_eq!((status, &refusal["code"]), (400, &json!("invalid")), "{wrong}");
    }
    let big = json!({ "callId": id, "ok": false, "error": "x".repeat(1024 * 1024) });
    assert_eq!(result(&l, Some(&token), &big).await.0, 413);
    assert!(!asked.is_finished(), "still waiting");

    assert_eq!(result(&l, Some(&token), &answer).await, (200, json!({ "taken": true })));
    assert_eq!(asked.await.unwrap(), Ok(json!({ "done": "Clicked “Next”." })));
    assert_eq!(result(&l, Some(&token), &answer).await, (200, json!({ "taken": false })));

    // What was not done comes back as why, cut to a length.
    let asked = tokio::spawn(tab.run(click()));
    let line = reading.line().await.unwrap();
    assert_ne!(line["callId"], json!(id), "a new id each time");
    let no = json!({ "callId": line["callId"], "ok": false, "error": "é".repeat(900) });
    assert_eq!(result(&l, Some(&token), &no).await, (200, json!({ "taken": true })));
    assert_eq!(asked.await.unwrap(), Err("é".repeat(600)));

    // The turn ends, and so does the stream, though the tab is still held.
    end.send(()).unwrap();
    assert_eq!(reading.line().await, None);
    l.running.stop_and_wait().await;
}

#[tokio::test]
async fn closing_the_stream_is_noticed_and_ends_what_was_waiting() {
    let l = Loopback::start().await;
    let token = l.token(vec![Scope::Ask], false);
    let (mut reading, tab, _end) = lend(&l, &token).await;
    let asked = tokio::spawn(tab.run(click()));
    let line = reading.line().await.unwrap();

    let gone = tokio::spawn(tab.gone());
    assert!(!gone.is_finished());
    drop(reading);
    tokio::time::timeout(Duration::from_secs(10), gone).await.expect("noticed").unwrap();
    let why = asked.await.unwrap().unwrap_err();
    assert!(why.contains("drawer was closed"), "{why}");

    let late = json!({ "callId": line["callId"], "ok": true, "result": {} });
    assert_eq!(result(&l, Some(&token), &late).await, (200, json!({ "taken": false })));
    l.running.stop_and_wait().await;
}

// ---- the sharing server --------------------------------------------------------

struct Sharing {
    _dir: tempfile::TempDir,
    _config_dir: tempfile::TempDir,
    running: jatayu_server::Running,
    service: Arc<Service>,
    base: String,
    http: reqwest::Client,
}

impl Sharing {
    async fn start() -> Sharing {
        jatayu_server::install_crypto_provider();
        let dir = tempfile::tempdir().unwrap();
        let config_dir = tempfile::tempdir().unwrap();
        let vault = jatayu_vault::create(
            dir.path(),
            jatayu_core::VaultConfig {
                name: "Test".into(),
                backend: "sqlite".into(),
                settings: Default::default(),
                password: None,
                kdf: jatayu_core::crypto::KdfParams::insecure_fast(),
                auto_lock_seconds: 900,
                forget_key_seconds: 0,
            },
        )
        .unwrap();
        vault.save_journal(&jatayu_core::Journal::new("Journal")).unwrap();
        let service = Arc::new(Service::new());
        service.set(vault);
        let config = jatayu_server::Config {
            listen: "127.0.0.1:0".parse().unwrap(),
            enabled: true,
            allow_remote_unlock: true,
            no_tls: false,
        };
        let parts = jatayu_server::prepare(config_dir.path(), &config).unwrap();
        service.set_events(parts.broadcaster.clone());
        let cert_pem = parts.identity.as_ref().unwrap().cert_pem.clone();
        let running =
            jatayu_server::start(service.clone(), parts, &config, "Test".into()).await.unwrap();
        let http = jatayu_server::client::pinned_client(&cert_pem).unwrap();
        let base = format!("https://localhost:{}", running.address.port());
        Sharing { _dir: dir, _config_dir: config_dir, running, service, base, http }
    }

    fn token(&self, scopes: Vec<Scope>, mcp: bool) -> String {
        self.running.server.registry.issue("Phone", scopes, mcp).unwrap().0
    }

    async fn post(&self, path: &str, token: Option<&str>, body: Value) -> (u16, Value) {
        let mut request = self.http.post(format!("{}{path}", self.base));
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        let response = request.json(&body).send().await.unwrap();
        (response.status().as_u16(), response.json().await.unwrap_or(Value::Null))
    }
}

#[tokio::test]
async fn the_sharing_server_has_the_same_routes_under_the_same_scopes() {
    let s = Sharing::start().await;
    let body = json!({ "url": "https://example.com", "prompt": "hi" });
    let heartbeats = s.token(vec![Scope::Heartbeats], false);
    let mcp_everything = s.token(vec![Scope::All], true);

    for route in [
        "/v1/extension/link",
        "/v1/extension/note",
        "/v1/extension/ask",
        "/v1/extension/result",
        "/v1/extension/wanted",
        "/v1/extension/page",
    ] {
        let (status, answer) = s.post(route, None, body.clone()).await;
        assert_eq!(status, 401, "{route}: {answer}");
        for token in [&heartbeats, &mcp_everything] {
            let (status, answer) = s.post(route, Some(token), body.clone()).await;
            assert_eq!(status, 403, "{route}: {answer}");
            assert_eq!(answer["code"], "forbidden");
        }
    }

    // A token with the scope is past the door: whatever the vault says to
    // this body, it is not a refusal of the token. Ask's own scope does not
    // buy a clip, and the other way round.
    let clip = s.token(vec![Scope::Clip], false);
    let ask = s.token(vec![Scope::Ask], false);
    for route in ["/v1/extension/link", "/v1/extension/note"] {
        let (status, answer) = s.post(route, Some(&clip), body.clone()).await;
        assert!(status != 401 && status != 403, "{route}: {status} {answer}");
        let (status, _) = s.post(route, Some(&ask), body.clone()).await;
        assert_eq!(status, 403, "{route}");
    }
    let (status, _) = s.post("/v1/extension/ask", Some(&clip), body.clone()).await;
    assert_eq!(status, 403);
    let (status, answer) = s.post("/v1/extension/ask", Some(&ask), json!({ "prompt": "  " })).await;
    assert_eq!(status, 400, "{answer}");

    // The result route is past the door for the same token, and takes
    // nothing no turn is waiting for.
    let (status, _) = s.post("/v1/extension/result", Some(&clip), body.clone()).await;
    assert_eq!(status, 403);
    let stale = json!({ "callId": "nobody", "ok": true, "result": {} });
    let (status, answer) = s.post("/v1/extension/result", Some(&ask), stale).await;
    assert_eq!((status, answer), (200, json!({ "taken": false })));

    // Hello says so.
    let both = s.token(vec![Scope::Heartbeats, Scope::Clip, Scope::Ask], false);
    let response = s
        .http
        .get(format!("{}/v1/screentime/hello", s.base))
        .header("authorization", format!("Bearer {both}"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let hello: Value = response.json().await.unwrap();
    assert_eq!(hello["can"], json!(["heartbeats", "clip", "ask", "act", "read"]));
    assert_eq!(hello["limits"], json!([]));
    let response = s
        .http
        .get(format!("{}/v1/screentime/hello", s.base))
        .header("authorization", format!("Bearer {heartbeats}"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.json::<Value>().await.unwrap()["can"], json!(["heartbeats"]));
}

/// The whole way round, against a real vault: a page the assistant wants goes
/// to the browser that asked, and only that browser's answer is taken.
#[tokio::test]
async fn a_page_the_assistant_wants_goes_out_and_comes_back_on_the_sharing_server() {
    let s = Sharing::start().await;
    let mine = s.token(vec![Scope::Ask], false);
    let other = s.token(vec![Scope::Ask], false);
    let own = s.service.own_browser().clone();
    let wanting = tokio::spawn(async move { own.read("https://example.com/a").await });

    let (status, asked) = s.post("/v1/extension/wanted", Some(&mine), json!({})).await;
    assert_eq!((status, &asked["wanted"]["url"]), (200, &json!("https://example.com/a")));
    assert!(s.service.own_browser().connected());
    let page = json!({
        "id": asked["wanted"]["id"],
        "ok": true,
        "page": { "url": "https://example.com/a", "title": "A", "page": "# A\nWords.", "truncated": false },
    });
    let (status, answer) = s.post("/v1/extension/page", Some(&other), page.clone()).await;
    assert_eq!((status, answer), (200, json!({ "taken": false })));
    let (status, answer) = s.post("/v1/extension/page", Some(&mine), page).await;
    assert_eq!((status, answer), (200, json!({ "taken": true })));
    assert_eq!(wanting.await.unwrap().unwrap().text, "# A\nWords.");

    // What is not an answer is refused as one.
    let (status, _) = s.post("/v1/extension/page", Some(&mine), json!({ "id": "x" })).await;
    assert_eq!(status, 400);
}
