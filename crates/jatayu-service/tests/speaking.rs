//! How the owner spoke in one meeting, through the commands a window calls:
//! what is answered, what is kept back, and what is announced.

use std::sync::{Arc, Mutex};

use jatayu_core::Vault;
use jatayu_core::id::TranscriptId;
use jatayu_core::meeting::eloquence::{AreaScore, Eloquence, judged_from};
use jatayu_core::meeting::parts::TranscriptPart;
use jatayu_core::meeting::pitch::PitchHistogram;
use jatayu_core::meeting::{Attribution, Segment, Speaker, Transcript};
use jatayu_core::note::Note;
use jatayu_service::Service;
use jatayu_service::ctx::{Caller, Ctx, Scope};
use jatayu_service::events::{Change, EventSink, Kind};
use serde_json::{Value, json};

#[allow(dead_code)]
mod support;

#[derive(Default)]
struct Heard(Mutex<Vec<Kind>>);

impl EventSink for Heard {
    fn changed(&self, change: Change) {
        self.0.lock().unwrap().push(change.kind);
    }
}

impl Heard {
    fn take(&self) -> Vec<Kind> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

/// A finished meeting of three lines of the owner's and one of somebody
/// else's, or of nobody else's.
fn meeting(vault: &Vault, others: bool) -> Transcript {
    let note = Note::new("Sync");
    vault.save_note(&note, None).unwrap();
    let speaker = |key: u16, how| Speaker {
        key,
        label: format!("S{key}"),
        email: None,
        voiceprint_id: None,
        how,
        centroid: vec![0.5; 4],
        embedding_model: "test".into(),
    };
    let line = |i: u64, speaker: u16| Segment {
        start_ms: i * 60_000,
        end_ms: i * 60_000 + 30_000,
        speaker,
        text: vec!["word"; 70].join(" "),
        level_db: Some(-20.0),
        pitch: Some(PitchHistogram { lowest: 40, counts: vec![9, 30, 9] }),
    };
    let then = "2026-06-01T09:00:00Z".parse().unwrap();
    let mut t = Transcript {
        id: TranscriptId::new(),
        note_id: note.id,
        recording_id: None,
        language: None,
        backend: "local:test".into(),
        speakers: vec![speaker(0, Attribution::Owner)],
        segments: vec![line(0, 0), line(1, 0), line(2, 0)],
        room: false,
        parts: vec![TranscriptPart {
            recording_id: None,
            offset_ms: 0,
            started_at: then,
            ended_at: None,
            tz: "UTC".into(),
            is_final: true,
            in_room: false,
            recogniser: "local:test".into(),
            call_app: None,
            machine: None,
            invited: None,
            series: None,
            mic: None,
            mic_speech: None,
            system_speech: None,
        }],
        eloquence: None,
        eloquence_check: None,
        left_out: false,
        created_at: then,
        updated_at: then,
    };
    if others {
        t.speakers.push(speaker(1, Attribution::Unknown));
        t.segments.push(line(3, 1));
    }
    vault.save_transcript(&t).unwrap();
    t
}

fn heard() -> (Arc<Service>, Arc<Heard>, tempfile::TempDir) {
    let (svc, dir) = support::vault::service(None);
    let heard = Arc::new(Heard::default());
    svc.set_events(heard.clone());
    (svc, heard, dir)
}

async fn call(svc: &Arc<Service>, name: &str, args: Value) -> Value {
    svc.call(Ctx::local(), name, args).await.unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[tokio::test]
async fn a_meeting_left_out_loses_its_figures_and_both_changes_are_announced() {
    let (svc, heard, _dir) = heard();
    let t = meeting(&svc.require().unwrap(), true);
    let note = json!({ "noteId": t.note_id });

    let before = call(&svc, "meeting_speaking", note).await;
    assert!(before["observation"]["values"]["meetings.pace"]["value"].is_number(), "{before}");
    assert_eq!(before["whyNone"], Value::Null);
    heard.take();

    let out = call(&svc, "leave_meeting_out", json!({ "noteId": t.note_id, "out": true })).await;
    assert_eq!(out["observation"], Value::Null);
    assert_eq!(out["leftOut"], true);
    assert_ne!(out["whyNone"], Value::Null);
    let kinds = heard.take();
    assert!(kinds.contains(&Kind::Observation) && kinds.contains(&Kind::Transcript), "{kinds:?}");

    call(&svc, "leave_meeting_out", json!({ "noteId": t.note_id, "out": true })).await;
    assert!(!heard.take().contains(&Kind::Observation), "nothing changed the second time");

    let back = call(&svc, "leave_meeting_out", json!({ "noteId": t.note_id, "out": false })).await;
    assert_eq!(back["observation"]["values"], before["observation"]["values"]);
}

#[tokio::test]
async fn a_recording_that_may_be_of_a_room_says_why_it_has_none() {
    let (svc, _heard, _dir) = heard();
    let t = meeting(&svc.require().unwrap(), false);
    let spoke = call(&svc, "meeting_speaking", json!({ "noteId": t.note_id })).await;
    assert_eq!(spoke["observation"], Value::Null);
    let why = spoke["whyNone"].as_str().unwrap();
    assert!(why.starts_with("Nobody else was invited"), "{why}");
}

#[tokio::test]
async fn a_window_is_sent_neither_the_sound_nor_a_score_still_to_be_rated() {
    let (svc, _heard, _dir) = heard();
    let vault = svc.require().unwrap();
    let mut t = meeting(&vault, true);
    let area = AreaScore { score: 6.0, quote: "word word".into(), why: String::new() };
    t.eloquence = Some(Eloquence {
        clarity: area.clone(),
        concision: area.clone(),
        structure: area.clone(),
        wording: area,
        suggestion: String::new(),
        model: "test".into(),
        rubric: 1,
        judged_from: judged_from(&t),
        judged_at: t.created_at,
    });
    vault.save_transcript(&t).unwrap();
    let note = json!({ "noteId": t.note_id });

    let sent = call(&svc, "get_transcript", note.clone()).await;
    assert_eq!(sent["eloquence"], Value::Null, "{sent}");
    assert_eq!(sent["segments"][0]["pitch"], Value::Null);
    let spoke = call(&svc, "meeting_speaking", note.clone()).await;
    assert_eq!((&spoke["eloquence"], &spoke["rateFirst"]), (&Value::Null, &json!(true)));
    assert!(!spoke.to_string().contains("eloquence.overall"), "{spoke}");

    call(&svc, "rate_eloquence", json!({ "noteId": t.note_id, "rating": 7 })).await;
    let sent = call(&svc, "get_transcript", note.clone()).await;
    assert_eq!(sent["eloquence"]["clarity"]["score"], 6.0);
    assert_eq!(call(&svc, "meeting_speaking", note).await["rateFirst"], false);
}

#[tokio::test]
async fn a_point_leads_to_its_note_until_the_note_is_deleted() {
    let (svc, heard, _dir) = heard();
    let t = meeting(&svc.require().unwrap(), true);
    let of = json!({ "id": t.id });
    assert_eq!(call(&svc, "transcript_note", of.clone()).await, json!(t.note_id));

    heard.take();
    call(&svc, "delete_note", json!({ "id": t.note_id })).await;
    assert!(heard.take().contains(&Kind::Observation), "its figures went with it");
    assert_eq!(call(&svc, "transcript_note", of).await, Value::Null);

    let trash = call(&svc, "list_trash", json!({})).await;
    call(&svc, "restore_trash", json!({ "id": trash[0]["id"] })).await;
    assert!(heard.take().contains(&Kind::Observation), "and came back with it");
    let spoke = call(&svc, "meeting_speaking", json!({ "noteId": t.note_id })).await;
    assert_ne!(spoke["observation"], Value::Null);
}

#[tokio::test]
async fn trackers_alone_do_not_open_a_meeting() {
    let (svc, _heard, _dir) = heard();
    let t = meeting(&svc.require().unwrap(), true);
    let ctx = Ctx {
        caller: Caller::Device("a-client".into()),
        scopes: vec![Scope::Trackers, Scope::Notes],
        ..Ctx::local()
    };
    for (name, args) in [
        ("meeting_speaking", json!({ "noteId": t.note_id })),
        ("leave_meeting_out", json!({ "noteId": t.note_id, "out": true })),
        ("transcript_note", json!({ "id": t.id })),
    ] {
        let refused = svc.call(ctx.clone(), name, args).await.expect_err(name);
        assert_eq!(refused.code, "forbidden", "{name}");
    }
}
