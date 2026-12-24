//! The one door measured numbers are read through, over a real SQLite
//! backend: each kind of source as points, targets over points and not over
//! days, and what somebody a domain is kept from is not told.
//!
//! These are the tests of `jatayu-vault/tests/measured.rs` that need the assistant.

mod support;

use jatayu_assistant::tools::{self, ToolContext};
use jatayu_core::measure::{
    Access, Bucket, Circumstance, Observation, ObservedValue, Only, Origin, PointQuery, context,
    meetings,
};
use jatayu_core::plan::GoalTarget;
use jatayu_core::purpose::{Area, Goal};
use jatayu_core::tracker::{Period, Target, TrackerSource};
use jatayu_core::{ReadingQuery, Tracker, TrackerKind, TranscriptId, Vault};
use jiff::civil::{Date, date};
use support::vault;

/// A Monday, and the Sunday that ends its week.
const MONDAY: Date = date(2026, 3, 2);
const TUESDAY: Date = date(2026, 3, 3);
const SUNDAY: Date = date(2026, 3, 8);

fn all() -> Access {
    Access::everything()
}

fn week() -> ReadingQuery {
    ReadingQuery::between(MONDAY, SUNDAY)
}

/// A meeting on `day`, with these numbers, true of it what `held` says.
fn meeting(v: &Vault, day: Date, hour: i8, values: &[(&str, f64)], held: &[(&str, &str)]) {
    let at = day.at(hour, 0, 0, 0).in_tz("UTC").unwrap().timestamp();
    v.put_observation(&Observation {
        origin: Origin::transcript(TranscriptId::new()),
        at,
        until: None,
        tz: "UTC".into(),
        local_date: day,
        values: values
            .iter()
            .map(|(key, value)| {
                (key.to_string(), ObservedValue { value: *value, method: "voiced.1".into() })
            })
            .collect(),
        context: held.iter().map(|(k, v)| (k.to_string(), Circumstance::from(*v))).collect(),
        projector: 1,
        origin_updated_at: at,
    })
    .unwrap();
}

/// Four meetings: three on Monday, one on Tuesday. The week's median pace is
/// 115; the mean of the two days' medians would be 155.
fn four_meetings(v: &Vault) {
    let pace = meetings::PACE;
    let mic = (context::MIC, "Headset");
    meeting(v, MONDAY, 9, &[(pace, 100.0), (meetings::LOUDNESS, -30.0)], &[mic]);
    meeting(v, MONDAY, 11, &[(pace, 110.0), (meetings::LOUDNESS, -20.0)], &[mic]);
    meeting(v, MONDAY, 14, &[(pace, 120.0)], &[]);
    meeting(v, TUESDAY, 9, &[(pace, 200.0)], &[(context::MIC, "Laptop")]);
}

fn following(v: &Vault, name: &str, key: &str, only: &[(&str, &str)]) -> Tracker {
    let mut tracker = Tracker::new(name, TrackerKind::Amount);
    let only = only
        .iter()
        .map(|(key, is)| Only { key: key.to_string(), is: Circumstance::from(*is) })
        .collect();
    tracker.source = TrackerSource::Measure { measure: key.into(), only };
    v.save_tracker(&tracker).unwrap();
    v.tracker(&all(), tracker.id).unwrap()
}

fn goal_aiming(v: &Vault, tracker: &Tracker, target: Target) -> Goal {
    let area = Area::new("Work");
    v.save_area(&area).unwrap();
    let mut goal = Goal::new(area.id, "Speak well");
    goal.targets = vec![GoalTarget { metric: tracker.id, target, karma: None }];
    v.save_goal(&goal).unwrap();
    v.goal(goal.id).unwrap()
}

#[test]
fn a_weeks_minutes_count_every_meeting_however_each_was_timed() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    for (day, minutes, method) in
        [(MONDAY, 40.0, "lines.1"), (MONDAY, 30.0, "lines.1"), (TUESDAY, 20.0, "voiced.1")]
    {
        let at = day.at(9, 0, 0, 0).in_tz("UTC").unwrap().timestamp();
        v.put_observation(&Observation {
            origin: Origin::transcript(TranscriptId::new()),
            at,
            until: None,
            tz: "UTC".into(),
            local_date: day,
            values: [(
                meetings::MINUTES.to_string(),
                ObservedValue { value: minutes, method: method.into() },
            )]
            .into(),
            context: Default::default(),
            projector: 1,
            origin_updated_at: at,
        })
        .unwrap();
    }
    let talking = following(&v, "Talking", meetings::MINUTES, &[]);
    goal_aiming(&v, &talking, Target::at_most(100.0, Period::Week));

    let target = &v.measured_targets(&all(), SUNDAY).unwrap()[0];
    assert_eq!((target.points, target.progress.value), (3, 90.0));
    let weekly = v
        .measure_summary(&all(), &PointQuery::of_tracker(talking.id, MONDAY, SUNDAY), Bucket::Week)
        .unwrap();
    assert_eq!((weekly.len(), weekly[0].value, weekly[0].count), (1, 90.0, 3));
    let days = v.tracker_days(&all(), &week()).unwrap();
    assert_eq!(days.iter().map(|d| (d.sum, d.count)).collect::<Vec<_>>(), [(70.0, 2), (20.0, 1)]);
    // The assistant is told the one total too.
    let asked = serde_json::json!({ "tracker_id": talking.id, "from": MONDAY, "to": SUNDAY });
    let ctx = ToolContext::new(&v, SUNDAY, "UTC");
    let told = tools::dispatch(&ctx, "list_readings", &asked).unwrap().to_string();
    assert!(told.contains("90 min over 3 meetings"), "{told}");
    assert!(!told.contains("measured as"), "{told}");
}

#[test]
fn the_assistant_is_told_a_loudness_for_each_microphone_and_never_one_for_two() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let loudness = meetings::LOUDNESS;
    meeting(&v, MONDAY, 9, &[(loudness, -30.0)], &[(context::MIC, "Desk")]);
    meeting(&v, MONDAY, 11, &[(loudness, -28.0)], &[(context::MIC, "Desk")]);
    meeting(&v, TUESDAY, 9, &[(loudness, -12.0)], &[(context::MIC, "Headset")]);
    meeting(&v, TUESDAY, 11, &[(loudness, -55.0)], &[]);
    let loud = following(&v, "Loudness", loudness, &[]);
    let ctx = ToolContext::new(&v, SUNDAY, "UTC");
    let asked = serde_json::json!({ "tracker_id": loud.id, "from": MONDAY, "to": SUNDAY });
    let told = tools::dispatch(&ctx, "list_readings", &asked).unwrap().to_string();
    assert!(told.contains("-29 dB over 2 meetings (mic: Desk)"), "{told}");
    assert!(told.contains("-12 dB over 1 meeting (mic: Headset)"), "{told}");
    assert!(!told.contains("over 3 meetings") && !told.contains("over 4 meetings"), "{told}");
    let days = tools::dispatch(&ctx, "tracker_summary", &asked).unwrap().to_string();
    assert!(days.contains(r#""mic":"Desk""#) && days.contains(r#""mic":"Headset""#), "{days}");
}

#[test]
fn a_dream_says_a_measured_week_as_its_median_and_never_a_total() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    four_meetings(&v);
    following(&v, "Pace", meetings::PACE, &[]);
    let now = SUNDAY.at(20, 0, 0, 0).in_tz("UTC").unwrap();
    let digest =
        jatayu_assistant::dream::digest(&v, jatayu_core::routine::DreamScope::Week, &now, &[])
            .unwrap();
    let line = digest.readings.iter().find(|r| r.starts_with("Pace")).unwrap();
    assert_eq!(line, "Pace: 115 wpm, 4 meetings");
}
