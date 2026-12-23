//! How the owner spoke, as the vault keeps it: written and removed with the
//! transcript it is made from, brought back with a restored note, and worked
//! out for meetings recorded before there was anything to keep.

mod support;
use support::vault;

use jatayu_core::id::{NoteId, TranscriptId};
use jatayu_core::measure::{Access, Observation, ObservationQuery, meetings};
use jatayu_core::meeting::eloquence::{AreaScore, Eloquence, EloquenceCheck};
use jatayu_core::meeting::parts::TranscriptPart;
use jatayu_core::meeting::{Attribution, Recording, Segment, Speaker, Stage, Transcript, speaking};
use jatayu_core::{Note, TemplateId, Vault};
use jiff::Timestamp;

fn observations(v: &Vault) -> Vec<Observation> {
    v.observations(&Access::everything(), &ObservationQuery::default()).unwrap()
}

/// A note with a call kept beside it, the owner speaking for a minute and a
/// half, as one recorded before parts were kept.
fn legacy(v: &Vault) -> Transcript {
    let note = Note::new("Sync");
    v.save_note(&note, None).unwrap();
    let speaker = |key: u16, how: Attribution| Speaker {
        key,
        label: format!("S{key}"),
        email: None,
        voiceprint_id: None,
        how,
        centroid: Vec::new(),
        embedding_model: String::new(),
    };
    let line = |i: u64, speaker: u16| Segment {
        start_ms: i * 60_000,
        end_ms: i * 60_000 + 30_000,
        speaker,
        text: vec!["word"; 70].join(" "),
        level_db: Some(-20.0),
        pitch: None,
    };
    let then: Timestamp = "2026-06-01T09:00:00Z".parse().unwrap();
    Transcript {
        id: TranscriptId::new(),
        note_id: note.id,
        recording_id: None,
        language: None,
        backend: "local:test".into(),
        speakers: vec![speaker(0, Attribution::Owner), speaker(1, Attribution::Unknown)],
        segments: vec![line(0, 0), line(1, 0), line(2, 0), line(3, 1)],
        room: false,
        parts: Vec::new(),
        eloquence: None,
        eloquence_check: None,
        left_out: false,
        created_at: then,
        updated_at: then,
    }
}

fn finished(mut t: Transcript) -> Transcript {
    t.parts = vec![TranscriptPart {
        recording_id: None,
        offset_ms: 0,
        started_at: t.created_at,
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
    }];
    t
}

fn recorded(v: &Vault, note: NoteId, stage: Stage) -> Recording {
    let mut r = Recording::new("Sync", None, TemplateId::new());
    r.note_id = Some(note);
    r.stage = stage;
    r.started_at = "2026-06-01T08:00:00Z".parse().unwrap();
    r.ended_at = Some("2026-06-01T08:05:00Z".parse().unwrap());
    r.app = Some("Zoom".into());
    v.save_recording(&r).unwrap();
    r
}

#[test]
fn the_figures_are_written_and_removed_with_their_transcript() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mut t = finished(legacy(&v));
    v.save_transcript(&t).unwrap();
    assert_eq!(observations(&v).len(), 1);

    // A voice named, and there is no longer enough of the owner.
    t.segments[0].speaker = 1;
    t.segments[1].speaker = 1;
    v.save_transcript(&t).unwrap();
    assert_eq!(observations(&v), []);

    t.segments[0].speaker = 0;
    t.segments[1].speaker = 0;
    v.save_transcript(&t).unwrap();
    v.delete_transcript(t.id).unwrap();
    assert_eq!(observations(&v), []);
}

/// How many meetings a pass over all of them changes.
fn pass(v: &Vault) -> usize {
    let past = v.project_past_meetings(None, 100).unwrap();
    assert_eq!(past.next, None);
    past.done
}

#[test]
fn a_meeting_left_out_has_no_figures_until_it_is_let_back() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let t = finished(legacy(&v));
    v.save_transcript(&t).unwrap();
    let now: Timestamp = "2026-12-22T10:00:00Z".parse().unwrap();

    assert!(v.leave_meeting_out(t.note_id, true, now).unwrap());
    assert!(!v.leave_meeting_out(t.note_id, true, now).unwrap(), "already so");
    assert_eq!(observations(&v), []);
    assert!(v.transcript(t.id).unwrap().left_out);
    assert_eq!(pass(&v), 0, "and the pass leaves it out");

    assert!(v.leave_meeting_out(t.note_id, false, now).unwrap());
    assert_eq!(observations(&v)[0].origin_updated_at, now);
}

#[test]
fn a_deleted_note_takes_its_figures_and_brings_them_back() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let t = finished(legacy(&v));
    v.save_transcript(&t).unwrap();
    let before = observations(&v);
    v.delete_note(t.note_id).unwrap();
    assert_eq!(observations(&v), []);

    let kept = v.trashed().unwrap();
    v.restore_trashed(kept[0].id).unwrap();
    assert_eq!(observations(&v), before);
}

#[test]
fn a_score_of_lines_that_have_changed_is_dropped_on_saving() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mut t = finished(legacy(&v));
    let area = AreaScore { score: 6.0, quote: "word".into(), why: String::new() };
    t.eloquence = Some(Eloquence {
        clarity: area.clone(),
        concision: area.clone(),
        structure: area.clone(),
        wording: area,
        suggestion: String::new(),
        model: "test".into(),
        rubric: 1,
        judged_from: jatayu_core::meeting::eloquence::judged_from(&t),
        judged_at: t.created_at,
    });
    t.eloquence_check = Some(EloquenceCheck { again: Some([6.0; 4]), own: Some(7), seen: false });
    v.save_transcript(&t).unwrap();
    assert!(v.transcript(t.id).unwrap().eloquence.is_some());

    t.segments[0].text.push_str(" more");
    v.save_transcript(&t).unwrap();
    let kept = v.transcript(t.id).unwrap();
    assert!(kept.eloquence.is_none());
    // The mark stays, and cannot be changed now that its score was seen.
    let check = EloquenceCheck { again: None, own: Some(7), seen: true };
    assert_eq!(kept.eloquence_check, Some(check));
    assert!(jatayu_core::meeting::eloquence::rating_locked(&kept));
}

#[test]
fn meetings_from_before_are_worked_out_once() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mut saved = Vec::new();
    for _ in 0..3 {
        let t = legacy(&v);
        v.save_transcript(&t).unwrap();
        saved.push(t);
    }
    assert_eq!(observations(&v), [], "nothing says these are finished");
    let recording = recorded(&v, saved[0].note_id, Stage::Done);

    let bite = v.project_past_meetings(None, 2).unwrap();
    assert_eq!((bite.done, bite.next), (2, Some(saved[1].id)), "a bite at a time");
    let rest = v.project_past_meetings(bite.next, 2).unwrap();
    assert_eq!((rest.done, rest.next), (1, None));
    assert_eq!(pass(&v), 0);
    assert_eq!(observations(&v).len(), 3);

    let first = v.transcript(saved[0].id).unwrap();
    assert_eq!(first.updated_at, saved[0].updated_at);
    let part = &first.parts[0];
    assert_eq!(part.recording_id, Some(recording.id));
    assert_eq!((part.started_at, part.ended_at), (recording.started_at, recording.ended_at));
    assert_eq!(part.call_app.as_deref(), Some("Zoom"));
    assert!(part.is_final && part.mic_speech.is_none());

    // With no recording left, from the transcript itself.
    let second = v.transcript(saved[1].id).unwrap();
    assert_eq!(second.parts[0].recording_id, None);
    assert_eq!(second.parts[0].started_at, saved[1].created_at);
    assert_eq!(second.parts[0].ended_at, Some("2026-06-01T09:03:30Z".parse().unwrap()));
    let o = observations(&v).into_iter().find(|o| o.origin.id == second.id.to_string()).unwrap();
    assert_eq!(o.values[meetings::PACE].method, speaking::PACE_LINES);
}

#[test]
fn a_meeting_still_being_written_up_is_left_to_the_pipeline() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let t = legacy(&v);
    v.save_transcript(&t).unwrap();
    let mut recording = recorded(&v, t.note_id, Stage::Summarising);
    assert_eq!(pass(&v), 0);
    assert!(v.transcript(t.id).unwrap().parts.is_empty());

    // Just failed: it may yet be tried again.
    recording.stage = Stage::Failed { reason: "no".into(), at: Box::new(Stage::Summarising) };
    recording.updated_at = Timestamp::now();
    v.save_recording(&recording).unwrap();
    assert_eq!(pass(&v), 0);

    recording.updated_at = "2026-06-01T09:00:00Z".parse().unwrap();
    v.save_recording(&recording).unwrap();
    assert_eq!(pass(&v), 1);
}

#[test]
fn an_older_versions_figures_are_worked_out_again_and_a_newer_versions_work_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let t = finished(legacy(&v));
    v.save_transcript(&t).unwrap();
    let mine = observations(&v)[0].clone();

    // What an older build of this would have left behind.
    v.put_observation(&Observation { projector: 0, ..mine.clone() }).unwrap();
    assert_eq!(pass(&v), 1);
    assert_eq!(observations(&v), std::slice::from_ref(&mine));

    let newer = Observation {
        projector: speaking::PROJECTOR + 1,
        origin_updated_at: "2026-01-01T00:00:00Z".parse().unwrap(),
        ..mine
    };
    v.put_observation(&newer).unwrap();
    assert_eq!(pass(&v), 0);
    assert_eq!(observations(&v), [newer]);
}

#[test]
fn a_rejoin_thrown_away_leaves_the_score_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mut t = finished(legacy(&v));
    let area = AreaScore { score: 6.0, quote: "word".into(), why: String::new() };
    t.eloquence = Some(Eloquence {
        clarity: area.clone(),
        concision: area.clone(),
        structure: area.clone(),
        wording: area,
        suggestion: String::new(),
        model: "test".into(),
        rubric: 1,
        judged_from: jatayu_core::meeting::eloquence::judged_from(&t),
        judged_at: t.created_at,
    });
    v.save_transcript(&t).unwrap();
    let before = observations(&v);

    let mut rejoined = t.clone();
    rejoined.parts.push(TranscriptPart {
        offset_ms: 600_000,
        is_final: false,
        ..t.parts[0].clone()
    });
    rejoined.segments.push(Segment { start_ms: 600_000, end_ms: 630_000, ..t.segments[0].clone() });
    v.save_transcript(&rejoined).unwrap();
    assert_eq!(v.transcript(t.id).unwrap().eloquence, t.eloquence);

    v.save_transcript(&t).unwrap();
    assert_eq!(v.transcript(t.id).unwrap().eloquence, t.eloquence);
    assert_eq!(observations(&v), before);

    // Written up for good, the new lines are what a score has to be of.
    rejoined.parts[1].is_final = true;
    v.save_transcript(&rejoined).unwrap();
    assert_eq!(v.transcript(t.id).unwrap().eloquence, None);
}

#[test]
fn figures_that_will_not_read_do_not_stop_the_pass() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let bad = finished(legacy(&v));
    v.save_transcript(&bad).unwrap();
    // A number that is written as `null`, and so cannot be read back.
    let mut unreadable = observations(&v)[0].clone();
    unreadable.values.values_mut().for_each(|value| value.value = f64::NAN);
    v.put_observation(&unreadable).unwrap();
    let after = legacy(&v);
    v.save_transcript(&after).unwrap();
    recorded(&v, after.note_id, Stage::Done);

    assert_eq!(pass(&v), 1);
    assert_eq!(observations(&v).len(), 1, "the one after it was worked out");
}
