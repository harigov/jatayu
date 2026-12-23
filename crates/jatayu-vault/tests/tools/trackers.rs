//! Trackers and readings, through the tools a model actually has.

use super::support::{call, call_err, vault};

#[test]
fn readings_can_be_lined_up_against_each_other_day_by_day() {
    // The question this tool exists for: "pull up the days I spent time
    // in the pool and tell me whether my mood improved the day after".
    // `tracker_summary` cannot answer it -- it returns one number per
    // day per tracker, already aggregated, with no way to walk two
    // series against each other.
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());

    let swim =
        jatayu_core::Tracker::new("Swimming", jatayu_core::TrackerKind::Amount).with_unit("min");
    vault.save_tracker(&swim).unwrap();
    let mut mood = jatayu_core::Tracker::new("Mood", jatayu_core::TrackerKind::Scale);
    mood.scale_max = 10.0;
    vault.save_tracker(&mood).unwrap();

    // Swam on the 1st and the 5th; mood every day.
    for day in [1, 5] {
        call(
            &vault,
            "log_reading",
            serde_json::json!({
                "tracker_id": swim.id.to_string(),
                "value": 60,
                "date": format!("2026-09-0{day}"),
            }),
        );
    }
    for (day, value) in [(1, 5), (2, 8), (3, 6), (4, 5), (5, 4), (6, 9)] {
        call(
            &vault,
            "log_reading",
            serde_json::json!({
                "tracker_id": mood.id.to_string(),
                "value": value,
                "date": format!("2026-09-0{day}"),
            }),
        );
    }

    let all = call(
        &vault,
        "list_readings",
        serde_json::json!({ "from": "2026-09-01", "to": "2026-09-06" }),
    );
    assert_eq!(all["count"], 8);
    // Every row names its tracker in words, so a model can reason about
    // "swimming" rather than about a uuid.
    let rows = all["readings"].as_array().unwrap();
    assert!(rows.iter().any(|r| r["tracker"] == "Swimming"));
    assert!(rows.iter().any(|r| r["tracker"] == "Mood"));

    // One tracker at a time is what actually makes the comparison
    // possible: two calls, two series, aligned on the date.
    let swims = call(
        &vault,
        "list_readings",
        serde_json::json!({
            "tracker_id": swim.id.to_string(),
            "from": "2026-09-01",
            "to": "2026-09-06",
        }),
    );
    let days: Vec<&str> =
        swims["readings"].as_array().unwrap().iter().map(|r| r["date"].as_str().unwrap()).collect();
    assert_eq!(days, ["2026-09-01", "2026-09-05"]);

    let moods = call(
        &vault,
        "list_readings",
        serde_json::json!({
            "tracker_id": mood.id.to_string(),
            "from": "2026-09-01",
            "to": "2026-09-06",
        }),
    );
    let after: Vec<f64> = moods["readings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| matches!(r["date"].as_str(), Some("2026-09-02") | Some("2026-09-06")))
        .map(|r| r["value"].as_f64().unwrap())
        .collect();
    assert_eq!(after, [8.0, 9.0], "the day after each swim is reachable");

    // A reading logged for a past day carries no time of day, so an
    // hour-of-day filter excludes it rather than averaging in a
    // defaulted instant.
    let timed = call(
        &vault,
        "list_readings",
        serde_json::json!({ "from": "2026-09-01", "to": "2026-09-06", "timed_only": true }),
    );
    assert_eq!(timed["count"], 0, "a day written up later knows no minute");
}

#[test]
fn a_reading_reports_the_value_that_was_stored_rather_than_the_one_asked_for() {
    // The vault clamps to the tracker's scale. If the tool echoed the
    // argument, the assistant would tell somebody it recorded a 99 when
    // the vault holds a 10.
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let mut pain = jatayu_core::Tracker::new("Headache", jatayu_core::TrackerKind::Scale);
    pain.scale_max = 10.0;
    vault.save_tracker(&pain).unwrap();
    let tracker_id = pain.id.to_string();

    let logged = call(
        &vault,
        "log_reading",
        serde_json::json!({ "tracker_id": tracker_id, "value": 99, "date": "2026-09-08" }),
    );
    assert_eq!(logged["value"], 10.0, "the clamped value is what to report");
    assert_eq!(logged["name"], "Headache");

    let summary = call(
        &vault,
        "tracker_summary",
        serde_json::json!({ "from": "2026-09-01", "to": "2026-09-08" }),
    );
    assert_eq!(summary["count"], 1);
    assert_eq!(summary["days"][0]["value"], 10.0);
    // A severity averages rather than sums: a 3 in the morning and a 3
    // at night is not a 6. The aggregate is named in the reply so the
    // model can say "averaging 10" rather than a bare number.
    assert_eq!(summary["days"][0]["aggregate"], "mean");
}

// ---- check-in questions ---------------------------------------------------

#[test]
fn a_check_in_question_goes_on_a_hand_kept_tracker_only() {
    use jatayu_core::{Tracker, TrackerKind, TrackerSource};

    let dir = tempfile::tempdir().unwrap();
    let v = vault(dir.path());
    let mine = Tracker::new("Presence", TrackerKind::Scale);
    v.save_tracker(&mine).unwrap();
    let set = call(
        &v,
        "set_check_in",
        serde_json::json!({ "tracker": "presence", "question": "How present were you?" }),
    );
    assert_eq!(set["question"], "How present were you?");
    let cleared = call(
        &v,
        "set_check_in",
        serde_json::json!({ "tracker": mine.id.to_string(), "clear": true }),
    );
    assert!(cleared["question"].is_null());

    let mut done = Tracker::new("Tasks done", TrackerKind::Amount);
    done.source = TrackerSource::TasksDone;
    v.save_tracker(&done).unwrap();
    let said = call_err(
        &v,
        "set_check_in",
        serde_json::json!({ "tracker": "Tasks done", "question": "x?" }),
    );
    assert!(said.contains("already counts tasks finished"), "{said}");
}

// ---- targets ------------------------------------------------------------
//
// "I want an hour or two a week on piano", "twelve books this year", "no
// more than an hour of TV a day" -- said to the assistant, which has to be
// able to set each up and later say how it is going. The harness's today is
// Tuesday 8 September 2026, so this week is the 7th to the 13th.

mod targets {
    use super::super::support::{call, call_err, vault};
    use jatayu_core::library::{Item, Kind, LogEntry, LogEvent};
    use jatayu_core::measure::Access;
    use jatayu_core::purpose::{Area, Goal};
    use jatayu_core::task::{BlockKind, BlockSubject, Project, Task, TimeBlock};
    use jatayu_core::{Tracker, TrackerKind, TrackerSource};

    fn piano(v: &jatayu_core::Vault) -> Goal {
        let area = Area::new("Myself");
        v.save_area(&area).unwrap();
        let goal = Goal::new(area.id, "Learn piano");
        v.save_goal(&goal).unwrap();
        goal
    }

    fn tracker(v: &jatayu_core::Vault, name: &str, source: TrackerSource) -> Tracker {
        let mut t = Tracker::new(name, TrackerKind::Amount);
        t.source = source;
        v.save_tracker(&t).unwrap();
        v.tracker(&Access::everything(), t.id).unwrap()
    }

    #[test]
    fn time_on_a_goal_is_a_target_the_assistant_can_set_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let v = vault(dir.path());
        let goal = piano(&v);
        let time = tracker(&v, "Time on Learn piano", TrackerSource::Time);
        let mut filed = time.clone();
        filed.purpose = Some(goal.purpose());
        v.save_tracker(&filed).unwrap();
        let time = v.tracker(&Access::everything(), time.id).unwrap();

        let set = call(
            &v,
            "set_target",
            serde_json::json!({
                "goal": goal.id.to_string(),
                "tracker": time.id.to_string(),
                "per": "week",
                "min": 60,
                "max": 120,
            }),
        );
        assert_eq!(set["name"], "Learn piano");
        assert_eq!(set["tracker"], "Time on Learn piano");
        assert_eq!(set["source"], "time");
        assert_eq!(set["filed_under"], "goal: Learn piano");
        assert_eq!(set["targets"], serde_json::json!(["between 60 and 120 min a week"]));

        // Forty minutes of practice on Monday, filed once on the project.
        let mut project = Project::new("Piano");
        project.purpose = Some(goal.purpose());
        v.save_project(&project).unwrap();
        let scales = Task::new("Scales").in_project(project.id);
        v.save_task(&scales).unwrap();
        let at = jiff::civil::date(2026, 9, 7).at(19, 0, 0, 0).in_tz("UTC").unwrap().timestamp();
        v.save_block(
            &TimeBlock::new(BlockSubject::Task { id: scales.id }, at, 40, "UTC")
                .of_kind(BlockKind::Actual),
        )
        .unwrap();

        let goals = call(&v, "list_goals", serde_json::json!({ "include_activity": true }));
        let target = &goals["goals"][0]["targets"][0];
        assert_eq!(target["tracker"], "Time on Learn piano");
        assert_eq!(target["target"], "between 60 and 120 min a week");
        assert_eq!(target["from"], "2026-09-07", "a Monday week");
        assert_eq!(target["to"], "2026-09-13");
        assert_eq!(target["so_far"], 40.0);
        assert_eq!(target["standing"], "short");
        assert_eq!(target["on_pace"], 17.1, "two of seven days at an even hour a week");

        // Without asking for activity, the goal list stays as small as before.
        let bare = call(&v, "list_goals", serde_json::json!({}));
        assert!(bare["goals"][0].get("targets").is_none());

        // Time is worked out, not recorded: the assistant cannot log it.
        let id = time.id.to_string();
        let err = call_err(&v, "log_reading", serde_json::json!({ "tracker_id": id, "value": 30 }));
        assert!(err.contains("cannot be recorded by hand"), "got {err}");
    }

    #[test]
    fn a_limit_on_a_new_tracker_is_replaced_by_saying_it_again_and_can_be_removed() {
        let dir = tempfile::tempdir().unwrap();
        let v = vault(dir.path());
        let area = Area::new("Myself");
        v.save_area(&area).unwrap();
        let goal = Goal::new(area.id, "Watch less");
        v.save_goal(&goal).unwrap();

        let tv = call(&v, "create_tracker", serde_json::json!({ "name": "TV", "unit": "min" }));
        let id = tv["id"].as_str().unwrap().to_string();
        let set = call(
            &v,
            "set_target",
            serde_json::json!({ "goal": goal.id.to_string(), "tracker": id, "per": "day", "max": 60 }),
        );
        assert_eq!(set["source"], "manual");

        // A second period is a second target; the same period again replaces.
        call(
            &v,
            "set_target",
            serde_json::json!({ "goal": goal.id.to_string(), "tracker": id, "per": "week", "max": 300 }),
        );
        let again = call(
            &v,
            "set_target",
            serde_json::json!({ "goal": goal.id.to_string(), "tracker": id, "per": "day", "max": 45 }),
        );
        assert_eq!(
            again["targets"],
            serde_json::json!(["at most 300 min a week", "at most 45 min a day"])
        );

        call(&v, "log_reading", serde_json::json!({ "tracker_id": id, "value": 80 }));
        let listed = call(&v, "list_trackers", serde_json::json!({}));
        let row =
            listed["trackers"].as_array().unwrap().iter().find(|t| t["name"] == "TV").unwrap();
        let daily =
            row["targets"].as_array().unwrap().iter().find(|t| t["from"] == t["to"]).unwrap();
        assert_eq!(daily["standing"], "over");
        assert!(daily.get("on_pace").is_none(), "a day has no pace");

        let removed = call(
            &v,
            "set_target",
            serde_json::json!({ "goal": goal.id.to_string(), "tracker": id, "per": "day", "remove": true }),
        );
        assert_eq!(removed["targets"], serde_json::json!(["at most 300 min a week"]));
    }

    #[test]
    fn a_count_of_books_is_measured_off_its_shelf_and_says_what_pace_would_be() {
        let dir = tempfile::tempdir().unwrap();
        let v = vault(dir.path());
        let books = Kind::new("books", "Books", "Book");
        v.save_kind(&books).unwrap();
        let novel = Item::new(books.id, "A novel");
        v.save_item(&novel).unwrap();
        v.save_log(&LogEntry::new(
            novel.id,
            LogEvent::Finished,
            jiff::civil::date(2026, 3, 1),
            "UTC",
        ))
        .unwrap();
        let area = Area::new("Myself");
        v.save_area(&area).unwrap();
        let goal = Goal::new(area.id, "Read twelve books");
        v.save_goal(&goal).unwrap();
        let finished =
            tracker(&v, "Books finished", TrackerSource::Finished { kind_id: Some(books.id) });

        let set = call(
            &v,
            "set_target",
            serde_json::json!({
                "goal": goal.id.to_string(),
                "tracker": finished.id.to_string(),
                "per": "year",
                "min": 12,
            }),
        );
        assert_eq!(set["source"], "finished");

        let listed = call(&v, "list_trackers", serde_json::json!({}));
        let row = listed["trackers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == finished.id.to_string())
            .unwrap();
        let target = &row["targets"][0];
        assert_eq!(target["target"], "at least 12 a year");
        assert_eq!(target["so_far"], 1.0);
        assert_eq!(target["from"], "2026-01-01");
        assert_eq!(target["on_pace"], 8.3, "251 of 365 days gone");
    }

    #[test]
    fn saying_a_measure_again_changes_its_target_rather_than_making_a_second_tracker() {
        let dir = tempfile::tempdir().unwrap();
        let v = vault(dir.path());
        let goal = piano(&v);
        let time = tracker(&v, "Time on Learn piano", TrackerSource::Time);
        let set = |min: u32| {
            call(
                &v,
                "set_target",
                serde_json::json!({
                    "goal": goal.id.to_string(),
                    "tracker": time.id.to_string(),
                    "per": "week",
                    "min": min,
                }),
            )
        };
        let first = set(60);
        let again = set(90);
        assert_eq!(first["tracker_id"], again["tracker_id"], "the same tracker, not a second one");
        assert_eq!(again["targets"], serde_json::json!(["at least 90 min a week"]));
        assert_eq!(v.trackers(&Access::everything()).unwrap().len(), 1);

        // By name, too, for one recorded by hand.
        let tv = call(&v, "create_tracker", serde_json::json!({ "name": "TV", "unit": "min" }));
        let tv_id = tv["id"].as_str().unwrap().to_string();
        let tv_goal = call(
            &v,
            "create_goal",
            serde_json::json!({ "area_id": goal.area_id.to_string(), "title": "Watch less" }),
        )["id"]
            .as_str()
            .unwrap()
            .to_string();
        let tv_set = |max: u32| {
            call(
                &v,
                "set_target",
                serde_json::json!({ "goal": tv_goal, "tracker": "TV", "per": "day", "max": max }),
            )
        };
        let tv_first = tv_set(60);
        let tv_again = tv_set(45);
        assert_eq!(tv_first["tracker_id"], tv_again["tracker_id"]);
        assert_eq!(tv_again["tracker_id"].as_str(), Some(tv_id.as_str()));

        // And removing through a measure removes from that tracker.
        let removed = call(
            &v,
            "set_target",
            serde_json::json!({
                "goal": goal.id.to_string(),
                "tracker": time.id.to_string(),
                "per": "week",
                "remove": true,
            }),
        );
        assert_eq!(removed["tracker_id"], first["tracker_id"]);
        assert_eq!(removed["targets"], serde_json::json!([]));
    }

    #[test]
    fn a_measure_makes_its_tracker_under_the_goal_once_and_reuses_it_after() {
        let dir = tempfile::tempdir().unwrap();
        let v = vault(dir.path());
        let goal = piano(&v);
        let g = goal.id.to_string();
        let set = |args: serde_json::Value| call(&v, "set_target", args);

        // "An hour of piano a week": no tracker counts it yet, so one is made.
        let first =
            set(serde_json::json!({ "goal": g, "measure": "time", "per": "week", "min": 60 }));
        assert_eq!(first["made_tracker"], true);
        assert_eq!(first["tracker"], "Time on Learn piano");
        assert_eq!(first["source"], "time");
        assert_eq!(first["filed_under"], "goal: Learn piano");
        // Said again, it changes the target on that tracker.
        let again =
            set(serde_json::json!({ "goal": g, "measure": "time", "per": "week", "min": 90 }));
        assert_eq!(again["made_tracker"], false);
        assert_eq!(again["tracker_id"], first["tracker_id"]);
        assert_eq!(again["targets"], serde_json::json!(["at least 90 min a week"]));
        assert_eq!(v.trackers(&Access::everything()).unwrap().len(), 1);

        // Something nothing measures is a tracker recorded by hand.
        let tv = set(serde_json::json!({
            "goal": g, "measure": "new", "name": "TV", "unit": "min", "per": "day", "max": 60,
        }));
        assert_eq!(tv["made_tracker"], true);
        assert_eq!(tv["source"], "manual");
        // And the Health app's steps, read back day by day.
        let steps = set(serde_json::json!({
            "goal": g, "measure": "health", "health_metric": "steps", "per": "day", "min": 8000,
        }));
        assert_eq!(steps["source"], "health");
        assert_eq!(v.goal(goal.id).unwrap().targets.len(), 3);
    }

    #[test]
    fn a_measure_refused_leaves_no_tracker_behind() {
        let dir = tempfile::tempdir().unwrap();
        let v = vault(dir.path());
        let goal = piano(&v);
        let g = goal.id.to_string();
        let err = |args: serde_json::Value| call_err(&v, "set_target", args);

        let e = err(serde_json::json!({ "goal": g, "per": "week", "min": 60 }));
        assert!(e.contains("measure"), "neither a tracker nor a measure: {e}");
        let e = err(serde_json::json!({
            "goal": g, "tracker": "TV", "measure": "time", "per": "week", "min": 60,
        }));
        assert!(e.contains("not both"), "got {e}");
        let e =
            err(serde_json::json!({ "goal": g, "measure": "time", "per": "week", "remove": true }));
        assert!(e.contains("no tracker for that measure"), "got {e}");
        let e = err(
            serde_json::json!({ "goal": g, "measure": "new", "name": "TV", "per": "day", "min": 0 }),
        );
        assert!(e.contains("min"), "a target of nothing: {e}");
        let e = err(serde_json::json!({ "goal": g, "measure": "health", "per": "day", "min": 5 }));
        assert!(!e.is_empty());
        assert!(
            v.trackers(&Access::everything()).unwrap().is_empty(),
            "nothing made for a refusal"
        );
        assert!(v.goal(goal.id).unwrap().targets.is_empty());
    }

    #[test]
    fn a_target_is_refused_rather_than_guessed_at() {
        let dir = tempfile::tempdir().unwrap();
        let v = vault(dir.path());
        let goal = piano(&v);
        // A tracker that is not there is refused rather than made.
        let err = call_err(
            &v,
            "set_target",
            serde_json::json!({
                "goal": goal.id.to_string(),
                "tracker": "Nothing",
                "per": "week",
                "min": 60,
            }),
        );
        assert!(err.contains("no tracker"), "got {err}");
        // A target with no number is no target.
        let tv = call(&v, "create_tracker", serde_json::json!({ "name": "TV", "unit": "min" }));
        let err = call_err(
            &v,
            "set_target",
            serde_json::json!({
                "goal": goal.id.to_string(),
                "tracker": tv["id"],
                "per": "day",
            }),
        );
        assert!(err.contains("min"), "got {err}");
        // A goal that is not there is refused too.
        let err = call_err(
            &v,
            "set_target",
            serde_json::json!({
                "goal": "Nowhere",
                "tracker": tv["id"],
                "per": "day",
                "max": 60,
            }),
        );
        assert!(err.contains("no goal"), "got {err}");
    }
}

/// A tracker that follows something an app measures, through the tools.
mod measured {
    use super::super::support::{call, call_err, vault};
    use jatayu_core::Vault;
    use jatayu_core::agent::tools::{self, Domain, ToolContext};
    use jatayu_core::id::TranscriptId;
    use jatayu_core::measure::{Circumstance, Observation, ObservedValue, Origin, meetings};
    use jatayu_core::purpose::{Area, Goal};
    use jiff::civil::date;
    use serde_json::json;

    fn goal(v: &Vault) -> Goal {
        let area = Area::new("Work");
        v.save_area(&area).unwrap();
        let goal = Goal::new(area.id, "Speak well");
        v.save_goal(&goal).unwrap();
        goal
    }

    /// One meeting at `pace`, at nine on a day of September 2026.
    fn meeting(v: &Vault, day: i8, pace: f64) {
        let at: jiff::Timestamp = format!("2026-09-{day:02}T09:00:00Z").parse().unwrap();
        v.put_observation(&Observation {
            origin: Origin::transcript(TranscriptId::new()),
            at,
            until: None,
            tz: "UTC".into(),
            local_date: date(2026, 9, day),
            values: [(
                meetings::PACE.to_string(),
                ObservedValue { value: pace, method: "voiced.1".into() },
            )]
            .into(),
            context: [("mic".to_string(), Circumstance::Text("Headset".into()))].into(),
            projector: 1,
            origin_updated_at: at,
        })
        .unwrap();
    }

    #[test]
    fn a_measure_is_named_by_its_key_and_read_back_meeting_by_meeting() {
        let dir = tempfile::tempdir().unwrap();
        let v = vault(dir.path());
        let goal = goal(&v);
        let set = call(
            &v,
            "set_target",
            json!({ "goal": goal.id.to_string(), "measure": "meetings.pace",
                    "per": "week", "max": 160 }),
        );
        assert_eq!(set["source"], "measure");
        assert_eq!(set["made_tracker"], true);
        let id = set["tracker_id"].as_str().unwrap().to_string();

        let listed = call(&v, "list_trackers", json!({}));
        let row = &listed["trackers"][0];
        assert_eq!(row["unit"], "wpm");
        assert!(row["measures"].as_str().unwrap().contains("median"), "{row}");
        assert_eq!(row["targets"][0]["standing"], "nothing measured yet", "{row}");
        assert!(row["targets"][0].get("so_far").is_none(), "{row}");

        for (day, pace) in [(1, 130.0), (1, 142.0), (2, 190.0)] {
            meeting(&v, day, pace);
        }
        // Said twice, one tracker.
        let again = call(
            &v,
            "set_target",
            json!({ "goal": goal.id.to_string(), "measure": "meetings.pace",
                    "per": "week", "max": 150 }),
        );
        assert_eq!(again["made_tracker"], false);

        let read = call(
            &v,
            "list_readings",
            json!({ "tracker_id": id, "from": "2026-09-01", "to": "2026-09-02", "limit": 2 }),
        );
        let values: Vec<f64> = read["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["value"].as_f64().unwrap())
            .collect();
        assert_eq!(values, [142.0, 190.0], "the newest, oldest first: {read}");
        assert_eq!(read["points"][0]["context"]["mic"], "Headset");
        assert!(read["points_left_out"].as_str().unwrap().contains("2 of 3"), "{read}");
        assert_eq!(read["measured"][0]["over_window"], json!(["median 142 wpm over 3 meetings"]));
        assert_eq!(read["count"], 0, "no made-up reading a day beside them: {read}");

        let summary = call(
            &v,
            "tracker_summary",
            json!({ "tracker_id": id, "from": "2026-09-01", "to": "2026-09-02" }),
        );
        let days = summary["days"].as_array().unwrap();
        assert_eq!(days[0]["value"], 136.0, "a median, not a sum: {summary}");
        assert_eq!(days[0]["events"], 2);
        assert_eq!(days[1]["value"], 190.0);
    }

    #[test]
    fn no_target_is_set_on_a_loudness_and_nothing_is_made_for_one() {
        let dir = tempfile::tempdir().unwrap();
        let v = vault(dir.path());
        let goal = goal(&v);
        let err = call_err(
            &v,
            "set_target",
            json!({ "goal": goal.id.to_string(), "measure": "meetings.loudness",
                    "per": "week", "max": -20 }),
        );
        assert!(err.contains("microphone"), "{err}");
        assert_eq!(call(&v, "list_trackers", json!({}))["count"], 0);
    }

    #[test]
    fn a_caller_kept_from_meetings_finds_no_measured_tracker() {
        let dir = tempfile::tempdir().unwrap();
        let v = vault(dir.path());
        let made =
            call(&v, "create_tracker", json!({ "name": "My pace", "measure": "meetings.pace" }));
        let id = made["id"].as_str().unwrap();
        meeting(&v, 1, 142.0);

        let withheld = [Domain::Meetings];
        let ctx = ToolContext::new(&v, date(2026, 9, 2), "UTC").with_withheld(&withheld);
        let listed = tools::dispatch(&ctx, "list_trackers", &json!({})).unwrap();
        assert_eq!(listed["count"], 0, "{listed}");
        let read = tools::dispatch(&ctx, "list_readings", &json!({})).unwrap();
        assert!(!read.to_string().contains("142"), "{read}");
        for name in ["list_readings", "tracker_summary", "habit_stats"] {
            let err = tools::dispatch(&ctx, name, &json!({ "tracker_id": id })).unwrap_err();
            assert_eq!(err.code(), "not_found", "{name}: {err}");
        }
    }
}
