//! The assistant acting on this computer, end to end: a scripted model asks
//! for a desk tool, and the turn reaches the [`Desk`] the app handed over --
//! for a turn at this computer, and for nobody else. See `docs/plans/desk.md`.

use futures::future::BoxFuture;
use jatayu_core::ConversationId;
use jatayu_core::going::{Arrived, Went};
use jatayu_service::Service;
use jatayu_service::agent::{AgentEvent, ConfirmAnswer, Sink};
use jatayu_service::ctx::{Caller, Ctx};
use jatayu_service::desk::places::{Answer, Ask};
use jatayu_service::desk::screen::{Act, Area, Sight, Start};
use jatayu_service::desk::{
    Abilities, Desk, DeskSetting, InstalledApp, MediaAction, NowPlaying, Timer, Volume,
    VolumeChange,
};
use jatayu_service::voice::VoiceAssistant;
use jatayu_service::voice::assistant::ServiceAssistant;
use std::sync::{Arc, Mutex};

/// A desk that writes down what it was asked. The second is what it answers
/// about places, in order: without any, it cannot go to one.
#[derive(Default)]
struct Notebook(Mutex<Vec<String>>, Mutex<std::collections::VecDeque<Answer>>);

impl Notebook {
    fn asked(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
    fn note<T: Send + 'static>(
        &self,
        what: String,
        value: T,
    ) -> BoxFuture<'static, Result<T, String>> {
        self.0.lock().unwrap().push(what);
        Box::pin(async move { Ok(value) })
    }
}

impl Desk for Notebook {
    fn abilities(&self) -> Abilities {
        let go = !self.1.lock().unwrap().is_empty();
        Abilities { media: true, see: true, act: true, go, ..Abilities::default() }
    }
    fn open_url(&self, url: String) -> BoxFuture<'static, Result<(), String>> {
        self.note(format!("open_url {url}"), ())
    }
    fn open_file(&self, id: jatayu_core::FileId) -> BoxFuture<'static, Result<(), String>> {
        self.note(format!("open_file {id}"), ())
    }
    fn show_section(&self, section: String) -> BoxFuture<'static, Result<(), String>> {
        self.note(format!("show_section {section}"), ())
    }
    fn apps(&self) -> BoxFuture<'static, Result<Vec<InstalledApp>, String>> {
        self.note("apps".into(), Vec::new())
    }
    fn launch(&self, id: String) -> BoxFuture<'static, Result<(), String>> {
        self.note(format!("launch {id}"), ())
    }
    fn media(&self, action: MediaAction) -> BoxFuture<'static, Result<Option<NowPlaying>, String>> {
        self.note(format!("media {action:?}"), None)
    }
    fn volume(&self, change: VolumeChange) -> BoxFuture<'static, Result<Volume, String>> {
        self.note(format!("volume {change:?}"), Volume { percent: 50, muted: false })
    }
    fn setting(
        &self,
        setting: DeskSetting,
        on: Option<bool>,
    ) -> BoxFuture<'static, Result<bool, String>> {
        self.note(format!("setting {setting:?} {on:?}"), false)
    }
    fn lock_screen(&self) -> BoxFuture<'static, Result<(), String>> {
        self.note("lock_screen".into(), ())
    }
    fn copy(&self, text: String) -> BoxFuture<'static, Result<(), String>> {
        self.note(format!("copy {text}"), ())
    }
    fn see(&self, area: Option<Area>) -> BoxFuture<'static, Result<Sight, String>> {
        let sight = Sight {
            window: Some("7".into()),
            jpeg: "U0NSRUVO".into(),
            width: 1000,
            height: 500,
            app: Some("Slack".into()),
            title: Some("general".into()),
            controls: Vec::new(),
        };
        self.note(format!("see {area:?}"), sight)
    }
    fn act(&self, acts: Vec<Act>, start: Start) -> BoxFuture<'static, Result<(), String>> {
        self.note(format!("act {acts:?} {:?} {}", start.within, start.answered), ())
    }
    fn places(&self, ask: Ask) -> BoxFuture<'static, Result<Answer, String>> {
        let answer = self.1.lock().unwrap().pop_front();
        self.0.lock().unwrap().push(format!("{ask:?}"));
        Box::pin(async move { answer.ok_or_else(|| "It went wrong.".to_string()) })
    }
    fn ring(&self, timer: Timer) {
        self.0.lock().unwrap().push(format!("ring {}", timer.id));
    }
}

/// A vault with an assistant pointed at `endpoint`, acting on the desktop or
/// not as `desktop` says, with the screen and the mouse allowed.
fn service(endpoint: &str, desktop: bool) -> (Arc<Service>, tempfile::TempDir) {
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
        desktop,
        see_screen: true,
        use_computer: true,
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

/// Tool calls (name, JSON arguments) answered in turn, then a final message.
#[derive(Clone)]
struct Script {
    calls: Vec<(String, String)>,
    then: String,
}

impl Script {
    fn calling(calls: &[(&str, serde_json::Value)]) -> Self {
        Self {
            calls: calls.iter().map(|(t, a)| (t.to_string(), a.to_string())).collect(),
            then: "Done.".into(),
        }
    }
}

/// A model on loopback. Dropping the handle stops it. `requests` collects each
/// call's JSON body, in order.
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
                        Some(tool) => reply("", Some(tool)),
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

/// One answer, as a stream of Chat Completions chunks: a call to `tool` with
/// `arguments`, or `text`.
fn reply(text: &str, tool: Option<&(String, String)>) -> String {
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
    match tool {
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

fn quiet() -> Sink {
    Arc::new(|_| {})
}

/// Typed in the window as `ctx`: what `send_message` does.
async fn typed(svc: &Arc<Service>, ctx: Ctx, prompt: &str) {
    let args = serde_json::json!({ "conversationId": ConversationId::new(), "prompt": prompt });
    svc.send_message(ctx, args, quiet()).await.unwrap();
}

const DESK_TOOLS: [&str; 5] =
    ["search_site", "set_timer", "control_media", "look_at_screen", "use_computer"];

#[tokio::test]
async fn search_amazon_typed_in_the_window_opens_its_results_in_the_browser() {
    let model = fake_model(Script::calling(&[(
        "search_site",
        serde_json::json!({ "site": "Amazon", "query": "noise cancelling headphones" }),
    )]))
    .await;
    let (svc, _dir) = service(&model.endpoint, true);
    let desk = Arc::new(Notebook::default());
    svc.set_desk(desk.clone());

    typed(&svc, Ctx::local(), "Search Amazon for noise cancelling headphones").await;

    assert_eq!(
        desk.asked(),
        ["open_url https://www.amazon.com/s?k=noise%20cancelling%20headphones"]
    );
    let requests = model.requests.lock().unwrap();
    let tools = offered(&requests[0]);
    for tool in DESK_TOOLS {
        assert!(tools.contains(&tool.to_string()), "{tool} not offered: {tools:?}");
    }
    assert!(!tools.contains(&"set_volume".to_string()), "this desk has no volume");
}

#[tokio::test]
async fn a_timer_said_to_voice_mode_is_set_on_this_computer() {
    let model = fake_model(Script::calling(&[(
        "set_timer",
        serde_json::json!({ "minutes": 10, "label": "pasta" }),
    )]))
    .await;
    let (svc, _dir) = service(&model.endpoint, true);
    let desk = Arc::new(Notebook::default());
    svc.set_desk(desk.clone());
    let assistant = ServiceAssistant {
        service: svc.clone(),
        conversation: ConversationId::new(),
        typist: None,
        woken: false,
        cues: &[],
        seat: jatayu_service::voice::assistant::Seat::Here,
        first_turn_done: Default::default(),
    };

    assistant
        .turn("Set a timer for ten minutes for the pasta".into(), true, None, quiet())
        .await
        .unwrap();

    let requests = model.requests.lock().unwrap();
    let answered = requests[1].to_string();
    assert!(answered.contains("pasta") && answered.contains("10 minutes"), "{answered}");
}

#[tokio::test]
async fn somebody_at_another_computer_is_not_offered_this_ones_desk() {
    let model = fake_model(Script::calling(&[])).await;
    let (svc, _dir) = service(&model.endpoint, true);
    svc.set_desk(Arc::new(Notebook::default()));

    let device = Ctx { caller: Caller::Device("phone".into()), ..Ctx::local() };
    typed(&svc, device, "Pause the music").await;
    typed(&svc, Ctx::window("app-mail"), "Pause the music").await;

    let requests = model.requests.lock().unwrap();
    let from_device = offered(&requests[0]);
    assert!(!from_device.iter().any(|t| DESK_TOOLS.contains(&t.as_str())), "{from_device:?}");
    let from_window = offered(&requests[1]);
    assert!(from_window.contains(&"control_media".to_string()), "an app window is this computer");
}

#[tokio::test]
async fn with_the_switch_off_or_no_desk_nothing_is_offered() {
    let model = fake_model(Script::calling(&[])).await;
    let (off, _dir) = service(&model.endpoint, false);
    off.set_desk(Arc::new(Notebook::default()));
    typed(&off, Ctx::local(), "Pause the music").await;
    let (none, _dir2) = service(&model.endpoint, true);
    typed(&none, Ctx::local(), "Pause the music").await;

    let requests = model.requests.lock().unwrap();
    for request in requests.iter() {
        let tools = offered(request);
        assert!(!tools.iter().any(|t| DESK_TOOLS.contains(&t.as_str())), "{tools:?}");
    }
}

/// Typed in the window, with every question answered `yes` -- and what each
/// asked, as `(kind, subject)`.
async fn answering(svc: &Arc<Service>, prompt: &str, yes: bool) -> Vec<(String, String)> {
    answering_in(svc, ConversationId::new(), prompt, yes).await
}

async fn answering_in(
    svc: &Arc<Service>,
    conversation: ConversationId,
    prompt: &str,
    yes: bool,
) -> Vec<(String, String)> {
    let asked: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
    let channel: Sink = {
        let (pending, asked) = (svc.pending(), asked.clone());
        let answer = if yes { ConfirmAnswer::Confirm } else { ConfirmAnswer::Decline };
        Arc::new(move |event| {
            if let AgentEvent::ConfirmationRequired { call_id, kind, subject, .. } = event {
                asked.lock().unwrap().push((kind, subject));
                assert!(pending.answer(&call_id, answer), "nobody was waiting on the question");
            }
        })
    };
    let args = serde_json::json!({ "conversationId": conversation, "prompt": prompt });
    svc.send_message(Ctx::local(), args, channel).await.unwrap();
    Arc::try_unwrap(asked).map_or_else(|a| a.lock().unwrap().clone(), |a| a.into_inner().unwrap())
}

fn click(target: &str) -> serde_json::Value {
    serde_json::json!({
        "goal": "open the thread",
        "steps": [{ "do": "click", "x": 500, "y": 250, "target": target }],
    })
}

#[tokio::test]
async fn what_they_are_looking_at_is_shown_to_the_model_as_a_picture() {
    let model = fake_model(Script::calling(&[("look_at_screen", serde_json::json!({}))])).await;
    let (svc, _dir) = service(&model.endpoint, true);
    let desk = Arc::new(Notebook::default());
    svc.set_desk(desk.clone());

    assert!(answering(&svc, "What do you think of this design?", false).await.is_empty());

    assert_eq!(desk.asked(), ["see None"]);
    let requests = model.requests.lock().unwrap();
    assert!(!requests[0].to_string().contains("image_url"), "nothing is sent until it looks");
    let messages = requests[1]["messages"].as_array().unwrap();
    let last = messages.last().unwrap();
    assert_eq!(last["role"], "user");
    assert_eq!(last["content"][1]["image_url"]["url"], "data:image/jpeg;base64,U0NSRUVO");
    assert_eq!(messages[messages.len() - 2]["role"], "tool", "right after the tool's answer");
}

#[tokio::test]
async fn an_application_is_asked_about_once_and_sending_every_time() {
    let model = fake_model(Script::calling(&[
        ("use_computer", click("the general channel")),
        ("look_at_screen", serde_json::json!({})),
        ("use_computer", click("the general channel")),
        ("use_computer", click("the thread")),
        ("use_computer", click("Send")),
    ]))
    .await;
    let (svc, _dir) = service(&model.endpoint, true);
    let desk = Arc::new(Notebook::default());
    svc.set_desk(desk.clone());

    let asked = answering(&svc, "Open the general channel and send it", true).await;

    let firsts: Vec<&str> =
        asked.iter().map(|(_, subject)| subject.lines().next().unwrap()).collect();
    assert_eq!(
        firsts,
        ["Use the mouse and keyboard in Slack", "Click \u{201c}Send\u{201d} in Slack"]
    );
    assert!(asked.iter().all(|(kind, _)| kind == "control"), "{asked:?}");
    let acts: Vec<String> =
        desk.asked().into_iter().filter(|what| what.starts_with("act")).collect();
    assert_eq!(acts.len(), 3, "the one before the look was refused: {acts:?}");
    assert!(
        acts.iter().all(|a| a.contains("name: Some(\"Slack\"), window: Some(\"7\")")),
        "{acts:?}"
    );
    assert!(acts[0].contains("x: 0.5, y: 0.5") && acts[0].ends_with("true"), "{acts:?}");
    assert!(acts[1].ends_with("false"), "nobody was asked before this one: {acts:?}");
    assert!(acts[2].ends_with("true"), "{acts:?}");
}

#[tokio::test]
async fn a_no_leaves_the_mouse_alone_and_scrolling_asks_nothing() {
    let model = fake_model(Script::calling(&[
        ("look_at_screen", serde_json::json!({})),
        ("use_computer", click("the general channel")),
        (
            "use_computer",
            serde_json::json!({
                "goal": "scroll down",
                "steps": [{ "do": "scroll", "down": 8 }],
                "look_after": false,
            }),
        ),
    ]))
    .await;
    let (svc, _dir) = service(&model.endpoint, true);
    let desk = Arc::new(Notebook::default());
    svc.set_desk(desk.clone());

    let asked = answering(&svc, "Scroll down", false).await;

    assert_eq!(asked.len(), 1);
    assert_eq!(
        desk.asked(),
        ["see None", "act [Scroll { at: None, down: 8, right: 0 }] Anywhere true"]
    );
}

fn open(apps: &[&str]) -> Answer {
    Answer::Open { apps: apps.iter().map(|a| a.to_string()).collect(), reads: true }
}

fn there(app: &str, name: Option<&str>) -> Answer {
    Answer::Went {
        went: Went::There {
            at: Arrived {
                app: app.into(),
                name: name.map(str::to_string),
                part: None,
                sure: true,
                typing: true,
            },
        },
    }
}

/// A desk with these answers about places.
fn going(answers: impl IntoIterator<Item = Answer>) -> Arc<Notebook> {
    Arc::new(Notebook(Mutex::default(), Mutex::new(answers.into_iter().collect())))
}

/// What is in the thread, oldest first: what was said, and the tools called.
fn thread(svc: &Arc<Service>, conversation: ConversationId) -> Vec<(String, Vec<String>)> {
    let messages = svc.require().unwrap().messages(conversation).unwrap();
    messages
        .into_iter()
        .filter(|m| m.role != jatayu_core::agent::Role::Tool)
        .map(|m| (m.content, m.tool_calls.into_iter().map(|c| c.name).collect()))
        .collect()
}

#[tokio::test]
async fn going_somewhere_known_asks_no_model_and_which_one_is_answered_in_a_word() {
    let model = fake_model(Script::calling(&[])).await;
    let (svc, _dir) = service(&model.endpoint, true);
    let desk = going([
        open(&["Slack", "Terminal"]),
        Answer::Went {
            went: Went::Which {
                app: "Slack".into(),
                names: vec!["Nick Alvarez".into(), "Nick Brown".into()],
                same: false,
            },
        },
        there("Slack", Some("Nick Brown")),
        there("Slack", Some("Nick Brown")),
    ]);
    svc.set_desk(desk.clone());
    let chat = ConversationId::new();

    assert!(answering_in(&svc, chat, "Find Nick on Slack", true).await.is_empty());
    assert!(answering_in(&svc, chat, "The second one", true).await.is_empty());

    assert!(model.requests.lock().unwrap().is_empty(), "no model was needed");
    assert_eq!(
        thread(&svc, chat),
        [
            ("Find Nick on Slack".to_string(), vec![]),
            ("Nick Alvarez, or Nick Brown?".into(), vec!["go_to".to_string()]),
            ("The second one".into(), vec![]),
            ("Nick Brown in Slack.".into(), vec!["go_to".into()]),
        ]
    );
    let went: Vec<String> = desk.asked().into_iter().filter(|a| a.starts_with("Go ")).collect();
    assert_eq!(went.len(), 2, "{went:?}");
    assert!(went[0].contains("\"nick\"") && went[1].contains("\"Nick Brown\""), "{went:?}");

    // The answer is what they mean by it from then on.
    let names = svc.require().unwrap().place_names().unwrap();
    assert_eq!(names.find("Nick", Some("Slack")).unwrap().stands_for, "Nick Brown");
}

#[tokio::test]
async fn what_could_not_be_got_to_is_tried_again_when_they_ask_again() {
    let model = fake_model(Script::calling(&[])).await;
    let (svc, _dir) = service(&model.endpoint, true);
    // Done is no answer to going somewhere.
    let desk = going([
        open(&["Slack"]),
        Answer::Done,
        open(&["Slack"]),
        there("Slack", Some("Nick Brown")),
        open(&["Slack"]),
    ]);
    svc.set_desk(desk.clone());
    let chat = ConversationId::new();

    answering_in(&svc, chat, "Find Nick Brown on Slack", true).await;
    assert_eq!(model.requests.lock().unwrap().len(), 1, "the model is told, and may say why");
    answering_in(&svc, chat, "Find Nick Brown on Slack", true).await;

    assert_eq!(model.requests.lock().unwrap().len(), 1, "it was gone to without a model");
    assert_eq!(thread(&svc, chat).last().unwrap().0, "Nick Brown in Slack.");
}

#[tokio::test]
async fn an_application_is_gone_about_in_only_after_a_yes() {
    let model = fake_model(Script::calling(&[
        ("go_to", serde_json::json!({ "app": "Slack", "name": "Nick" })),
        ("learn_app", serde_json::json!({ "app": "Slack" })),
    ]))
    .await;
    let (svc, _dir) = service(&model.endpoint, true);
    let desk = going([
        open(&["Slack"]),
        Answer::Went { went: Went::FirstTime { app: "Slack".into() } },
        Answer::Went { went: Went::FirstTime { app: "Slack".into() } },
        open(&["Slack"]),
    ]);
    svc.set_desk(desk.clone());

    let asked = answering(&svc, "Find Nick on Slack", false).await;

    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0].0, "learn_app");
    assert!(asked[0].1.starts_with("Slack\n"), "{asked:?}");
    assert!(!desk.asked().iter().any(|a| a.starts_with("Look")), "{:?}", desk.asked());
    let requests = model.requests.lock().unwrap();
    for tool in ["go_to", "learn_app", "use_shortcuts", "name_place", "send_it"] {
        assert!(offered(&requests[0]).contains(&tool.to_string()), "{tool} is not offered");
    }
}

#[tokio::test]
async fn nobody_goes_anywhere_without_leave_to_use_the_mouse() {
    let model = fake_model(Script::calling(&[])).await;
    let (svc, _dir) = service(&model.endpoint, true);
    let vault = svc.require().unwrap();
    let mut settings = vault.agent_settings().unwrap();
    settings.use_computer = false;
    vault.save_agent_settings(&settings).unwrap();
    let desk = going([open(&["Slack"]), there("Slack", None)]);
    svc.set_desk(desk.clone());

    typed(&svc, Ctx::local(), "Go to Slack").await;

    assert!(desk.asked().is_empty(), "{:?}", desk.asked());
    assert!(!offered(&model.requests.lock().unwrap()[0]).contains(&"go_to".to_string()));
}
