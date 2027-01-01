//! Several tools asked for in one step, end to end against a fake model:
//! lookups run at the same time, and a change keeps its place among them. See
//! `jatayu_service::agent::lanes`.
//!
//! The model is `tests/page_ask.rs`'s, answering a step with any number of
//! calls, and it is also the one `summarize_thread` asks, slowly: a lookup that
//! takes as long as a search does.

#[allow(dead_code)]
mod support;

use jatayu_core::ConversationId;
use jatayu_core::account::{Account, MailAi, Provider};
use jatayu_core::id::{MailMessageId, PackId, ThreadId};
use jatayu_core::llm::{LLMConfig, LLMModelConfig, ModelSettings};
use jatayu_core::mail::{
    Address, Body, CategorySource, Mailbox, MailboxRole, Message, MessageFlags,
};
use jatayu_core::packstore::PackRef;
use jatayu_core::store::mail::IngestMessage;
use jatayu_service::Service;
use jatayu_service::agent::{Reach, Turn, run_turn};
use jiff::Timestamp;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long a summary takes to write.
const SUMMARY_TAKES: Duration = Duration::from_millis(400);

/// A model on loopback. A turn's first step is answered with `calls`, all at
/// once, and its next with a sentence; a summary is written in
/// [`SUMMARY_TAKES`].
struct FakeModel {
    endpoint: String,
    calls: Calls,
    /// What each of the turn's own steps was sent.
    steps: Arc<Mutex<Vec<Value>>>,
    /// The most summaries being written at one time.
    most_at_once: Arc<AtomicUsize>,
    _shutdown: tokio::sync::watch::Sender<bool>,
}

/// What a turn's first step is answered with.
type Calls = Arc<Mutex<Vec<(&'static str, Value)>>>;

async fn fake_model(calls: Vec<(&'static str, Value)>) -> FakeModel {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (shutdown, mut stopped) = tokio::sync::watch::channel(false);
    let steps: Arc<Mutex<Vec<Value>>> = Arc::default();
    let most_at_once: Arc<AtomicUsize> = Arc::default();
    let calls: Calls = Arc::new(Mutex::new(calls));
    tokio::spawn({
        let (steps, most_at_once) = (steps.clone(), most_at_once.clone());
        let calls = calls.clone();
        let writing: Arc<AtomicUsize> = Arc::default();
        async move {
            loop {
                let accepted = tokio::select! {
                    accepted = listener.accept() => accepted,
                    _ = stopped.changed() => break,
                };
                let Ok((mut socket, _)) = accepted else { break };
                let (steps, most_at_once) = (steps.clone(), most_at_once.clone());
                let (calls, writing) = (calls.clone(), writing.clone());
                tokio::spawn(async move {
                    use tokio::io::AsyncWriteExt;
                    let request = read_request(&mut socket).await;
                    let (kind, body) = if request["stream"] == true {
                        let first = {
                            let mut steps = steps.lock().unwrap();
                            steps.push(request);
                            steps.len() == 1
                        };
                        let calls = if first { calls.lock().unwrap().clone() } else { Vec::new() };
                        ("text/event-stream", streamed(&calls))
                    } else {
                        let now = writing.fetch_add(1, Ordering::SeqCst) + 1;
                        most_at_once.fetch_max(now, Ordering::SeqCst);
                        tokio::time::sleep(SUMMARY_TAKES).await;
                        writing.fetch_sub(1, Ordering::SeqCst);
                        ("application/json", summary())
                    };
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(response.as_bytes()).await;
                    let _ = socket.flush().await;
                });
            }
        }
    });
    FakeModel {
        endpoint: format!("http://127.0.0.1:{port}/v1"),
        calls,
        steps,
        most_at_once,
        _shutdown: shutdown,
    }
}

async fn read_request(socket: &mut tokio::net::TcpStream) -> Value {
    use tokio::io::AsyncReadExt;
    let mut raw: Vec<u8> = Vec::new();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        let n = socket.read(&mut chunk).await.unwrap_or(0);
        raw.extend_from_slice(&chunk[..n]);
        let Some(at) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
            if n == 0 {
                return Value::Null;
            }
            continue;
        };
        let head = String::from_utf8_lossy(&raw[..at]).to_ascii_lowercase();
        let wanted = head
            .lines()
            .find_map(|line| line.strip_prefix("content-length:")?.trim().parse::<usize>().ok())
            .unwrap_or(0);
        if n == 0 || raw.len() >= at + 4 + wanted {
            return serde_json::from_slice(&raw[at + 4..]).unwrap_or(Value::Null);
        }
    }
}

/// A step: `calls`, or a sentence when there are none.
fn streamed(calls: &[(&'static str, Value)]) -> String {
    let calling: Vec<Value> = calls
        .iter()
        .enumerate()
        .map(|(i, (tool, arguments))| {
            json!({
                "index": i,
                "id": format!("call_{i}"),
                "type": "function",
                "function": { "name": tool, "arguments": arguments.to_string() },
            })
        })
        .collect();
    let (delta, finish) = if calling.is_empty() {
        (json!({ "role": "assistant", "content": "That is all of it." }), "stop")
    } else {
        (json!({ "role": "assistant", "tool_calls": calling }), "tool_calls")
    };
    let chunk = |delta: Value, finish: Option<&str>| {
        let chunk = json!({
            "id": "chatcmpl-test",
            "object": "chat.completion.chunk",
            "created": 0,
            "model": "scripted",
            "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }],
        });
        format!("data: {chunk}\n\n")
    };
    format!("{}{}data: [DONE]\n\n", chunk(delta, None), chunk(json!({}), Some(finish)))
}

fn summary() -> String {
    json!({
        "id": "chatcmpl-test",
        "object": "chat.completion",
        "created": 0,
        "model": "scripted",
        "choices": [{
            "index": 0,
            "message": {
                "role": "assistant",
                "content": null,
                "tool_calls": [{
                    "id": "call_1",
                    "type": "function",
                    "function": {
                        "name": "submit",
                        "arguments": json!({ "summary": "They ask about dinner." }).to_string(),
                    },
                }],
            },
            "finish_reason": "tool_calls",
        }],
        "usage": { "prompt_tokens": 0, "completion_tokens": 0, "total_tokens": 0 },
    })
    .to_string()
}

/// A vault whose assistant asks the model at `endpoint`, for everything.
fn service() -> (Arc<Service>, tempfile::TempDir) {
    support::vault::service(None)
}

fn point_at(svc: &Arc<Service>, endpoint: &str) {
    let vault = svc.get().unwrap();
    let settings = jatayu_core::AgentSettings {
        enabled: true,
        timezone: Some("UTC".into()),
        ..Default::default()
    };
    vault.save_agent_settings(&settings).unwrap();
    let mut models = ModelSettings::default();
    models.medium.connection.base_url = Some(endpoint.to_string());
    models.medium.model.model = "scripted".into();
    models.small = Some(LLMConfig {
        connection: models.medium.connection.clone(),
        model: LLMModelConfig {
            model: "scripted".into(),
            temperature: Some(0.0),
            max_tokens: Some(512),
            reasoning_effort: None,
        },
    });
    vault.save_model_settings(&models).unwrap();
}

/// `count` conversations by mail, each of one message.
fn mail(svc: &Arc<Service>, count: u32) -> Vec<ThreadId> {
    let vault = svc.get().unwrap();
    let mut account = Account::new(Provider::Custom, "me@example.com");
    account.services.mail = true;
    account.mail_ai =
        MailAi { categorize: false, summaries: true, auto_draft: false, writing: false };
    account.assistant_provider_acknowledged =
        Some(vault.model_settings().unwrap().acknowledgement_name());
    vault.save_account(&account).unwrap();
    let mailbox = Mailbox::new(account.id, "Inbox", MailboxRole::Inbox);
    vault.save_mailbox(&mailbox).unwrap();
    (1..=count)
        .map(|uid| {
            let text = format!("Are you free on day {uid} for dinner?");
            let message = Message {
                id: MailMessageId::new(),
                account_id: account.id,
                thread_id: ThreadId::new(),
                message_id_header: format!("<{uid}@example.com>"),
                date: Timestamp::now(),
                from: Address::bare("friend@example.com"),
                to: vec![Address::bare("me@example.com")],
                cc: Vec::new(),
                bcc: Vec::new(),
                reply_to: Vec::new(),
                subject: format!("Dinner {uid}?"),
                snippet: text.clone(),
                flags: MessageFlags::default(),
                labels: Vec::new(),
                has_attachments: false,
                size: 128,
                category: None,
                category_source: CategorySource::Rules,
                invite: None,
                pack: PackRef {
                    account: account.id.to_string(),
                    pack: PackId::new(),
                    offset: 0,
                    len: 1,
                },
                gmail: None,
                unsubscribe: None,
                authenticated: None,
            };
            let ingest = IngestMessage { message: message.clone(), mailbox: mailbox.id, uid };
            vault.ingest_mail(account.id, vec![ingest]).unwrap();
            vault
                .save_body(&Body {
                    message_id: message.id,
                    html_sanitised: format!("<p>{text}</p>"),
                    text,
                    quoted_ranges: Vec::new(),
                    signature_range: None,
                    parts: Vec::new(),
                    remote_images: Vec::new(),
                })
                .unwrap();
            message.thread_id
        })
        .collect()
}

async fn ask(svc: &Arc<Service>, prompt: &str) {
    let turn = Turn {
        caller_withheld: Vec::new(),
        spoken_confidence: None,
        service: svc.clone(),
        vault: svc.get().unwrap(),
        pending: svc.pending(),
        conversation: ConversationId::new(),
        prompt: prompt.into(),
        pictures: Vec::new(),
        files: Vec::new(),
        on_screen: None,
        page: None,
        channel: Arc::new(|_| {}),
        unattended: None,
        drafting: None,
        spoken: false,
        voice_approves: false,
        woken: false,
        reach: Reach::default(),
        job: None,
        follow_up: None,
        about_job: None,
        max_steps: None,
        tier: None,
        read_only: false,
        effort: None,
    };
    run_turn(turn).await.unwrap();
}

/// What each call of the first step answered, in the order the model reads
/// them.
fn answers(model: &FakeModel) -> Vec<(String, String)> {
    let steps = model.steps.lock().unwrap();
    let messages = steps[1]["messages"].as_array().unwrap();
    messages
        .iter()
        .filter(|m| m["role"] == "tool")
        .map(|m| (m["tool_call_id"].as_str().unwrap().to_string(), m["content"].to_string()))
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn lookups_asked_for_together_run_at_the_same_time() {
    let (svc, _dir) = service();
    let model = fake_model(Vec::new()).await;
    point_at(&svc, &model.endpoint);
    *model.calls.lock().unwrap() = mail(&svc, 3)
        .iter()
        .map(|id| ("summarize_thread", json!({ "thread_id": id.to_string() })))
        .collect();

    ask(&svc, "What do my three latest emails say?").await;

    let answers = answers(&model);
    assert!(answers.iter().all(|(_, said)| said.contains("dinner")), "{answers:?}");
    let order: Vec<_> = answers.iter().map(|(call, _)| call.as_str()).collect();
    assert_eq!(order, ["call_0", "call_1", "call_2"], "in the order they were asked for");
    assert_eq!(model.most_at_once.load(Ordering::SeqCst), 3, "all three at once");
}

/// A change among lookups is still one at a time, in the order written: what
/// is before it does not see it, and what is after it does.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_change_keeps_its_place_among_the_lookups() {
    let (svc, _dir) = service();
    let model = fake_model(vec![
        ("list_tasks", json!({})),
        ("create_task", json!({ "title": "Buy marigolds" })),
        ("list_tasks", json!({})),
    ])
    .await;
    point_at(&svc, &model.endpoint);

    ask(&svc, "Add buy marigolds, and tell me my tasks before and after.").await;

    let answers = answers(&model);
    let seen: Vec<bool> = answers.iter().map(|(_, said)| said.contains("marigolds")).collect();
    assert_eq!(seen, [false, true, true], "{answers:?}");
}
