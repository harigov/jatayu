//! Experiments on goals: starting, collecting a baseline, the numbers code
//! works out, inconclusive reasons, other changes and the status rules.
//!
//! These are the tests of `jatayu-vault/tests/experiments.rs` that need the assistant.

mod support;

use jatayu_core::measure::{
    Access, Circumstance, Observation, ObservedValue, Origin, context, meetings,
};
use support::vault;

use jatayu_assistant::tools::{self, ToolContext};
use jatayu_core::plan::{Baseline, ExperimentDraft};
use jatayu_core::purpose::{Area, Goal};
use jatayu_core::tracker::TrackerSource;
use jatayu_core::{Tracker, TrackerId, TrackerKind, TranscriptId, Vault};
use jiff::Span;
use jiff::civil::Date;
use jiff::tz::TimeZone;

fn day(y: i16, m: i8, d: i8) -> Date {
    Date::constant(y, m, d)
}

fn a_goal(v: &Vault, title: &str) -> Goal {
    let area = Area::new("Health");
    v.save_area(&area).unwrap();
    let goal = Goal::new(area.id, title);
    v.save_goal(&goal).unwrap();
    goal
}

// ---- experiments on what is measured event by event ------------------------

fn following(v: &Vault, name: &str, source: TrackerSource) -> Tracker {
    let mut tracker = Tracker::new(name, TrackerKind::Amount);
    tracker.source = source;
    v.save_tracker(&tracker).unwrap();
    v.tracker(&Access::everything(), tracker.id).unwrap()
}

fn spoken(v: &Vault, name: &str, measure: &str) -> Tracker {
    following(v, name, TrackerSource::Measure { measure: measure.into(), only: Vec::new() })
}

/// What one meeting on `on`, at nine in the morning UTC, was measured at.
fn meeting(on: Date, values: &[(&str, f64)]) -> Observation {
    let at = on.at(9, 0, 0, 0).to_zoned(TimeZone::UTC).unwrap().timestamp();
    Observation {
        origin: Origin::transcript(TranscriptId::new()),
        at,
        until: None,
        tz: "UTC".into(),
        local_date: on,
        values: values
            .iter()
            .map(|&(key, value)| {
                (key.to_string(), ObservedValue { value, method: "voiced.1".into() })
            })
            .collect(),
        context: [
            (context::MIC, "headset"),
            (context::GROUP, context::GROUP_ONE),
            (context::PLACE, context::PLACE_CALL),
            (context::SERIES, "weekly"),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_string(), Circumstance::from(value)))
        .collect(),
        projector: 1,
        origin_updated_at: at,
    }
}

fn after(from: Date, days: i64) -> Date {
    from.checked_add(Span::new().days(days)).unwrap()
}

/// Before is the first ten days of June, during the ten after.
fn june(question: &str, measures: Vec<TrackerId>) -> ExperimentDraft {
    ExperimentDraft {
        deciding: None,
        question: question.into(),
        measures,
        exposure: None,
        baseline: Baseline::Window { from: day(2026, 6, 1), to: day(2026, 6, 10) },
        check_by: day(2026, 6, 30),
        changes: Vec::new(),
    }
}

const STARTS: Date = Date::constant(2026, 6, 11);
const TODAY: Date = Date::constant(2026, 6, 20);

#[test]
fn the_assistant_is_told_how_many_meetings_there_were_and_not_each_one() {
    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let pace = spoken(&v, "Pace", meetings::PACE);
    let goal = a_goal(&v, "Slow down");
    for i in 0..20 {
        v.put_observation(&meeting(after(day(2026, 6, 1), i), &[(meetings::PACE, 150.0)])).unwrap();
    }
    let experiment = v.start_experiment(goal.id, june("Slower?", vec![pace.id]), STARTS).unwrap();
    let ctx = ToolContext::new(&v, TODAY, "UTC");
    let asked = serde_json::json!({ "goal": "Slow down", "experiment": experiment.id });
    let out = tools::dispatch(&ctx, "experiment_numbers", &asked).unwrap();
    let events = &out["measures"][0]["events"];
    for side in ["before", "during"] {
        assert_eq!(events[side]["count"], 10, "{events}");
        assert_eq!(events[side]["median"], 150.0);
        assert!(events[side].get("points").is_none(), "{events}");
    }
    assert!(!out.to_string().contains("headset"), "{out}");
}
