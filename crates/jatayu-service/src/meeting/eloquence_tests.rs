//! The eloquence commands and the background scoring, against a fake model on
//! loopback that answers each request with whatever `submit` call the test
//! makes of it.

use std::sync::atomic::{AtomicBool, Ordering};

use jatayu_core::llm::{LLMConfig, LLMModelConfig, ModelSettings};
use jatayu_core::meeting::{Attribution, Segment, Speaker};
use jatayu_core::{Note, TranscriptId};
use jiff::Timestamp;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::*;
use crate::ctx::Ctx;

/// What the fake does with a request: the arguments it submits, or `None` to
/// fail it.
type Answer = Arc<dyn Fn(&Value) -> Option<Value> + Send + Sync>;

struct Fake {
    endpoint: String,
    asked: Arc<Mutex<Vec<Value>>>,
}

impl Fake {
    fn requests(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
}

async fn fake(answer: Answer) -> Fake {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked: Arc<Mutex<Vec<Value>>> = Arc::default();
    let seen = asked.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut bytes = Vec::new();
            let mut chunk = vec![0u8; 64 * 1024];
            let request = loop {
                let n = socket.read(&mut chunk).await.unwrap_or(0);
                bytes.extend_from_slice(&chunk[..n]);
                let body = bytes.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4);
                if let Some(request) =
                    body.and_then(|at| serde_json::from_slice::<Value>(&bytes[at..]).ok())
                {
                    break request;
                }
                if n == 0 {
                    return;
                }
            };
            // The harness hands the tool's result back for one more turn;
            // only the first request of a conversation is an ask.
            let followed_up = request["messages"]
                .as_array()
                .is_some_and(|m| m.iter().any(|m| m["role"] == "tool"));
            let (status, body) = if followed_up {
                ("200 OK", done())
            } else {
                seen.lock().unwrap().push(request.clone());
                match answer(&request) {
                    Some(arguments) => ("200 OK", submit(&arguments)),
                    None => ("500 Internal Server Error", json!({ "error": "down" }).to_string()),
                }
            };
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(response.as_bytes()).await;
        }
    });
    Fake { endpoint: format!("http://127.0.0.1:{port}/v1"), asked }
}

fn done() -> String {
    json!({
        "id": "chatcmpl-test",
        "object": "chat.completion",
        "created": 0,
        "model": "scripted",
        "choices": [{
            "index": 0,
            "message": { "role": "assistant", "content": "Done." },
            "finish_reason": "stop",
        }],
        "usage": { "prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2 },
    })
    .to_string()
}

fn submit(arguments: &Value) -> String {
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
                    "function": { "name": "submit", "arguments": arguments.to_string() },
                }],
            },
            "finish_reason": "tool_calls",
        }],
        "usage": { "prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2 },
    })
    .to_string()
}

/// Which of the test's meetings a request is about, from the owner's words.
fn about(request: &Value) -> usize {
    let text = request.to_string();
    let after = &text[text.find("OWNER: m").expect("the owner's lines") + "OWNER: m".len()..];
    after[..after.find('-').unwrap()].parse().unwrap()
}

/// Four scores around `overall`, resting on words of meeting `k`'s owner.
fn scores(k: usize, overall: f64) -> Value {
    let area = |score: f64| json!({ "quote": format!("m{k}-0 m{k}-1 m{k}-2"), "score": score, "why": "Plain." });
    json!({
        "clarity": area(overall - 0.5),
        "concision": area(overall + 0.5),
        "structure": area(overall),
        "wording": area(overall),
        "suggestion": "Zebra crossing first.",
    })
}

/// Meetings that differ: the k-th is worth this.
fn worth(k: usize) -> f64 {
    3.0 + (k % 6) as f64
}

fn good() -> Answer {
    Arc::new(|request| Some(scores(about(request), worth(about(request)))))
}

/// A vault whose assistant runs on `fake`.
fn service(fake: &Fake) -> (Arc<Service>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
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
    let mut models = ModelSettings { medium: LLMConfig::medium(), ..ModelSettings::default() };
    models.medium.connection.base_url = Some(fake.endpoint.clone());
    models.medium.model = LLMModelConfig { model: "scripted".into(), ..models.medium.model };
    vault.save_model_settings(&models).unwrap();
    let mut agent = vault.agent_settings().unwrap();
    agent.enabled = true;
    vault.save_agent_settings(&agent).unwrap();
    let svc = Arc::new(Service::new());
    svc.set(vault);
    (svc, dir)
}

/// Meeting `k`, in which the owner said `words` words, each naming it.
fn meeting(svc: &Arc<Service>, k: usize, words: usize) -> NoteId {
    let vault = svc.require().unwrap();
    let note = Note::new(format!("Meeting {k}"));
    vault.save_note(&note, None).unwrap();
    let speaker = |key, how| Speaker {
        key,
        label: format!("Speaker {key}"),
        email: None,
        voiceprint_id: None,
        how,
        centroid: Vec::new(),
        embedding_model: String::new(),
    };
    let segments = (0..words)
        .collect::<Vec<_>>()
        .chunks(20)
        .enumerate()
        .map(|(i, line)| Segment {
            start_ms: i as u64 * 10_000,
            end_ms: i as u64 * 10_000 + 8_000,
            speaker: 0,
            text: line.iter().map(|w| format!("m{k}-{w}")).collect::<Vec<_>>().join(" "),
            level_db: None,
            pitch: None,
        })
        .collect::<Vec<_>>();
    // Somebody else's line, which makes it a call and not a room.
    let other = Segment {
        start_ms: segments.len() as u64 * 10_000,
        end_ms: segments.len() as u64 * 10_000 + 8_000,
        speaker: 1,
        text: "right".into(),
        level_db: None,
        pitch: None,
    };
    let segments = segments.into_iter().chain([other]).collect();
    let now = Timestamp::now();
    vault
        .save_transcript(&Transcript {
            id: TranscriptId::new(),
            note_id: note.id,
            recording_id: None,
            language: None,
            backend: "test".into(),
            speakers: vec![speaker(0, Attribution::Owner), speaker(1, Attribution::Unknown)],
            segments,
            room: false,
            parts: Vec::new(),
            eloquence: None,
            eloquence_check: None,
            left_out: false,
            created_at: now,
            updated_at: now,
        })
        .unwrap();
    note.id
}

fn transcript(svc: &Arc<Service>, note_id: NoteId) -> Transcript {
    svc.require().unwrap().transcript_for_note(note_id).unwrap().unwrap()
}

fn change_transcript(svc: &Arc<Service>, note_id: NoteId, f: impl FnOnce(&mut Transcript)) {
    let mut t = transcript(svc, note_id);
    f(&mut t);
    svc.require().unwrap().save_transcript(&t).unwrap();
}

async fn call(svc: &Arc<Service>, name: &str, args: Value) -> CommandResult<Value> {
    svc.call(Ctx::local(), name, args).await
}

async fn view_of(svc: &Arc<Service>) -> EloquenceCheckView {
    serde_json::from_value(call(svc, "eloquence_check", json!({})).await.unwrap()).unwrap()
}

fn switch(svc: &Arc<Service>, enabled: bool) {
    let vault = svc.require().unwrap();
    let mut settings = vault.meeting_settings().unwrap();
    settings.eloquence.enabled = enabled;
    vault.save_meeting_settings(&settings).unwrap();
}

/// Switch scoring on, run the check and wait for it to finish.
async fn run(svc: &Arc<Service>) -> EloquenceCheckView {
    switch(svc, true);
    call(svc, "start_eloquence_check", json!({})).await.unwrap();
    for _ in 0..600 {
        let view = view_of(svc).await;
        if !view.running {
            return view;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the check never finished");
}

/// Wait until nothing is being judged in the background.
async fn settled(svc: &Arc<Service>) {
    let path = svc.require().unwrap().path().to_path_buf();
    let turn = state(&path, |s| s.turn.clone());
    tokio::task::yield_now().await;
    let _turn = turn.lock().await;
}

#[tokio::test]
async fn one_meeting_is_scored_and_kept_without_touching_the_note_or_its_search() {
    let model = fake(good()).await;
    let (svc, _dir) = service(&model);
    let note = meeting(&svc, 2, 420);
    let before = transcript(&svc, note).updated_at;

    // Answered as the meeting's note shows it: scored, and not how.
    let shown = call(&svc, "score_eloquence", json!({ "noteId": note })).await.unwrap();
    assert_eq!((&shown["rateFirst"], &shown["eloquence"]), (&json!(true), &Value::Null));
    call(&svc, "rate_eloquence", json!({ "noteId": note, "rating": 5 })).await.unwrap();
    let shown = call(&svc, "meeting_speaking", json!({ "noteId": note })).await.unwrap();
    assert_eq!(shown["eloquence"]["clarity"]["score"], 4.5);
    assert_eq!(shown["eloquence"]["model"], "scripted");

    let kept = transcript(&svc, note);
    assert_eq!(kept.eloquence.as_ref().map(Eloquence::overall), Some(5.0));
    assert_eq!(kept.updated_at, before);
    assert!(!kept.searchable_text().contains("Zebra"));
    assert!(!kept.as_turns().contains("Zebra"));
    assert_eq!(model.requests(), 1);
}

#[tokio::test]
async fn too_few_words_are_refused_in_words_and_nothing_is_sent() {
    let model = fake(good()).await;
    let (svc, _dir) = service(&model);
    let note = meeting(&svc, 0, 399);
    let refused = call(&svc, "score_eloquence", json!({ "noteId": note })).await.unwrap_err();
    assert!(refused.message.contains("399 words"), "{}", refused.message);
    assert_eq!(model.requests(), 0);
}

#[tokio::test]
async fn an_answer_quoting_words_not_said_is_asked_again_once_and_then_dropped() {
    let model = fake(Arc::new(|_| Some(scores(99, 6.0)))).await;
    let (svc, _dir) = service(&model);
    let note = meeting(&svc, 1, 420);
    call(&svc, "score_eloquence", json!({ "noteId": note })).await.unwrap_err();
    assert_eq!(model.requests(), 2);
    assert_eq!(transcript(&svc, note).eloquence, None);
}

#[tokio::test]
async fn a_second_answer_that_holds_up_is_kept() {
    let wrong = AtomicBool::new(true);
    let model = fake(Arc::new(move |_| {
        Some(scores(if wrong.swap(false, Ordering::SeqCst) { 99 } else { 1 }, 6.0))
    }))
    .await;
    let (svc, _dir) = service(&model);
    let note = meeting(&svc, 1, 420);
    call(&svc, "score_eloquence", json!({ "noteId": note })).await.unwrap();
    assert_eq!(model.requests(), 2);
}

/// The service, and the meeting in it that is being judged.
type Scored = (Arc<Service>, NoteId);

#[tokio::test]
async fn a_transcript_that_changes_while_it_is_judged_keeps_no_score() {
    let meeting_in: Arc<Mutex<Option<Scored>>> = Arc::default();
    let during = meeting_in.clone();
    let model = fake(Arc::new(move |request| {
        if let Some((svc, note)) = during.lock().unwrap().take() {
            change_transcript(&svc, note, |t| t.segments[0].text.push_str(" indeed"));
        }
        Some(scores(about(request), 6.0))
    }))
    .await;
    let (svc, _dir) = service(&model);
    let note = meeting(&svc, 1, 420);
    *meeting_in.lock().unwrap() = Some((svc.clone(), note));

    let refused = call(&svc, "score_eloquence", json!({ "noteId": note })).await.unwrap_err();
    assert_eq!(refused.code, codes::CONFLICT);
    assert_eq!(transcript(&svc, note).eloquence, None);
}

#[tokio::test]
async fn a_new_meeting_is_scored_once_and_only_when_scoring_is_on() {
    let model = fake(good()).await;
    let (svc, _dir) = service(&model);
    let note = meeting(&svc, 1, 420);

    score_later(&svc, note);
    settled(&svc).await;
    assert_eq!(model.requests(), 0, "switched off");

    switch(&svc, true);
    let left_out = meeting(&svc, 2, 420);
    change_transcript(&svc, left_out, |t| t.left_out = true);
    let short = meeting(&svc, 3, 100);
    for id in [left_out, short, note, note] {
        score_later(&svc, id);
    }
    for _ in 0..200 {
        if transcript(&svc, note).eloquence.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(transcript(&svc, note).eloquence.is_some());
    score_later(&svc, note);
    settled(&svc).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(model.requests(), 1, "its score stands");
}

#[tokio::test]
async fn the_check_scores_twice_and_the_owner_rates_without_seeing() {
    let model = fake(good()).await;
    let (svc, _dir) = service(&model);
    let notes: Vec<NoteId> = (0..12).map(|k| meeting(&svc, k, 420)).collect();
    meeting(&svc, 50, 100);

    let view = run(&svc).await;
    assert_eq!(model.requests(), 24);
    assert_eq!(view.problem, None);
    assert_eq!(view.meetings.len(), 12, "the short one is not in it");
    assert_eq!(view.meetings[0].note_id, notes[11], "newest first");
    assert!(view.meetings.iter().all(|m| m.scored && m.own.is_none()));
    assert_eq!(view.report, None, "nothing rated yet");
    assert!(!serde_json::to_string(&view).unwrap().contains("clarity"));
    assert!(eloquence::held_back(&transcript(&svc, notes[0]), None));
    let refused = call(&svc, "score_eloquence", json!({ "noteId": notes[0] })).await.unwrap_err();
    assert!(refused.message.starts_with("this meeting is scored"), "{}", refused.message);

    // Running it again asks nothing.
    run(&svc).await;
    assert_eq!(model.requests(), 24);

    let refused = call(&svc, "trust_eloquence", json!({ "trusted": true })).await.unwrap_err();
    assert!(refused.message.contains("rated"), "{}", refused.message);

    for (k, note) in notes.iter().enumerate() {
        call(&svc, "rate_eloquence", json!({ "noteId": note, "rating": worth(k) as u8 }))
            .await
            .unwrap();
    }
    let report = view_of(&svc).await.report.expect("enough to say");
    assert!(report.passed, "{:?}", report.short_on);

    let trusted = call(&svc, "trust_eloquence", json!({ "trusted": true })).await.unwrap();
    assert_eq!(trusted["trusted"], true);
    let vault = svc.require().unwrap();
    assert!(vault.eloquence_trusted().unwrap().is_some());

    // Another model's scores are not the ones that passed.
    let mut settings = vault.meeting_settings().unwrap();
    let mut other = LLMConfig::medium();
    other.connection.base_url = Some(model.endpoint.clone());
    other.model.model = "another".into();
    settings.eloquence.model = Some(other);
    vault.save_meeting_settings(&settings).unwrap();
    assert_eq!(vault.eloquence_method().unwrap().as_deref(), Some("another/rubric.1"));
    assert_eq!(vault.eloquence_trusted().unwrap(), None);
    let view = view_of(&svc).await;
    assert!(view.meetings.iter().all(|m| !m.scored && m.own.is_some()));

    // The owner's ratings outlast a change of model.
    let view = run(&svc).await;
    assert_eq!(model.requests(), 48);
    assert!(view.report.is_some_and(|r| r.rated == 12));

    let off = call(&svc, "trust_eloquence", json!({ "trusted": false })).await.unwrap();
    assert_eq!(off["trusted"], false);
    assert_eq!(vault.meeting_settings().unwrap().eloquence.trusted, None);
}

#[tokio::test]
async fn a_meeting_already_scored_is_asked_about_once_more() {
    let model = fake(good()).await;
    let (svc, _dir) = service(&model);
    let note = meeting(&svc, 1, 420);
    call(&svc, "score_eloquence", json!({ "noteId": note })).await.unwrap();
    run(&svc).await;
    assert_eq!(model.requests(), 2);
    assert!(transcript(&svc, note).eloquence_check.is_some_and(|c| c.again.is_some()));
}

#[tokio::test]
async fn a_check_the_model_failed_says_so_and_can_be_run_again() {
    let down = Arc::new(AtomicBool::new(true));
    let is_down = down.clone();
    let model = fake(Arc::new(move |request| {
        (!is_down.load(Ordering::SeqCst)).then(|| scores(about(request), 6.0))
    }))
    .await;
    let (svc, _dir) = service(&model);
    meeting(&svc, 1, 420);
    meeting(&svc, 2, 420);

    let view = run(&svc).await;
    assert!(view.problem.is_some());
    assert!(view.meetings.iter().all(|m| !m.scored));

    down.store(false, Ordering::SeqCst);
    let view = run(&svc).await;
    assert_eq!(view.problem, None);
    assert!(view.meetings.iter().all(|m| m.scored));
}

#[tokio::test]
async fn only_a_meeting_of_the_check_can_be_rated_and_only_from_one_to_ten() {
    let model = fake(good()).await;
    let (svc, _dir) = service(&model);
    let note = meeting(&svc, 1, 420);
    let short = meeting(&svc, 2, 100);

    for (id, rating) in [(note, 0), (note, 11), (short, 5)] {
        let refused = call(&svc, "rate_eloquence", json!({ "noteId": id, "rating": rating }))
            .await
            .unwrap_err();
        assert_eq!(refused.code, codes::INVALID);
    }
    call(&svc, "rate_eloquence", json!({ "noteId": note, "rating": 7 })).await.unwrap();
    assert_eq!(view_of(&svc).await.meetings[0].own, Some(7));
    call(&svc, "rate_eloquence", json!({ "noteId": note, "rating": null })).await.unwrap();
    assert_eq!(transcript(&svc, note).eloquence_check, None);
}

#[tokio::test]
async fn a_rating_given_blind_is_fixed_once_the_score_is_there() {
    let model = fake(good()).await;
    let (svc, _dir) = service(&model);
    let note = meeting(&svc, 1, 420);
    let rate =
        |rating: Value| call(&svc, "rate_eloquence", json!({ "noteId": note, "rating": rating }));

    // With no score to see, it can be changed.
    rate(json!(3)).await.unwrap();
    rate(json!(4)).await.unwrap();
    assert!(!view_of(&svc).await.meetings[0].locked);

    call(&svc, "score_eloquence", json!({ "noteId": note })).await.unwrap();
    assert!(view_of(&svc).await.meetings[0].locked);
    for other in [json!(5), Value::Null] {
        let refused = rate(other).await.unwrap_err();
        assert!(refused.message.contains("no longer be changed"), "{}", refused.message);
    }
    rate(json!(4)).await.unwrap();
    assert_eq!(view_of(&svc).await.meetings[0].own, Some(4));
}

#[tokio::test]
async fn a_first_rating_of_a_scored_meeting_is_taken_and_then_fixed() {
    let model = fake(good()).await;
    let (svc, _dir) = service(&model);
    let note = meeting(&svc, 1, 420);
    run(&svc).await;
    assert!(!view_of(&svc).await.meetings[0].locked);

    call(&svc, "rate_eloquence", json!({ "noteId": note, "rating": 6 })).await.unwrap();
    assert!(view_of(&svc).await.meetings[0].locked);
    call(&svc, "rate_eloquence", json!({ "noteId": note, "rating": 7 })).await.unwrap_err();
    assert_eq!(transcript(&svc, note).eloquence_check.and_then(|c| c.own), Some(6));
}

#[tokio::test]
async fn a_recording_that_may_be_of_a_room_is_neither_sent_nor_counted() {
    let model = fake(good()).await;
    let (svc, _dir) = service(&model);
    let note = meeting(&svc, 1, 420);
    call(&svc, "score_eloquence", json!({ "noteId": note })).await.unwrap();

    // The other voice turns out to have said nothing.
    change_transcript(&svc, note, |t| t.segments.retain(|s| s.speaker == 0));
    assert_eq!(transcript(&svc, note).eloquence, None, "its score went with it");
    switch(&svc, true);
    score_later(&svc, note);
    settled(&svc).await;
    let refused = call(&svc, "score_eloquence", json!({ "noteId": note })).await.unwrap_err();
    assert!(refused.message.contains("in a room"), "{}", refused.message);
    assert!(view_of(&svc).await.meetings.is_empty());
    assert_eq!(model.requests(), 1);
}

#[tokio::test]
async fn switching_scoring_off_stops_a_check_from_sending_more() {
    let turned_off: Arc<Mutex<Option<Arc<Service>>>> = Arc::default();
    let during = turned_off.clone();
    let model = fake(Arc::new(move |request| {
        if let Some(svc) = during.lock().unwrap().take() {
            switch(&svc, false);
        }
        Some(scores(about(request), 6.0))
    }))
    .await;
    let (svc, _dir) = service(&model);
    meeting(&svc, 1, 420);
    meeting(&svc, 2, 420);

    let refused = call(&svc, "start_eloquence_check", json!({})).await.unwrap_err();
    assert!(refused.message.contains("switched off"), "{}", refused.message);

    *turned_off.lock().unwrap() = Some(svc.clone());
    switch(&svc, true);
    call(&svc, "start_eloquence_check", json!({})).await.unwrap();
    for _ in 0..600 {
        if !view_of(&svc).await.running {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!view_of(&svc).await.running);
    assert_eq!(model.requests(), 2, "the meeting in flight finishes, and no other is sent");
}
