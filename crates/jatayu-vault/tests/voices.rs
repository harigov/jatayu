//! Deleting voices takes them out of past meetings too, those in Recently
//! deleted included. Names and what was said stay.

mod support;
use support::vault;

use jatayu_core::id::{TranscriptId, VoiceprintId};
use jatayu_core::meeting::{Attribution, Speaker, Transcript, Voiceprint};
use jatayu_core::{Note, Vault};

fn voice(vault: &Vault, name: &str) -> VoiceprintId {
    let now = jiff::Timestamp::now();
    let voice = Voiceprint {
        id: VoiceprintId::new(),
        name: name.into(),
        email: None,
        is_owner: false,
        model: "v1".into(),
        centroids: vec![vec![1.0, 0.0]],
        samples: 1,
        voice_sample: None,
        created_at: now,
        updated_at: now,
    };
    vault.save_voiceprint(&voice).unwrap();
    voice.id
}

fn speaker(key: u16, label: &str, voiceprint_id: Option<VoiceprintId>) -> Speaker {
    Speaker {
        key,
        label: label.into(),
        email: None,
        voiceprint_id,
        how: Attribution::Unknown,
        centroid: vec![1.0, 0.0],
        embedding_model: "v1".into(),
    }
}

/// A meeting's note and transcript with these speakers.
fn meeting(vault: &Vault, speakers: Vec<Speaker>) -> Note {
    let note = Note::new("Weekly sync");
    vault.save_note(&note, None).unwrap();
    let now = jiff::Timestamp::now();
    vault
        .save_transcript(&Transcript {
            id: TranscriptId::new(),
            note_id: note.id,
            recording_id: None,
            language: None,
            backend: "local:test".into(),
            speakers,
            segments: Vec::new(),
            room: false,
            parts: Vec::new(),
            eloquence: None,
            eloquence_check: None,
            left_out: false,
            created_at: now,
            updated_at: now,
        })
        .unwrap();
    note
}

/// Each speaker's name, and whether a voice is kept beside it.
fn kept(vault: &Vault, note: &Note) -> Vec<(String, bool)> {
    vault
        .transcript_for_note(note.id)
        .unwrap()
        .unwrap()
        .speakers
        .into_iter()
        .map(|s| (s.label, !s.centroid.is_empty() || !s.embedding_model.is_empty()))
        .collect()
}

#[test]
fn deleting_one_voice_forgets_it_in_past_meetings_and_no_other() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let petra = voice(&vault, "Petra");
    let sam = voice(&vault, "Sam");
    let note = meeting(
        &vault,
        vec![
            speaker(0, "Petra", Some(petra)),
            speaker(1, "Sam", Some(sam)),
            speaker(2, "Unknown 1", None),
        ],
    );

    vault.delete_voiceprint(petra).unwrap();
    assert_eq!(
        kept(&vault, &note),
        [("Petra".into(), false), ("Sam".into(), true), ("Unknown 1".into(), true)]
    );
}

#[test]
fn deleting_all_voices_forgets_them_in_deleted_meetings_too() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let here = meeting(&vault, vec![speaker(0, "Unknown 1", None)]);
    let gone = meeting(&vault, vec![speaker(0, "Petra", None)]);
    vault.delete_note(gone.id).unwrap();

    vault.delete_all_voiceprints().unwrap();
    assert_eq!(kept(&vault, &here), [("Unknown 1".into(), false)]);
    let entry = vault.trashed().unwrap().remove(0);
    vault.restore_trashed(entry.id).unwrap();
    assert_eq!(kept(&vault, &gone), [("Petra".into(), false)]);
}
