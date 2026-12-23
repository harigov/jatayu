//! Measured numbers and the trackers that follow them, out of a vault and back
//! into another.

use jatayu_core::measure::{
    Circumstance, Observation, ObservationQuery, ObservedValue, Only, Origin, Projection, context,
};
use jatayu_core::meeting::Transcript;
use jatayu_core::store::JournalStore;
use jatayu_core::tracker::{Tracker, TrackerKind, TrackerSource};
use jatayu_core::{NoteId, TranscriptId, Vault, VaultConfig};
use jatayu_transfer::{Mode, Options, Report, zip};
use serde_json::json;
use std::collections::BTreeMap;

fn vault(dir: &std::path::Path) -> Vault {
    jatayu_vault::create(
        dir,
        VaultConfig {
            name: "Test".into(),
            backend: "sqlite".into(),
            settings: Default::default(),
            password: None,
            kdf: jatayu_core::crypto::KdfParams::insecure_fast(),
            auto_lock_seconds: 0,
            forget_key_seconds: 0,
        },
    )
    .unwrap()
}

fn with<T>(vault: &Vault, f: impl FnOnce(&dyn JournalStore) -> T) -> T {
    vault.with_store(|store| Ok(f(store))).unwrap()
}

fn observations(vault: &Vault) -> Vec<Observation> {
    with(vault, |s| {
        s.observations().unwrap().list_observations(&ObservationQuery::default()).unwrap()
    })
}

fn trackers(vault: &Vault) -> BTreeMap<String, TrackerSource> {
    with(vault, |s| s.trackers().unwrap().list_trackers().unwrap())
        .into_iter()
        .map(|t| (t.name, t.source))
        .collect()
}

fn follow(vault: &Vault, name: &str, source: TrackerSource) {
    let mut tracker = Tracker::new(name, TrackerKind::Amount);
    tracker.source = source;
    with(vault, |s| s.trackers().unwrap().put_tracker(&tracker).unwrap());
}

/// A meeting's figures: two of them, in the zone and at the minute given.
fn meeting(id: TranscriptId, at: &str, tz: &str, date: &str, pace: f64) -> Observation {
    let value = |value, method: &str| ObservedValue { value, method: method.into() };
    Observation {
        origin: Origin::transcript(id),
        at: at.parse().unwrap(),
        until: Some("2026-11-06T11:00:00Z".parse().unwrap()),
        tz: tz.into(),
        local_date: date.parse().unwrap(),
        values: [
            ("meetings.pace".to_string(), value(pace, "voiced.1")),
            ("meetings.share".to_string(), value(33.333333333333336, "words.1")),
        ]
        .into(),
        context: [
            (context::MIC.to_string(), Circumstance::Text("=Desk; mic".into())),
            (context::GROUP.to_string(), context::GROUP_SMALL.into()),
            (context::PLACE.to_string(), Circumstance::Mixed),
        ]
        .into(),
        projector: 1,
        origin_updated_at: "2026-11-06T12:00:00.123456Z".parse().unwrap(),
    }
}

fn two_meetings() -> [Observation; 2] {
    [
        meeting(
            TranscriptId::new(),
            "2026-11-05T18:30:07.5Z",
            "America/Los_Angeles",
            "2026-11-05",
            142.5,
        ),
        meeting(TranscriptId::new(), "2026-11-05T20:00:00Z", "Asia/Kolkata", "2026-11-06", 151.0),
    ]
}

fn source_vault(dir: &std::path::Path, meetings: &[Observation]) -> Vault {
    let vault = vault(dir);
    let pace = || "meetings.pace".to_string();
    follow(&vault, "Pace", TrackerSource::Measure { measure: pace(), only: Vec::new() });
    follow(
        &vault,
        "Pace in small meetings",
        TrackerSource::Measure {
            measure: pace(),
            only: vec![Only { key: context::GROUP.into(), is: context::GROUP_SMALL.into() }],
        },
    );
    follow(&vault, "Sleep", TrackerSource::Unknown(json!({ "type": "sleep", "after": "a b" })));
    for o in meetings {
        vault.put_observation(o).unwrap();
    }
    vault
}

fn export(vault: &Vault, parts: &[&str]) -> zip::Reader {
    let opts = Options { parts: parts.iter().map(|p| p.to_string()).collect(), media: false };
    let (bytes, _) = jatayu_transfer::export(vault, &opts, Vec::new()).unwrap();
    zip::Reader::open(&bytes).unwrap()
}

fn import(vault: &Vault, archive: &zip::Reader, mode: Mode) -> Report {
    let part = vec!["observations".to_string()];
    jatayu_transfer::import(vault, archive, &part, mode).unwrap().remove(0)
}

/// An archive holding only the table of measurements given.
fn table(text: &str) -> zip::Reader {
    let mut writer = zip::Writer::new(Vec::new(), jiff::Zoned::now().datetime());
    writer.add("observations/observations.csv", text.as_bytes()).unwrap();
    zip::Reader::open(&writer.finish().unwrap()).unwrap()
}

#[test]
fn measured_trackers_and_their_observations_come_back_as_they_were() {
    let dirs = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    let meetings = two_meetings();
    let source = source_vault(dirs[0].path(), &meetings);
    let archive = export(&source, &["trackers", "observations"]);

    let target = vault(dirs[1].path());
    let parts = vec!["trackers".to_string(), "observations".to_string()];
    let reports = jatayu_transfer::import(&target, &archive, &parts, Mode::Skip).unwrap();
    assert!(reports.iter().all(|r| r.problems.is_empty()), "{reports:?}");

    assert_eq!(trackers(&target), trackers(&source));
    assert_eq!(observations(&target), observations(&source));
    assert_eq!(observations(&target).len(), 2);

    for mode in [Mode::Skip, Mode::Replace] {
        let again = import(&target, &archive, mode);
        assert_eq!((again.added, again.replaced, again.skipped), (0, 0, 2), "{mode:?}");
    }
    assert_eq!(observations(&target), observations(&source));
}

#[test]
fn the_table_is_one_a_person_can_read() {
    let dir = tempfile::tempdir().unwrap();
    let meetings = two_meetings();
    let archive = export(&source_vault(dir.path(), &meetings[..1]), &["observations"]);
    let text = std::str::from_utf8(archive.get("observations/observations.csv").unwrap()).unwrap();
    let first = text.lines().nth(1).unwrap();
    // The day and the clock where it happened, not in UTC.
    assert!(
        first.starts_with("2026-11-05,10:30:07,America/Los_Angeles,meetings.pace,142.5,wpm,"),
        "{first}"
    );
    assert_eq!(text.lines().count(), 3, "one row a value: {text}");
}

#[test]
fn an_import_does_not_replace_what_newer_code_worked_out() {
    let dirs = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    let meetings = two_meetings();
    let archive = export(&source_vault(dirs[0].path(), &meetings), &["observations"]);

    let target = vault(dirs[1].path());
    let mut newer = meetings[0].clone();
    newer.projector = 2;
    newer.values.remove("meetings.share");
    let mut older = meetings[1].clone();
    older.values.remove("meetings.share");
    target.put_observation(&newer).unwrap();
    target.put_observation(&older).unwrap();

    let skipped = import(&target, &archive, Mode::Skip);
    assert_eq!((skipped.added, skipped.replaced, skipped.skipped), (0, 0, 2));

    let replaced = import(&target, &archive, Mode::Replace);
    assert_eq!((replaced.added, replaced.replaced, replaced.skipped), (0, 1, 1));
    let held = observations(&target);
    assert!(held.contains(&newer), "{held:?}");
    assert!(held.contains(&meetings[1]), "{held:?}");
}

#[test]
fn an_import_leaves_a_meeting_whose_transcript_is_here_to_the_transcript() {
    let dirs = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    let meetings = two_meetings();
    let archive = export(&source_vault(dirs[0].path(), &meetings), &["observations"]);

    let target = vault(dirs[1].path());
    let transcript = |of: &Observation| -> Transcript {
        serde_json::from_value(json!({
            "id": of.origin.id,
            "noteId": NoteId::new(),
            "backend": "test",
            "speakers": [],
            "segments": [],
            "createdAt": "2026-11-05T09:00:00Z",
            "updatedAt": "2026-11-05T09:00:00Z",
        }))
        .unwrap()
    };
    // One has figures of its own, and one has none: it was left out, say.
    let mut own = meetings[0].clone();
    own.values.remove("meetings.share");
    with(&target, |s| {
        let store = s.meetings().unwrap();
        store
            .put_transcript(&transcript(&meetings[0]), &Projection::Write(Box::new(own.clone())))
            .unwrap();
        store.put_transcript(&transcript(&meetings[1]), &Projection::Leave).unwrap();
    });

    let report = import(&target, &archive, Mode::Replace);
    assert_eq!((report.added, report.replaced, report.skipped), (0, 0, 2));
    assert_eq!(observations(&target), [own]);
}

#[test]
fn a_hand_written_table_is_read_and_what_does_not_read_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let target = vault(dir.path());
    let archive = table(
        "origin,measure,value,date,time,timezone\r\n\
         transcript:mine,meetings.pace,120,2026-11-05,09:15,Asia/Kolkata\r\n\
         transcript:short,meetings.pace,130,2026-11-05,09:15,UTC\r\n\
         transcript:short,meetings.share,inf,2026-11-05,09:15,UTC\r\n\
         nothing,meetings.pace,130,2026-11-05,09:15,UTC\r\n",
    );
    let report = import(&target, &archive, Mode::Skip);
    assert_eq!(report.added, 1);
    assert_eq!(report.problems.len(), 2, "{:?}", report.problems);

    let held = observations(&target);
    // The one with a bad row is left out whole, not saved short of a number.
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].origin.id, "mine");
    assert_eq!(held[0].at.to_string(), "2026-11-05T03:45:00Z");
    assert_eq!(held[0].projector, 0);
}

#[test]
fn a_vault_with_nothing_measured_exports_no_table() {
    let dir = tempfile::tempdir().unwrap();
    let source = source_vault(dir.path(), &[]);
    let archive = export(&source, &["trackers", "observations"]);
    assert!(archive.contains("trackers/trackers.csv"));
    assert!(!archive.contains("observations/observations.csv"));
}
