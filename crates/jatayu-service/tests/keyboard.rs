//! A phone keyboard's narrow token and read-only agentic writing: the token
//! reaches the writing commands and dictation and nothing else, and an
//! `ask_assistant` from it is a turn that only reads -- whatever the instruction
//! or a hostile field around the cursor says.

use jatayu_assistant::tools::{self, Effect};
use jatayu_service::Service;
use jatayu_service::agent::Sink;
use jatayu_service::ctx::{Caller, Ctx, Scope};
use serde_json::json;
use std::sync::{Arc, Mutex};

fn service(endpoint: &str) -> (Arc<Service>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let config = jatayu_core::VaultConfig {
        name: "Test".into(),
        backend: "sqlite".into(),
        settings: Default::default(),
        password: None,
        kdf: Default::default(),
        auto_lock_seconds: 900,
        forget_key_seconds: 0,
    };
    let vault = jatayu_vault::create(dir.path(), config).unwrap();
    let settings = jatayu_core::AgentSettings {
        enabled: true,
        timezone: Some("UTC".into()),
        ..Default::default()
    };
    vault.save_agent_settings(&settings).unwrap();
    let mut models = jatayu_core::llm::ModelSettings::default();
    models.medium.connection.base_url = Some(endpoint.to_string());
    models.medium.model.model = "scripted".into();
    vault.save_model_settings(&models).unwrap();

    let svc = Arc::new(Service::new());
    svc.set(vault);
    (svc, dir)
}

#[derive(Clone)]
struct Script {
    calls: Vec<(String, String)>,
    then: String,
}

fn calls(calls: &[(&str, &str)], then: &str) -> Script {
    Script {
        calls: calls.iter().map(|(t, a)| (t.to_string(), a.to_string())).collect(),
        then: then.to_string(),
    }
}

struct FakeModel {
    endpoint: String,
    requests: Arc<Mutex<Vec<serde_json::Value>>>,
    _shutdown: tokio::sync::watch::Sender<bool>,
}

async fn fake_model(script: Script) -> FakeModel {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, mut rx) = tokio::sync::watch::channel(false);
    let requests: Arc<Mutex<Vec<serde_json::Value>>> = Arc::default();

    tokio::spawn({
        let requests = requests.clone();
        async move {
            let mut asked = 0usize;
            loop {
                let accepted = tokio::select! {
                    r = listener.accept() => r,
                    _ = rx.changed() => break,
                };
                let Ok((mut socket, _)) = accepted else { break };
                let script = script.clone();
                let requests = requests.clone();
                asked += 1;
                let turn = asked;
                tokio::spawn(async move {
                    use tokio::io::{AsyncReadExt, AsyncWriteExt};
                    let mut buf: Vec<u8> = Vec::new();
                    let mut chunk = vec![0u8; 64 * 1024];
                    loop {
                        let n = socket.read(&mut chunk).await.unwrap_or(0);
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&chunk[..n]);
                        if let Some(body_at) = find_body(&buf)
                            && buf.len() - body_at >= content_length(&buf[..body_at])
                        {
                            break;
                        }
                    }
                    if let Some(body_at) = find_body(&buf)
                        && let Ok(json) =
                            serde_json::from_slice::<serde_json::Value>(&buf[body_at..])
                    {
                        requests.lock().unwrap().push(json);
                    }
                    let body = match script.calls.get(turn - 1) {
                        Some((tool, arguments)) => reply("", Some((tool, arguments))),
                        None => reply(&script.then, None),
                    };
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(response.as_bytes()).await;
                    let _ = socket.flush().await;
                });
            }
        }
    });

    FakeModel { endpoint: format!("http://127.0.0.1:{port}/v1"), requests, _shutdown: tx }
}

fn content_length(head: &[u8]) -> usize {
    String::from_utf8_lossy(head)
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.trim().eq_ignore_ascii_case("content-length").then(|| value.trim().parse().ok())?
        })
        .unwrap_or(0)
}

fn find_body(raw: &[u8]) -> Option<usize> {
    raw.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4)
}

fn reply(text: &str, call: Option<(&str, &str)>) -> String {
    let mut out = String::new();
    let mut frame = |delta: serde_json::Value, finish: Option<&str>| {
        let chunk = serde_json::json!({
            "id": "chatcmpl-test",
            "object": "chat.completion.chunk",
            "created": 0,
            "model": "scripted",
            "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }],
        });
        out.push_str(&format!("data: {chunk}\n\n"));
    };
    match call {
        Some((tool, arguments)) => {
            frame(
                serde_json::json!({
                    "role": "assistant",
                    "tool_calls": [{
                        "index": 0,
                        "id": "call_1",
                        "type": "function",
                        "function": { "name": tool, "arguments": arguments },
                    }],
                }),
                None,
            );
            frame(serde_json::json!({}), Some("tool_calls"));
        }
        None => {
            frame(serde_json::json!({ "role": "assistant", "content": text }), None);
            frame(serde_json::json!({}), Some("stop"));
        }
    }
    out.push_str("data: [DONE]\n\n");
    out
}

fn offered(request: &serde_json::Value) -> Vec<String> {
    request["tools"]
        .as_array()
        .map(|tools| {
            tools
                .iter()
                .filter_map(|t| t["function"]["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn keyboard() -> Ctx {
    Ctx {
        caller: Caller::Device("keyboard".into()),
        scopes: vec![Scope::Keyboard],
        proved_at: None,
        request_id: None,
        device_name: None,
        window: None,
        user: None,
    }
}

fn quiet() -> Sink {
    Arc::new(|_| {})
}

fn shown(request: &serde_json::Value) -> String {
    request["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["content"].to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn a_keyboard_ask_reads_the_vault_and_offers_no_tool_that_writes_or_reaches_out() {
    let model = fake_model(calls(&[], "Summary for Josh.")).await;
    let (svc, _dir) = service(&model.endpoint);

    let assist: jatayu_core::WritingAssist = serde_json::from_value(
        svc.call(
            keyboard(),
            "ask_assistant",
            json!({
                "text": "summarize my discussion with Josh",
                "app": "Messages",
                "context": "Josh: are we still on for lunch tomorrow?",
            }),
        )
        .await
        .unwrap(),
    )
    .unwrap();
    assert_eq!(assist.result, "Summary for Josh.");
    assert_eq!(assist.action, jatayu_core::WritingAction::Agent);

    {
        let requests = model.requests.lock().unwrap();
        let first = &requests[0];
        let names = offered(first);
        assert!(!names.is_empty(), "it can still read the vault");
        for name in &names {
            if let Some(tool) = tools::find(name) {
                assert_eq!(tool.effect, Effect::Read, "{name} changes something");
                assert!(
                    !tools::PRIVATE_DOMAINS.contains(&tool.domain),
                    "{name} reads a private domain from the keyboard"
                );
            } else {
                assert!(
                    ["summarize_thread", "meeting_brief"].contains(&name.as_str()),
                    "{name} is neither in the catalogue nor a known read"
                );
            }
        }
        for banned in [
            "create_note",
            "create_task",
            "create_event",
            "web_search",
            "read_web_page",
            "load_tools",
            "generate_image",
            "draw_illustration",
            "type_text",
            "start_research",
            "health_today",
            "list_transactions",
        ] {
            assert!(!names.contains(&banned.to_string()), "{banned}: {names:?}");
        }
        let shown = shown(first);
        assert!(shown.contains("summarize my discussion with Josh"), "{shown}");
        assert!(shown.contains("are we still on for lunch tomorrow?"), "{shown}");
        assert!(shown.contains("You may read only"), "{shown}");
        assert!(!shown.contains("draw_illustration"), "{shown}");
    }

    // Kept in the writing tools' history, not hidden from it.
    let history: Vec<jatayu_core::WritingAssist> = serde_json::from_value(
        svc.call(Ctx::local(), "list_writing_assists", json!({})).await.unwrap(),
    )
    .unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].original, "summarize my discussion with Josh");
}

#[tokio::test]
async fn a_keyboard_token_cannot_reach_anything_but_the_writing_commands() {
    let model = fake_model(calls(&[], "Done.")).await;
    let (svc, _dir) = service(&model.endpoint);

    // A record read, the writing history and settling another assist are
    // outside its grant.
    for command in [
        "list_journals",
        "list_writing_assists",
        "list_notes",
        "list_tasks",
        "settle_writing_assist",
    ] {
        let refused = svc.call(keyboard(), command, json!({})).await.unwrap_err();
        assert_eq!(refused.code, "forbidden", "{command}: {}", refused.message);
    }
    // So is the assistant's own streaming conversation: a keyboard cannot ask
    // for actions, only for writing.
    let refused = svc
        .send_message(
            keyboard(),
            json!({ "conversationId": jatayu_core::ConversationId::new(), "prompt": "hi" }),
            quiet(),
        )
        .await
        .unwrap_err();
    assert_eq!(refused.code, "forbidden");

    // The writing commands pass the scope check: their own validation, or the
    // model, is what refuses bad input next.
    let invalid = svc
        .call(keyboard(), "rewrite_selection", json!({ "text": "  ", "action": "improve" }))
        .await
        .unwrap_err();
    assert_eq!(invalid.code, "invalid");
    let invalid = svc.call(keyboard(), "dictate", json!({ "text": "  " })).await.unwrap_err();
    assert_eq!(invalid.code, "invalid");
}
