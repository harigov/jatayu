//! Feedback through its commands against a real vault: the view on a fresh
//! vault (off), what they are working on and its limit, the person's answer
//! to a note the assistant offered, and a meeting note with no transcript.

#[allow(dead_code)]
mod support;

use std::sync::Arc;

use jatayu_core::agent::growth::{GrowthSource, NoteDraft};
use jatayu_core::meeting::parts::{MicHeard, TranscriptPart};
use jatayu_core::meeting::{Attribution, Recording, Segment, Speaker, Stage, Transcript};
use jatayu_core::{AgentSettings, NoteId, TranscriptId};
use jatayu_service::{Ctx, Service};
use serde_json::{Value, json};

async fn call(svc: &Arc<Service>, name: &str, args: Value) -> Value {
    svc.call(Ctx::local(), name, args).await.unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// Switch the assistant on and dreaming, which is what feedback needs.
fn on(svc: &Arc<Service>) {
    let vault = svc.get().unwrap();
    let settings = AgentSettings {
        enabled: true,
        dreaming: true,
        timezone: Some("UTC".into()),
        ..Default::default()
    };
    vault.save_agent_settings(&settings).unwrap();
}

/// Offer a note the way the nightly dream does, and answer its id.
fn offer(svc: &Arc<Service>) -> String {
    let vault = svc.get().unwrap();
    let settings = vault.agent_settings().unwrap();
    let today = jatayu_core::agent::proactive::owner_day(svc.now(), &settings.zone());
    let at = svc.now();
    let (_, note) = vault
        .update_assistant_book(|book| {
            book.growth.offer(
                NoteDraft {
                    source: GrowthSource::Life,
                    theme: "short replies".into(),
                    observation: "Your last five replies ran long.".into(),
                    suggestion: "Try three lines in the next one.".into(),
                    about: None,
                    focus: None,
                    check_days: None,
                    send_check: None,
                },
                &settings.growth,
                today,
                at,
            )
        })
        .unwrap();
    note.id
}

#[tokio::test]
async fn a_fresh_vault_has_feedback_off_and_nothing_to_show() {
    let (svc, _dir) = support::vault::service(None);
    let view = call(&svc, "growth", json!({})).await;
    assert_eq!(view["on"], json!(false), "{view}");
    assert!(view["current"].is_null(), "{view}");
    assert_eq!(view["focus"], json!([]));
}

#[tokio::test]
async fn what_they_are_working_on_round_trips_and_is_limited_to_five() {
    let (svc, _dir) = support::vault::service(None);
    on(&svc);
    let saved = call(
        &svc,
        "save_growth_focus",
        json!({ "focus": ["Shorter replies", "  ", "Listen more in meetings"] }),
    )
    .await;
    let texts: Vec<&str> =
        saved.as_array().unwrap().iter().map(|f| f["text"].as_str().unwrap()).collect();
    assert_eq!(texts, ["Shorter replies", "Listen more in meetings"], "blank lines dropped");

    let view = call(&svc, "growth", json!({})).await;
    assert_eq!(view["on"], json!(true), "{view}");
    assert_eq!(view["focus"].as_array().unwrap().len(), 2);

    let err = svc
        .call(Ctx::local(), "save_growth_focus", json!({ "focus": ["a", "b", "c", "d", "e", "f"] }))
        .await
        .expect_err("six is over the limit");
    assert!(err.message.contains("at most 5"), "{err:?}");
    let still = call(&svc, "growth", json!({})).await;
    assert_eq!(still["focus"].as_array().unwrap().len(), 2, "a refusal changes nothing");
}

#[tokio::test]
async fn an_answer_to_an_offered_note_is_kept_and_sets_the_look_back() {
    let (svc, _dir) = support::vault::service(None);
    on(&svc);
    let id = offer(&svc);

    let view = call(&svc, "growth", json!({})).await;
    assert_eq!(view["current"]["id"], json!(id), "{view}");

    let view = call(&svc, "respond_growth_note", json!({ "id": id, "response": "try" })).await;
    assert!(view["current"].is_null(), "answered, so no longer waiting: {view}");
    let trying = view["trying"].as_array().unwrap();
    assert_eq!(trying.len(), 1, "{view}");
    assert_eq!(trying[0]["id"], json!(id));
    assert!(!trying[0]["checkOn"].is_null(), "a look back is set: {view}");
}

#[tokio::test]
async fn a_meeting_note_without_a_transcript_has_no_talk_stats() {
    let (svc, _dir) = support::vault::service(None);
    let note = call(&svc, "new_note", json!({})).await;
    let id = note["id"].clone();
    let stats = call(&svc, "talk_stats", json!({ "noteId": id })).await;
    assert!(stats.is_null(), "{stats}");
    let voices = call(&svc, "meeting_voices", json!({ "noteId": id })).await;
    assert_eq!(voices, json!([]));
}

/// A recorded meeting of two people, the person at `level_db` on the
/// microphone `mic`; answers with its note's id.
async fn met(svc: &Arc<Service>, level_db: f32, mic: Option<&str>) -> Value {
    let note = call(svc, "new_note", json!({})).await;
    let note_id: NoteId = serde_json::from_value(note["id"].clone()).unwrap();
    let vault = svc.get().unwrap();
    let mut recording = Recording::new("Sync", None, vault.meeting_template(None).id);
    recording.stage = Stage::Done;
    recording.note_id = Some(note_id);
    vault.save_recording(&recording).unwrap();

    let speaker = |key: u16, how: Attribution| Speaker {
        key,
        label: format!("S{key}"),
        email: None,
        voiceprint_id: None,
        how,
        centroid: vec![1.0],
        embedding_model: String::new(),
    };
    let line = |i: u64, speaker: u16, level_db: f32| Segment {
        start_ms: i * 30_000,
        end_ms: i * 30_000 + 25_000,
        speaker,
        text: vec!["word"; 60].join(" "),
        level_db: Some(level_db),
        pitch: None,
    };
    let now = jiff::Timestamp::now();
    // In the order they were met, so that "newest" means something.
    let part = TranscriptPart {
        recording_id: Some(recording.id),
        offset_ms: 0,
        started_at: now,
        ended_at: Some(now),
        tz: "UTC".into(),
        is_final: true,
        in_room: false,
        recogniser: "test".into(),
        call_app: None,
        machine: None,
        invited: None,
        series: None,
        mic: mic.map(|name| MicHeard::Named { name: name.into() }),
        mic_speech: None,
        system_speech: None,
    };
    let lines = [0, 1, 2].map(|i| line(i, 0, level_db));
    let theirs = [3, 4, 5].map(|i| line(i, 1, -35.0));
    vault
        .save_transcript(&Transcript {
            id: TranscriptId::new(),
            note_id,
            recording_id: Some(recording.id),
            language: None,
            backend: "test".into(),
            speakers: vec![speaker(0, Attribution::Owner), speaker(1, Attribution::Unknown)],
            segments: lines.into_iter().chain(theirs).collect(),
            room: false,
            parts: vec![part],
            eloquence: None,
            eloquence_check: None,
            left_out: false,
            created_at: now,
            updated_at: now,
        })
        .unwrap();
    note["id"].clone()
}

#[tokio::test]
async fn the_persons_usual_level_comes_from_their_other_meetings_on_that_microphone() {
    let (svc, _dir) = support::vault::service(None);
    let headset = Some("Headset");
    let id = met(&svc, -10.0, headset).await;
    met(&svc, -20.0, headset).await;
    met(&svc, -30.0, headset).await;
    // Another microphone, and one nobody knows, are no part of it.
    met(&svc, -50.0, Some("Built in")).await;
    met(&svc, -55.0, None).await;
    let voices = call(&svc, "meeting_voices", json!({ "noteId": id })).await;
    assert!(voices[0]["level"]["usualDb"].is_null(), "two others are too few: {voices}");

    met(&svc, -40.0, headset).await;
    let voices = call(&svc, "meeting_voices", json!({ "noteId": id })).await;
    assert_eq!(voices[0]["you"], json!(true), "{voices}");
    assert_eq!(voices[0]["share"], json!(0.5));
    assert_eq!(voices[0]["pace"], json!(144.0), "{voices}");
    assert_eq!(voices[0]["level"]["medianDb"], json!(-10.0));
    assert_eq!(voices[0]["level"]["usualDb"], json!(-30.0), "this one is left out: {voices}");
    assert!(voices[1]["level"]["usualDb"].is_null(), "{voices}");

    let unknown = met(&svc, -10.0, None).await;
    let voices = call(&svc, "meeting_voices", json!({ "noteId": unknown })).await;
    assert!(voices[0]["level"]["usualDb"].is_null(), "{voices}");
}

#[tokio::test]
async fn a_meeting_shows_its_figures_and_can_be_left_out_and_let_back() {
    let (svc, _dir) = support::vault::service(None);
    let id = met(&svc, -20.0, Some("Headset")).await;
    let shown = call(&svc, "meeting_speaking", json!({ "noteId": id })).await;
    assert_eq!(shown["observation"]["values"]["meetings.pace"]["value"], json!(144.0), "{shown}");
    assert!(shown["whyNone"].is_null());
    assert_eq!((&shown["leftOut"], &shown["scoring"]), (&json!(false), &json!(false)));

    let shown = call(&svc, "leave_meeting_out", json!({ "noteId": id, "out": true })).await;
    assert!(shown["observation"].is_null(), "{shown}");
    assert_eq!(shown["whyNone"], json!("You left this meeting out."));
    assert_eq!(shown["leftOut"], json!(true));

    let shown = call(&svc, "leave_meeting_out", json!({ "noteId": id, "out": false })).await;
    assert!(shown["observation"].is_object(), "{shown}");

    let other = call(&svc, "new_note", json!({})).await;
    let none = call(&svc, "meeting_speaking", json!({ "noteId": other["id"] })).await;
    assert!(none.is_null(), "{none}");
}

#[tokio::test]
async fn naming_yourself_does_not_make_you_somebody_else() {
    let (svc, _dir) = support::vault::service(None);
    let vault = svc.get().unwrap();
    vault
        .save_profile(&jatayu_core::Profile { first_name: "Sam".into(), ..Default::default() })
        .unwrap();
    let id = met(&svc, -20.0, None).await;
    let named =
        call(&svc, "name_speaker", json!({ "noteId": id, "speakerKey": 0, "name": "Sam" })).await;
    assert_eq!(named["speakers"][0]["how"]["type"], json!("owner"), "{named}");
    assert_eq!(named["speakers"][0]["label"], json!("Sam"));
    assert!(named["speakers"][1].get("centroid").is_none_or(|c| c == &json!([])), "{named}");
    let shown = call(&svc, "meeting_speaking", json!({ "noteId": id })).await;
    assert!(shown["observation"].is_object(), "{shown}");

    // It was somebody else at the microphone: none of it was theirs.
    let named =
        call(&svc, "name_speaker", json!({ "noteId": id, "speakerKey": 0, "name": "Dana" })).await;
    assert_eq!(named["speakers"][0]["how"]["type"], json!("named"), "{named}");
    let shown = call(&svc, "meeting_speaking", json!({ "noteId": id })).await;
    assert!(shown["observation"].is_null(), "{shown}");
}

#[tokio::test]
async fn the_scheduler_works_out_meetings_from_before() {
    let (svc, _dir) = support::vault::service(None);
    let id = met(&svc, -20.0, None).await;
    let vault = svc.get().unwrap();
    let note_id: NoteId = serde_json::from_value(id.clone()).unwrap();
    // As it was saved before parts were kept: no figures, then or now.
    let mut transcript = vault.transcript_for_note(note_id).unwrap().unwrap();
    vault.delete_transcript(transcript.id).unwrap();
    transcript.parts.clear();
    vault.save_transcript(&transcript).unwrap();
    let shown = call(&svc, "meeting_speaking", json!({ "noteId": id })).await;
    assert_eq!(shown["whyNone"], json!("It has not been worked out yet."), "{shown}");

    jatayu_service::scheduler::tick(&svc).await;
    for _ in 0..200 {
        let shown = call(&svc, "meeting_speaking", json!({ "noteId": id })).await;
        if shown["observation"].is_object() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("the pass never wrote the figures");
}

#[tokio::test]
async fn feedback_settings_have_a_save_of_their_own_that_a_whole_save_leaves_alone() {
    let (svc, _dir) = support::vault::service(None);
    on(&svc);
    let stored = call(
        &svc,
        "save_growth_settings",
        json!({ "settings": { "cadence": "off", "sources": { "journal": true } } }),
    )
    .await;
    assert_eq!(stored["growth"]["cadence"], "off");
    assert_eq!(stored["growth"]["sources"]["journal"], true);
    assert_eq!(stored["growth"]["sources"]["mail"], true, "an unnamed source keeps its default");

    // A pane opened before that change saves the rest whole, carrying its
    // older copy of feedback's settings: what was stored stands.
    let mut older = stored.clone();
    older["growth"] = json!({ "cadence": "daily" });
    older["instructions"] = json!("Be brief.");
    let saved = call(&svc, "save_agent_settings", json!({ "settings": older })).await;
    assert_eq!(saved["instructions"], "Be brief.");
    assert_eq!(saved["growth"]["cadence"], "off", "not put back by a whole save");
    assert_eq!(call(&svc, "growth", json!({})).await["on"], false);
}
