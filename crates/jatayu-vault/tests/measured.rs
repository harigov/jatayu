//! The one door measured numbers are read through, over a real SQLite
//! backend: each kind of source as points, targets over points and not over
//! days, and what somebody a domain is kept from is not told.

mod support;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use jatayu_core::agent::tools::{self, Domain, ToolContext};
use jatayu_core::crypto::NullCipher;
use jatayu_core::health::{Activity, Workout};
use jatayu_core::measure::{
    Access, Bucket, Circumstance, Follow, Observation, ObservationQuery, ObservedValue, Only,
    Origin, PointQuery, context, eloquence, meetings,
};
use jatayu_core::plan::GoalTarget;
use jatayu_core::purpose::{Area, Goal, GoalStatus};
use jatayu_core::store::{JournalStore, StoreContext};
use jatayu_core::task::{Task, TaskStatus};
use jatayu_core::tracker::{Period, Standing, Target, TrackerSource, WorkoutMeasure};
use jatayu_core::{Reading, ReadingQuery, Tracker, TrackerKind, TranscriptId, Vault, WorkoutId};
use jatayu_store_sqlite::SqliteStore;
use jiff::Timestamp;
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

fn points(v: &Vault, access: &Access, tracker: &Tracker) -> Vec<(Date, f64)> {
    v.measured(access, &PointQuery::of_tracker(tracker.id, MONDAY, SUNDAY))
        .unwrap()
        .iter()
        .map(|p| (p.date, p.value))
        .collect()
}

#[test]
fn a_meeting_is_a_point_and_a_day_holds_its_median() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    four_meetings(&v);
    let pace = following(&v, "Pace", meetings::PACE, &[]);
    assert_eq!(pace.unit, "wpm");

    let read = v.measured(&all(), &PointQuery::of_tracker(pace.id, MONDAY, SUNDAY)).unwrap();
    assert_eq!(read.iter().map(|p| p.value).collect::<Vec<_>>(), [100.0, 110.0, 120.0, 200.0]);
    let first = &read[0];
    assert_eq!(first.tracker_id, Some(pace.id));
    assert_eq!(first.measure, meetings::PACE);
    assert_eq!(first.method.as_deref(), Some("voiced.1"));
    assert!(first.at.is_some() && first.origin.is_some());
    assert_eq!(first.context.get(context::MIC), Some(&Circumstance::from("Headset")));

    let days = v.tracker_days(&all(), &week()).unwrap();
    assert_eq!(
        days.iter().map(|d| (d.date, d.sum, d.max, d.count)).collect::<Vec<_>>(),
        [(MONDAY, 110.0, 110.0, 3), (TUESDAY, 200.0, 200.0, 1)]
    );
    assert_eq!(days[0].value_for(pace.aggregate()), 110.0);

    let weekly = v
        .measure_summary(&all(), &PointQuery::of_tracker(pace.id, MONDAY, SUNDAY), Bucket::Week)
        .unwrap();
    assert_eq!((weekly.len(), weekly[0].value, weekly[0].count), (1, 115.0, 4));

    let readings = v.readings(&all(), &week()).unwrap();
    assert_eq!(readings.iter().map(|r| r.value).collect::<Vec<_>>(), [110.0, 200.0]);
}

#[test]
fn a_tracker_narrowed_to_one_thing_leaves_out_what_is_not_known_to_be_it() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    four_meetings(&v);
    let headset = following(&v, "Headset", meetings::PACE, &[(context::MIC, "Headset")]);
    let laptop = following(&v, "Laptop", meetings::PACE, &[(context::MIC, "Laptop")]);

    assert_eq!(points(&v, &all(), &headset), [(MONDAY, 100.0), (MONDAY, 110.0)]);
    assert_eq!(points(&v, &all(), &laptop), [(TUESDAY, 200.0)]);

    // Followed twice without a tracker, narrowed two ways, stays two numbers.
    let follow = |mic: &str| Follow {
        measure: meetings::PACE.into(),
        only: vec![Only { key: context::MIC.into(), is: mic.into() }],
    };
    let query = PointQuery {
        from: MONDAY,
        to: SUNDAY,
        trackers: Vec::new(),
        measures: vec![follow("Headset"), follow("Laptop"), follow("Nothing")],
    };
    let mut weekly: Vec<f64> =
        v.measure_summary(&all(), &query, Bucket::Week).unwrap().iter().map(|s| s.value).collect();
    weekly.sort_by(f64::total_cmp);
    assert_eq!(weekly, [105.0, 200.0]);
    assert!(v.measured(&all(), &query).unwrap().iter().all(|p| p.tracker_id.is_none()));
}

#[test]
fn a_week_target_is_the_median_of_its_meetings_and_every_reader_agrees() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    four_meetings(&v);
    let pace = following(&v, "Pace", meetings::PACE, &[]);
    let goal = goal_aiming(&v, &pace, Target::at_most(130.0, Period::Week));

    let measured = v.measured_targets(&all(), SUNDAY).unwrap();
    assert_eq!(measured.len(), 1);
    assert_eq!((measured[0].points, measured[0].progress.value), (4, 115.0));
    assert_eq!(measured[0].progress.standing, Standing::Within);
    assert_eq!(measured[0].progress.on_pace, None, "a median has no even pace");
    let lines = v.goal_targets_progress(&all(), std::slice::from_ref(&goal), SUNDAY).unwrap();
    assert_eq!(lines[0].progress, measured[0].progress);

    let progress = v.goal_progress(&all(), goal.id, SUNDAY).unwrap();
    assert!(
        progress.measures[0].line.starts_with("115 wpm, 4 meetings this week"),
        "{}",
        progress.measures[0].line
    );
    assert_eq!(progress.measures[0].standing.as_deref(), Some("met"));

    // A week with no meeting is short, and nothing says it was missed or met.
    let later = date(2026, 3, 15);
    let empty = &v.measured_targets(&all(), later).unwrap()[0];
    assert_eq!((empty.points, empty.progress.value, empty.progress.kept), (0, 0.0, false));
    assert_eq!(empty.progress.standing, Standing::Short);
    let progress = v.goal_progress(&all(), goal.id, later).unwrap();
    assert!(progress.measures[0].line.starts_with("nothing measured"));
    assert_eq!(progress.measures[0].standing.as_deref(), Some("unrecorded"));
}

#[test]
fn a_goal_that_is_paused_still_shows_where_its_measured_target_stands() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    four_meetings(&v);
    let pace = following(&v, "Pace", meetings::PACE, &[]);
    let mut goal = goal_aiming(&v, &pace, Target::at_most(130.0, Period::Week));
    goal.status = GoalStatus::Paused;
    v.save_goal(&goal).unwrap();

    let measured = v.measured_targets(&all(), SUNDAY).unwrap();
    assert_eq!(measured.len(), 1);
    assert_eq!((measured[0].points, measured[0].progress.value), (4, 115.0));

    // Somebody who may not read goals is told of none, and is not refused.
    let kept = Access::withholding([Domain::Purpose]);
    assert!(v.measured_targets(&kept, SUNDAY).unwrap().is_empty());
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
fn days_of_a_measured_tracker_can_be_counted_too() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    four_meetings(&v);
    let pace = following(&v, "Pace", meetings::PACE, &[]);
    goal_aiming(&v, &pace, Target::days(3, Period::Week));
    let measured = &v.measured_targets(&all(), SUNDAY).unwrap()[0];
    assert_eq!((measured.progress.value, measured.points), (2.0, 4));
}

#[test]
fn a_dream_says_a_measured_week_as_its_median_and_never_a_total() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    four_meetings(&v);
    following(&v, "Pace", meetings::PACE, &[]);
    let now = SUNDAY.at(20, 0, 0, 0).in_tz("UTC").unwrap();
    let digest =
        jatayu_core::dream::digest(&v, jatayu_core::routine::DreamScope::Week, &now, &[]).unwrap();
    let line = digest.readings.iter().find(|r| r.starts_with("Pace")).unwrap();
    assert_eq!(line, "Pace: 115 wpm, 4 meetings");
}

#[test]
fn a_value_no_measure_can_be_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    meeting(&v, MONDAY, 9, &[(meetings::PACE, 4_000.0)], &[]);
    meeting(&v, MONDAY, 10, &[(meetings::PACE, 150.0)], &[]);
    let pace = following(&v, "Pace", meetings::PACE, &[]);
    assert_eq!(points(&v, &all(), &pace), [(MONDAY, 150.0)]);
}

#[test]
fn a_loudness_below_nought_was_measured_and_is_never_aimed_at() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    four_meetings(&v);
    let loudness = following(&v, "Loudness", meetings::LOUDNESS, &[]);

    let days = v.tracker_days(&all(), &week()).unwrap();
    assert_eq!(days.len(), 1);
    assert_eq!((days[0].sum, days[0].max, days[0].count), (-25.0, -25.0, 2));
    assert!(loudness.recorded(&days[0]));
    assert_eq!(v.readings(&all(), &week()).unwrap()[0].value, -25.0);

    let area = Area::new("Work");
    v.save_area(&area).unwrap();
    let mut goal = Goal::new(area.id, "Be heard");
    goal.targets = vec![GoalTarget {
        metric: loudness.id,
        target: Target::at_most(10.0, Period::Week),
        karma: None,
    }];
    let refused = v.save_goal(&goal).unwrap_err().to_string();
    assert!(refused.contains("same microphone"), "{refused}");
    assert!(v.save_goals(std::slice::from_ref(&goal)).is_err());

    // Nor can a tracker that already has a target be turned into one.
    let pace = following(&v, "Pace", meetings::PACE, &[]);
    goal_aiming(&v, &pace, Target::at_most(160.0, Period::Week));
    let mut turned = pace.clone();
    turned.source = TrackerSource::Measure { measure: meetings::LOUDNESS.into(), only: Vec::new() };
    assert!(v.save_tracker(&turned).is_err());
}

#[test]
fn a_tracker_follows_only_what_is_written_down_under_conditions_there_are() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let refused = |key: &str, only: Vec<Only>| {
        let mut tracker = Tracker::new("No", TrackerKind::Amount);
        tracker.source = TrackerSource::Measure { measure: key.into(), only };
        v.save_tracker(&tracker).is_err()
    };
    assert!(refused("health.steps", Vec::new()));
    assert!(refused("meetings.nonsense", Vec::new()));
    assert!(refused(meetings::PACE, vec![Only { key: "weather".into(), is: "wet".into() }]));
    assert!(!refused(meetings::PACE, Vec::new()));
}

#[test]
fn a_measured_tracker_takes_no_reading_and_no_merge() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let pace = following(&v, "Pace", meetings::PACE, &[]);
    let by_hand = Tracker::new("Floss", TrackerKind::Check);
    v.save_tracker(&by_hand).unwrap();
    assert!(v.save_reading(&Reading::on(pace.id, MONDAY, 1.0)).is_err());
    for (from, into) in [(pace.id, by_hand.id), (by_hand.id, pace.id)] {
        let refused = v.merge_trackers(from, into).unwrap_err().to_string();
        assert!(refused.contains("no readings to merge"), "{refused}");
    }
}

#[test]
fn a_tracker_by_hand_is_a_point_a_reading() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let pain = Tracker::new("Pain", TrackerKind::Scale);
    v.save_tracker(&pain).unwrap();
    v.save_reading(&Reading::on(pain.id, TUESDAY, 7.0)).unwrap();
    v.save_reading(&Reading::on(pain.id, MONDAY, 3.0)).unwrap();
    v.save_reading(&Reading::on(pain.id, MONDAY, 5.0)).unwrap();

    let read = v.measured(&all(), &PointQuery::of_tracker(pain.id, MONDAY, SUNDAY)).unwrap();
    assert_eq!(read.len(), 3);
    assert_eq!((read[2].date, read[2].value), (TUESDAY, 7.0));
    assert!(read.iter().all(|p| p.measure.is_empty() && p.method.is_none()));
    let daily = v
        .measure_summary(&all(), &PointQuery::of_tracker(pain.id, MONDAY, SUNDAY), Bucket::Day)
        .unwrap();
    assert_eq!(daily.iter().map(|d| d.value).collect::<Vec<_>>(), [4.0, 7.0]);
}

fn workout(day: Date, hour: i8, minutes: i64, metres: Option<f64>, activity: Activity) -> Workout {
    let start = day.at(hour, 0, 0, 0).in_tz("UTC").unwrap().timestamp();
    let now = Timestamp::now();
    Workout {
        id: WorkoutId::new(),
        activity,
        name: String::new(),
        start,
        end: start + jiff::SignedDuration::from_mins(minutes),
        offset_min: 0,
        active_energy_kcal: None,
        total_energy_kcal: None,
        distance_m: metres,
        elevation_up_m: None,
        avg_hr: None,
        max_hr: None,
        effort: None,
        indoor: None,
        source: "Watch".into(),
        source_id: None,
        external_id: String::new(),
        route: None,
        note: String::new(),
        exercises: Vec::new(),
        key: String::new(),
        hidden: false,
        created_at: now,
        updated_at: now,
    }
}

#[test]
fn workouts_are_points_that_add_up_to_their_days() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    for w in [
        workout(MONDAY, 9, 30, Some(5_000.0), Activity::Running),
        workout(MONDAY, 17, 45, None, Activity::Yoga),
        workout(TUESDAY, 9, 20, Some(3_000.0), Activity::Running),
    ] {
        v.save_workout(&w).unwrap();
    }
    for measure in [WorkoutMeasure::Sessions, WorkoutMeasure::Minutes, WorkoutMeasure::Kilometres] {
        let mut tracker = Tracker::new("Exercise", TrackerKind::Amount);
        tracker.source = TrackerSource::Workouts { activity: None, measure };
        v.save_tracker(&tracker).unwrap();

        let read = v.measured(&all(), &PointQuery::of_tracker(tracker.id, MONDAY, SUNDAY)).unwrap();
        assert!(read.iter().all(|p| p.at.is_some() && p.until.is_some() && p.origin.is_some()));
        let mut summed: BTreeMap<Date, f64> = BTreeMap::new();
        for p in &read {
            *summed.entry(p.date).or_default() += p.value;
        }
        let query = ReadingQuery { tracker_ids: vec![tracker.id], ..week() };
        let days: BTreeMap<Date, f64> =
            v.tracker_days(&all(), &query).unwrap().iter().map(|d| (d.date, d.sum)).collect();
        assert_eq!(summed, days, "{measure:?}");
        assert_eq!(days.len(), 2);
    }

    // Followed without a tracker, and narrowed by what it was.
    let query = PointQuery {
        from: MONDAY,
        to: SUNDAY,
        trackers: Vec::new(),
        measures: vec![Follow {
            measure: "workouts.minutes".into(),
            only: vec![Only { key: context::ACTIVITY.into(), is: "yoga".into() }],
        }],
    };
    let read = v.measured(&all(), &query).unwrap();
    assert_eq!(read.iter().map(|p| p.value).collect::<Vec<_>>(), [45.0]);
}

#[test]
fn what_is_worked_out_a_day_at_a_time_is_a_point_a_day() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    for _ in 0..2 {
        let mut task = Task::new("Done");
        task.status = TaskStatus::Done;
        task.completed_at = Some("2026-03-02T12:00:00Z".parse().unwrap());
        v.save_task(&task).unwrap();
    }
    let read = v.measured(&all(), &PointQuery::of_measure("tasks.done", MONDAY, SUNDAY)).unwrap();
    assert_eq!(read.len(), 1);
    assert_eq!((read[0].value, read[0].at, read[0].tracker_id), (2.0, None, None));
    // Nothing there, a measure nobody has heard of, and days the wrong way
    // round.
    for query in [
        PointQuery::of_measure("health.hrv", MONDAY, SUNDAY),
        PointQuery::of_measure("tides.height", MONDAY, SUNDAY),
        PointQuery::of_measure("tasks.done", SUNDAY, MONDAY),
    ] {
        assert!(v.measured(&all(), &query).unwrap().is_empty());
    }
}

#[test]
fn a_domain_kept_from_somebody_hides_its_trackers_however_they_are_asked_for() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    four_meetings(&v);
    let pace = following(&v, "Pace", meetings::PACE, &[]);
    let goal = goal_aiming(&v, &pace, Target::at_most(160.0, Period::Week));
    let reading_id = v.readings(&all(), &week()).unwrap()[0].id;
    let without = Access::withholding([Domain::Meetings]);

    assert!(v.trackers(&without).unwrap().is_empty());
    assert_eq!(v.tracker(&without, pace.id).unwrap_err().code(), "not_found");
    assert!(v.tracker_days(&without, &week()).unwrap().is_empty());
    assert!(v.readings(&without, &week()).unwrap().is_empty());
    assert!(v.reading(&without, reading_id).is_err());
    assert!(points(&v, &without, &pace).is_empty());
    let followed = PointQuery::of_measure(meetings::PACE, MONDAY, SUNDAY);
    assert!(v.measured(&without, &followed).unwrap().is_empty());
    assert!(v.measure_summary(&without, &followed, Bucket::Week).unwrap().is_empty());
    assert!(
        v.goal_targets_progress(&without, std::slice::from_ref(&goal), SUNDAY).unwrap().is_empty()
    );
    assert!(v.measured_targets(&without, SUNDAY).unwrap().is_empty());
    assert!(v.goal_progress(&without, goal.id, SUNDAY).unwrap().measures.is_empty());
    assert!(v.observations(&without, &ObservationQuery::default()).unwrap().is_empty());
    assert_eq!(v.observations(&all(), &ObservationQuery::default()).unwrap().len(), 4);
}

#[test]
fn a_score_is_not_brought_up_nor_drawn_before_it_is_trusted() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    meeting(&v, MONDAY, 9, &[(eloquence::OVERALL, 7.0), (meetings::PACE, 150.0)], &[]);
    let score = following(&v, "Eloquence", eloquence::OVERALL, &[]);
    let unprompted = Access::everything().unprompted();

    assert!(v.trackers(&unprompted).unwrap().is_empty());
    assert!(v.tracker(&unprompted, score.id).is_err());
    let kept = v.observations(&unprompted, &ObservationQuery::default()).unwrap();
    assert_eq!(kept[0].values.keys().collect::<Vec<_>>(), [meetings::PACE]);
    // Asked for by the owner, but no way of scoring has passed its check.
    assert!(points(&v, &all(), &score).is_empty());
    assert!(v.tracker_days(&all(), &week()).unwrap().is_empty());
}

/// Write a tracker as a later version would have left it, past the vault,
/// which refuses to.
fn from_later(dir: &Path, tracker: &Tracker) {
    let store =
        SqliteStore::open(StoreContext::new(dir.join("store"), Arc::new(NullCipher))).unwrap();
    store.trackers().unwrap().put_tracker(tracker).unwrap();
}

#[test]
fn a_tracker_a_later_version_made_is_kept_as_it_was_and_never_counts_against_anybody() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mut tracker = following(&v, "Tides", meetings::PACE, &[]);
    let goal = goal_aiming(&v, &tracker, Target::at_least(3.0, Period::Week));
    let word_for_word = serde_json::json!({ "type": "tides", "beach": "north" });
    tracker.source = TrackerSource::Unknown(word_for_word.clone());
    from_later(dir.path(), &tracker);

    let read = v.trackers(&all()).unwrap();
    assert_eq!(read[0].source, TrackerSource::Unknown(word_for_word.clone()));
    assert_eq!(serde_json::to_value(&read[0].source).unwrap(), word_for_word);
    assert!(v.trackers(&Access::withholding([Domain::Money])).unwrap().is_empty());
    assert!(points(&v, &all(), &read[0]).is_empty());

    let refused = v.save_tracker(&read[0]).unwrap_err().to_string();
    assert!(refused.contains("newer version"), "{refused}");
    let mut over = read[0].clone();
    over.source = TrackerSource::Manual;
    assert!(v.save_tracker(&over).is_err(), "nor saved over");
    assert!(v.save_reading(&Reading::on(tracker.id, MONDAY, 1.0)).is_err());

    // The goal can still be saved with what it held, but not aim anew.
    let mut renamed = goal.clone();
    renamed.title = "Know the tides".into();
    v.save_goal(&renamed).unwrap();
    assert_eq!(v.goal(goal.id).unwrap().targets, goal.targets);
    let mut again = renamed.clone();
    again.targets[0].target = Target::at_least(5.0, Period::Week);
    assert!(v.save_goal(&again).is_err());

    let progress = v.goal_progress(&all(), goal.id, SUNDAY).unwrap();
    assert!(progress.measures[0].line.contains("out of date"), "{}", progress.measures[0].line);
    assert_eq!(progress.measures[0].standing, None);
}
