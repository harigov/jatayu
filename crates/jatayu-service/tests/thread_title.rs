//! A conversation's title: written by the small model once its first answer is
//! in, against a fake model on loopback, and changed by hand.

#[allow(dead_code)]
mod support;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use jatayu_core::llm::{LLMConfig, LLMModelConfig, ModelSettings};
use jatayu_service::ctx::Ctx;
use jatayu_service::{Service, agent::Sink};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// A model that says "Sure." to a conversation, and submits `title` when asked
/// for one. Every request for a title is kept.
async fn fake_model(title: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked: Arc<Mutex<Vec<String>>> = Arc::default();
    let kept = asked.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let kept = kept.clone();
            tokio::spawn(async move {
                let request = read(&mut socket).await;
                let (kind, body) = if request["stream"] == json!(true) {
                    let chunk = |delta: Value, finish: Value| {
                        json!({
                            "id": "t", "object": "chat.completion.chunk", "created": 0,
                            "model": "scripted",
                            "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }],
                        })
                    };
                    let said =
                        chunk(json!({ "role": "assistant", "content": "Sure." }), json!(null));
                    let done = chunk(json!({}), json!("stop"));
                    (
                        "text/event-stream",
                        format!("data: {said}\n\ndata: {done}\n\ndata: [DONE]\n\n"),
                    )
                } else {
                    // Not the one that follows, with what `submit` said.
                    let messages = request["messages"].as_array().cloned().unwrap_or_default();
                    if !messages.iter().any(|m| m["role"] == json!("tool")) {
                        kept.lock().unwrap().push(request["messages"].to_string());
                    }
                    let arguments = json!({ "text": title }).to_string();
                    let answer = json!({
                        "id": "t", "object": "chat.completion", "created": 0, "model": "scripted",
                        "choices": [{
                            "index": 0,
                            "message": {
                                "role": "assistant", "content": null,
                                "tool_calls": [{
                                    "id": "call_1", "type": "function",
                                    "function": { "name": "submit", "arguments": arguments },
                                }],
                            },
                            "finish_reason": "tool_calls",
                        }],
                        "usage": { "prompt_tokens": 0, "completion_tokens": 0, "total_tokens": 0 },
                    });
                    ("application/json", answer.to_string())
                };
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = socket.write_all(head.as_bytes()).await;
                let _ = socket.write_all(body.as_bytes()).await;
            });
        }
    });
    (format!("http://127.0.0.1:{port}/v1"), asked)
}

/// A request's body, once all of it is in.
async fn read(socket: &mut tokio::net::TcpStream) -> Value {
    let mut raw = Vec::new();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        let n = socket.read(&mut chunk).await.unwrap_or(0);
        raw.extend_from_slice(&chunk[..n]);
        let body = raw.windows(4).position(|w| w == b"\r\n\r\n").map(|at| &raw[at + 4..]);
        if let Some(value) = body.and_then(|body| serde_json::from_slice(body).ok()) {
            return value;
        }
        if n == 0 {
            return Value::Null;
        }
    }
}

fn service(endpoint: &str) -> (Arc<Service>, tempfile::TempDir) {
    let (svc, dir) = support::vault::service(None);
    let vault = svc.get().unwrap();
    let settings = jatayu_core::AgentSettings { enabled: true, ..Default::default() };
    vault.save_agent_settings(&settings).unwrap();
    let mut models = ModelSettings::default();
    models.medium.connection.base_url = Some(endpoint.to_string());
    models.medium.model.model = "scripted".into();
    models.small = Some(LLMConfig {
        connection: models.medium.connection.clone(),
        model: LLMModelConfig { model: "scripted".into(), ..LLMModelConfig::quick() },
    });
    vault.save_model_settings(&models).unwrap();
    (svc, dir)
}

async fn say(svc: &Arc<Service>, id: &str, text: &str) {
    let sink: Sink = Arc::new(|_| {});
    let args = json!({ "conversationId": id, "prompt": text });
    svc.send_message(Ctx::local(), args, sink).await.unwrap();
}

async fn title(svc: &Arc<Service>, id: &str) -> String {
    let threads = svc.call(Ctx::local(), "list_conversations", json!({})).await.unwrap();
    let thread = threads.as_array().unwrap().iter().find(|t| t["id"] == json!(id));
    thread.unwrap()["title"].as_str().unwrap().to_string()
}

async fn until_titled(svc: &Arc<Service>, id: &str, wanted: &str) {
    for _ in 0..100 {
        if title(svc, id).await == wanted {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("still called {:?}", title(svc, id).await);
}

async fn new_thread(svc: &Arc<Service>) -> String {
    let thread = svc.call(Ctx::local(), "new_conversation", json!({})).await.unwrap();
    thread["id"].as_str().unwrap().to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_conversation_is_named_and_a_name_given_by_hand_is_kept() {
    let (endpoint, asked) = fake_model("\"Slow Postgres query.\"").await;
    let (svc, _dir) = service(&endpoint);
    let id = new_thread(&svc).await;

    say(&svc, &id, "why is my postgres query so slow when I join two tables").await;
    until_titled(&svc, &id, "Slow Postgres query").await;
    assert!(asked.lock().unwrap()[0].contains("join two tables"));

    let args = json!({ "id": id, "title": "  Database\nwork " });
    let renamed = svc.call(Ctx::local(), "rename_conversation", args).await.unwrap();
    assert_eq!(renamed["title"], json!("Database work"));
    say(&svc, &id, "and with an index?").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(title(&svc, &id).await, "Database work");
    let asked = asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 1, "a thread with a name is not asked about: {asked:#?}");

    let empty = json!({ "id": id, "title": " " });
    assert!(svc.call(Ctx::local(), "rename_conversation", empty).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn switched_off_a_conversation_keeps_the_name_it_began_with() {
    let (endpoint, asked) = fake_model("Something else").await;
    let (svc, _dir) = service(&endpoint);
    let vault = svc.get().unwrap();
    let mut settings = vault.agent_settings().unwrap();
    settings.quick_asks.set(jatayu_core::quick::ASSISTANT_TITLE.name, false);
    vault.save_agent_settings(&settings).unwrap();
    let id = new_thread(&svc).await;
    say(&svc, &id, "good morning").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(title(&svc, &id).await, "good morning");
    assert!(asked.lock().unwrap().is_empty());
}
