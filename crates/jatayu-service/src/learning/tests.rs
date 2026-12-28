//! The night's pass and the telling of it, against a model that says what it
//! is told to and a clock moved by hand.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use jatayu_core::Vault;
use jatayu_core::brief::{Brief, BriefDigest, BriefKind};
use jatayu_core::id::LessonId;
use jatayu_core::learning::{
    Act, Change, Learnable, Learned, LearningCase, Lesson, LessonChange, Rewrite,
};
use jatayu_core::llm::ModelSettings;
use jatayu_core::proposal::ProposalSource;
use jatayu_core::{BlockSubject, Payload, Proposal, ProposedRecord, RoutineRunId, TimeBlock};
use jiff::Timestamp;
use serde_json::{Value, json};

use super::{sweep, tell};
use crate::clock::Clock;
use crate::service::Service;

const PROMPT: Learnable = Learnable::DayPlan;

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

struct Hand(Mutex<Timestamp>);

impl Hand {
    fn set(&self, text: &str) {
        *self.0.lock().unwrap() = at(text);
    }
}

impl Clock for Hand {
    fn now(&self) -> Timestamp {
        *self.0.lock().unwrap()
    }

    fn instant(&self) -> Instant {
        Instant::now()
    }
}

type Meanwhile = Box<dyn FnOnce() + Send>;

/// A model that answers each request with the next of what it was given.
#[derive(Clone, Default)]
struct Model {
    answers: Arc<Mutex<VecDeque<Value>>>,
    asked: Arc<Mutex<usize>>,
    /// Run while the second request is being thought about.
    meanwhile: Arc<Mutex<Option<Meanwhile>>>,
}

impl Model {
    fn asked(&self) -> usize {
        *self.asked.lock().unwrap()
    }

    fn will_say(&self, answers: impl IntoIterator<Item = Value>) {
        self.answers.lock().unwrap().extend(answers);
    }

    async fn serve(&self) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}/v1", listener.local_addr().unwrap());
        let model = self.clone();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = Vec::new();
                let mut chunk = vec![0u8; 64 * 1024];
                loop {
                    let n = socket.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf);
                    let Some(head_end) = text.find("\r\n\r\n") else { continue };
                    let length = text[..head_end]
                        .lines()
                        .find_map(|l| {
                            let (k, v) = l.split_once(':')?;
                            k.eq_ignore_ascii_case("content-length")
                                .then(|| v.trim().parse::<usize>().ok())
                                .flatten()
                        })
                        .unwrap_or(0);
                    if buf.len() >= head_end + 4 + length {
                        break;
                    }
                }
                let n = {
                    let mut asked = model.asked.lock().unwrap();
                    *asked += 1;
                    *asked
                };
                if n == 2 {
                    let meanwhile = model.meanwhile.lock().unwrap().take();
                    if let Some(run) = meanwhile {
                        run();
                    }
                }
                let said = model.answers.lock().unwrap().pop_front().unwrap_or_else(|| json!({}));
                let reply = json!({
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
                                "function": { "name": "submit", "arguments": said.to_string() },
                            }],
                        },
                        "finish_reason": "tool_calls",
                    }],
                    "usage": { "prompt_tokens": 0, "completion_tokens": 0, "total_tokens": 0 },
                })
                .to_string();
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
                     Connection: close\r\n\r\n{reply}",
                    reply.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.flush().await;
            }
        });
        endpoint
    }
}

struct Env {
    svc: Arc<Service>,
    vault: Arc<Vault>,
    clock: Arc<Hand>,
    model: Model,
    _dir: tempfile::TempDir,
}

/// A vault with the assistant on, in UTC, and a scripted model.
async fn env(now: &str) -> Env {
    let model = Model::default();
    let endpoint = model.serve().await;
    let dir = tempfile::tempdir().unwrap();
    let vault = jatayu_vault::create(
        dir.path(),
        jatayu_core::VaultConfig {
            password: Some("correct horse battery staple".into()),
            kdf: jatayu_core::crypto::KdfParams::insecure_fast(),
            ..Default::default()
        },
    )
    .unwrap();
    let svc = Arc::new(Service::new());
    let clock = Arc::new(Hand(Mutex::new(at(now))));
    svc.set_clock(clock.clone());
    let vault = svc.set(vault);
    let mut models = ModelSettings::default();
    models.medium.connection.base_url = Some(endpoint);
    models.medium.model.model = "scripted".into();
    vault.save_model_settings(&models).unwrap();
    let mut settings = vault.agent_settings().unwrap();
    settings.enabled = true;
    settings.timezone = Some("UTC".into());
    vault.save_agent_settings(&settings).unwrap();
    Env { svc, vault, clock, model, _dir: dir }
}

impl Env {
    async fn tick(&self) {
        sweep(&self.svc, &self.vault).await;
        self.svc.settle_runs().await;
    }

    fn learned(&self) -> Learned {
        self.vault.learned(PROMPT).unwrap()
    }

    fn moved(&self, when: &str) {
        let case = LearningCase::new(PROMPT, Act::Moved, at(when))
            .made("Write, Friday 16:00 to 17:00")
            .became("Write, Friday 09:00 to 10:00");
        self.vault.keep_case(case).unwrap();
    }

    /// A new line, waiting since `when`.
    fn waiting(&self, when: &str) {
        let line = Lesson {
            id: LessonId::new(),
            text: "Put writing in the morning".into(),
            why: "You moved it there.".into(),
            since: at(when),
            cases: Vec::new(),
            from: Vec::new(),
        };
        let change = LessonChange {
            kind: Change::New,
            before: Vec::new(),
            after: Some(line.clone()),
            said: "Writing now goes in the morning.".into(),
            why: "You moved it there.".into(),
            undone_at: None,
        };
        let rewrite = Rewrite { lines: vec![line], changes: vec![change], same: 0 };
        self.vault
            .change_learned(PROMPT, |l| {
                l.offer(rewrite, None, at(when));
                Ok(())
            })
            .unwrap();
    }
}

fn a_new_line() -> Value {
    json!({
        "earlier": false,
        "lines": [{
            "text": "Put writing in the morning",
            "from": [],
            "cases": ["c1"],
            "said": "Writing now goes in the morning.",
            "why": "You moved it there.",
        }],
        "dropped": [],
        "kinds": [],
    })
}

fn verdict(answer: &str) -> Value {
    json!({ "verdicts": [{ "change": "D1", "reason": "r", "answer": answer }] })
}

#[tokio::test]
async fn a_night_begins_at_two() {
    let e = env("2026-12-26T01:30:00Z").await;
    e.moved("2026-12-25T15:00:00Z");
    e.model.will_say([a_new_line(), verdict("yes")]);
    e.tick().await;
    assert_eq!(e.model.asked(), 0, "what happened today is for tonight");

    e.clock.set("2026-12-26T02:30:00Z");
    e.tick().await;
    assert_eq!(e.model.asked(), 2);
    let learned = e.learned();
    assert!(learned.lines.is_empty(), "not in force until it is told");
    assert_eq!(learned.waiting.expect("it waits").lines.len(), 1);

    e.tick().await;
    assert_eq!(e.model.asked(), 2, "once a night");
}

#[tokio::test]
async fn what_the_second_look_refuses_is_done_with() {
    let e = env("2026-12-26T03:00:00Z").await;
    e.moved("2026-12-25T15:00:00Z");
    e.model.will_say([a_new_line(), verdict("no")]);
    e.tick().await;
    let learned = e.learned();
    assert!(learned.waiting.is_none());
    assert_eq!(learned.through, Some(at("2026-12-25T15:00:00Z")));
}

#[tokio::test]
async fn a_second_look_that_fails_changes_nothing_and_is_tried_an_hour_later() {
    let e = env("2026-12-26T03:00:00Z").await;
    e.moved("2026-12-25T15:00:00Z");
    e.model.will_say([a_new_line(), json!({})]);
    e.tick().await;
    assert_eq!(e.learned(), Learned::new(PROMPT));
    let asked = e.model.asked();

    e.clock.set("2026-12-26T03:30:00Z");
    e.tick().await;
    assert_eq!(e.model.asked(), asked, "not every minute");

    e.clock.set("2026-12-26T04:01:00Z");
    e.model.will_say([a_new_line(), verdict("yes")]);
    e.tick().await;
    assert!(e.learned().waiting.is_some());
}

#[tokio::test]
async fn a_model_that_cannot_answer_is_left_alone_until_the_next_night() {
    let e = env("2026-12-26T03:00:00Z").await;
    e.moved("2026-12-25T15:00:00Z");
    let mut asked = 0;
    for hour in ["03:00", "04:01", "05:02"] {
        e.clock.set(&format!("2026-12-26T{hour}:00Z"));
        e.model.will_say([a_new_line(), json!({})]);
        e.tick().await;
        assert!(e.model.asked() > asked, "{hour}");
        asked = e.model.asked();
    }
    e.clock.set("2026-12-26T06:03:00Z");
    e.tick().await;
    assert_eq!(e.model.asked(), asked);

    e.clock.set("2026-12-27T02:30:00Z");
    e.model.will_say([a_new_line(), verdict("yes")]);
    e.tick().await;
    assert!(e.learned().waiting.is_some());
}

#[tokio::test]
async fn an_edit_made_while_it_thought_wins() {
    let e = env("2026-12-26T03:00:00Z").await;
    e.moved("2026-12-25T15:00:00Z");
    e.model.will_say([a_new_line(), verdict("yes")]);
    let vault = e.vault.clone();
    *e.model.meanwhile.lock().unwrap() = Some(Box::new(move || {
        vault
            .change_learned(PROMPT, |l| {
                l.add_own("Nothing before ten", at("2026-12-26T03:00:00Z")).map(|_| ())
            })
            .unwrap();
    }));
    e.tick().await;
    let learned = e.learned();
    assert_eq!(learned.own.len(), 1);
    assert!(learned.waiting.is_none());
    assert!(learned.last_pass.is_none(), "the next one starts from theirs");
}

#[tokio::test]
async fn a_first_pass_reads_what_was_answered_before_even_after_a_new_answer() {
    let e = env("2026-12-26T02:30:00Z").await;
    let suggest = |title: &str, when: &str, enabled: bool| {
        let mut settings = e.vault.agent_settings().unwrap();
        settings.enabled = enabled;
        e.vault.save_agent_settings(&settings).unwrap();
        let start = at("2026-12-28T14:00:00Z");
        let mut block = TimeBlock::new(BlockSubject::Adhoc, start, 60, "UTC");
        block.title = title.into();
        let record = ProposedRecord::Block(block);
        let source = ProposalSource::Run { run_id: RoutineRunId::new() };
        let p = Proposal::new(Payload::Create { record }, title, at(when), "UTC").made_by(source);
        e.vault.save_proposal(&p).unwrap();
        e.vault.decline_proposal(p.id, None, at(when)).unwrap();
    };
    // Answered before anything was kept, and one since.
    suggest("Write", "2026-12-20T10:00:00Z", false);
    suggest("Read", "2026-12-25T10:00:00Z", true);
    assert_eq!(e.vault.learning_cases(PROMPT, None).unwrap().len(), 1);
    for _ in 0..2 {
        super::evidence::gather(&e.svc, &e.vault, PROMPT).await.unwrap();
        assert_eq!(e.vault.learning_cases(PROMPT, None).unwrap().len(), 2);
    }
}

fn brief(kind: BriefKind) -> Brief {
    Brief {
        kind,
        day: jiff::civil::date(2026, 12, 26),
        headline: "A quiet day.".into(),
        parts: Vec::new(),
        spoken: "Good morning.".into(),
        script: None,
        audio: None,
        digest: BriefDigest::default(),
    }
}

#[tokio::test]
async fn a_brief_says_what_changed_and_puts_it_in_force_once() {
    let e = env("2026-12-26T07:00:00Z").await;
    e.waiting("2026-12-26T02:05:00Z");

    let mut podcast = brief(BriefKind::Podcast);
    assert!(tell::into_brief(&e.vault, &mut podcast).await.is_empty());
    assert!(podcast.parts.is_empty());

    let mut morning = brief(BriefKind::Morning);
    let tellings = tell::into_brief(&e.vault, &mut morning).await;
    assert_eq!(morning.parts.len(), 1);
    assert_eq!(morning.parts[0].title, "What Jatayu learned");
    assert!(morning.parts[0].body.contains("Writing now goes in the morning."));
    assert!(morning.spoken.contains("I also changed one thing about how I work: "));
    assert!(e.learned().lines.is_empty(), "not before the brief is saved");

    // Another device, with the same words in its own brief.
    tell::told(&e.svc, &e.vault, &tellings).await;
    tell::told(&e.svc, &e.vault, &tellings).await;
    let learned = e.learned();
    assert_eq!(learned.version, 1);
    assert_eq!(learned.versions.len(), 1);
    assert!(tell::into_brief(&e.vault, &mut brief(BriefKind::Evening)).await.is_empty());
}

#[tokio::test]
async fn with_no_brief_one_notification_says_it_after_a_day_and_not_at_night() {
    let e = env("2026-12-26T07:30:00Z").await;
    e.waiting("2026-12-25T08:00:00Z");
    let said = || {
        let notices = e.svc.notices_now();
        notices.into_iter().filter(|n| n.title == "What Jatayu learned").collect::<Vec<_>>()
    };
    e.tick().await;
    assert!(said().is_empty(), "not a day yet");

    e.clock.set("2026-12-26T23:00:00Z");
    e.tick().await;
    assert!(said().is_empty(), "not at night");

    e.clock.set("2026-12-27T09:00:00Z");
    e.tick().await;
    e.tick().await;
    let notices = said();
    assert_eq!(notices.len(), 1);
    assert!(notices[0].text.contains("Writing now goes in the morning."));
    assert_eq!(e.learned().version, 1);
}
