//! A connection without a domain's scope learns nothing of that domain through
//! a tracker: not its name, not its number, whichever command or tool asks.
//!
//! One vault holds a tracker on every kind of source, each with a name and a
//! figure nothing else would produce. For each domain a source can read, a
//! caller holding every scope but that one asks every question there is, and
//! the answers are searched for both.

use std::sync::Arc;

use jatayu_core::agent::tools::{self, Effect};
use jatayu_core::health::{ManualReading, Metric, Stat, Workout};
use jatayu_core::id::{TrackerId, TranscriptId};
use jatayu_core::library::{Item, Kind, LogEntry, LogEvent};
use jatayu_core::measure::{Observation, ObservedValue, Origin, meetings};
use jatayu_core::model::{local_date_in, system_tz};
use jatayu_core::plan::{Baseline, ExperimentDraft, GoalTarget};
use jatayu_core::task::{BlockSubject, Task, TaskStatus, TimeBlock};
use jatayu_core::tracker::{
    Period, Reading, Tally, Target, Tracker, TrackerKind, TrackerSource, WorkoutMeasure,
};
use jatayu_core::{Area, Goal, Purpose, Vault};
use jatayu_service::command;
use jatayu_service::ctx::{Caller, Ctx, Scope};
use jatayu_service::{Service, domains};
use jiff::{SignedDuration, Span, Timestamp};
use serde_json::{Value, json};

#[allow(dead_code)]
mod support;

/// One tracker, and what must never be read back from it.
struct Kept {
    tracker: TrackerId,
    name: &'static str,
    /// Its figure, where it is one no other record would also come to.
    figure: Option<f64>,
}

struct World {
    svc: Arc<Service>,
    goal: jatayu_core::GoalId,
    experiment: String,
    time: Kept,
    finished: Kept,
    screen: Kept,
    steps: Kept,
    runs: Kept,
    chores: Kept,
    pace: Kept,
    water: Kept,
    reading: jatayu_core::ReadingId,
    _dir: tempfile::TempDir,
}

impl World {
    /// The trackers that read `domain`.
    fn reading(&self, domain: Scope) -> Vec<&Kept> {
        match domain {
            Scope::Library => vec![&self.finished],
            Scope::ScreenTime => vec![&self.screen],
            Scope::Health => vec![&self.steps, &self.runs],
            Scope::Tasks => vec![&self.time, &self.chores],
            Scope::Meetings => vec![&self.pace],
            other => panic!("no source reads {other:?}"),
        }
    }
}

const SOURCE_DOMAINS: [Scope; 5] =
    [Scope::Library, Scope::ScreenTime, Scope::Health, Scope::Tasks, Scope::Meetings];

fn keep(
    vault: &Vault,
    name: &'static str,
    source: TrackerSource,
    purpose: Option<Purpose>,
    figure: Option<f64>,
) -> Kept {
    let mut tracker = Tracker::new(name, TrackerKind::Amount);
    tracker.source = source;
    tracker.purpose = purpose;
    vault.save_tracker(&tracker).unwrap();
    Kept { tracker: tracker.id, name, figure }
}

async fn world() -> World {
    let (svc, dir) = support::vault::service(None);
    let vault = svc.require().unwrap();
    let tz = system_tz();
    let now = Timestamp::now();
    let today = local_date_in(now, &tz);

    let area = Area::new("Life");
    vault.save_area(&area).unwrap();
    let goal = Goal::new(area.id, "Do well");
    vault.save_goal(&goal).unwrap();
    let filed = Some(Purpose::Goal { id: goal.id });

    // Time: 1237 minutes logged against the goal.
    let time = keep(&vault, "Zq-piano-hours", TrackerSource::Time, filed, Some(1237.0));
    let mut block =
        TimeBlock::new(BlockSubject::Adhoc, now - SignedDuration::from_hours(1), 1237, &tz);
    block.local_date = today;
    block.purpose = filed;
    block.kind = jatayu_core::task::BlockKind::Actual;
    vault.save_block(&block).unwrap();

    // Finished: one thing got to the end of.
    let finished =
        keep(&vault, "Zq-books-read", TrackerSource::Finished { kind_id: None }, filed, None);
    let shelf = Kind::new("zq-shelf", "Shelf", "thing");
    vault.save_kind(&shelf).unwrap();
    let item = Item::new(shelf.id, "A book");
    vault.save_item(&item).unwrap();
    vault.save_log(&LogEntry::new(item.id, LogEvent::Finished, today, &tz)).unwrap();

    // Screen time, as a collector reports it.
    let screen = keep(
        &vault,
        "Zq-screen-glare",
        TrackerSource::ScreenTime { category: None, item: None },
        filed,
        None,
    );
    let start = now - SignedDuration::from_mins(50);
    let beats = json!({
        "device": "laptop",
        "collector": "gnome",
        "beats": [{
            "kind": "app",
            "app": "org.gnome.Ptyxis",
            "start": start.to_string(),
            "end": (start + SignedDuration::from_mins(47)).to_string(),
        }],
    });
    svc.call(Ctx::local(), "record_screen_time", beats).await.unwrap();

    // Health: steps and a run.
    let steps = keep(
        &vault,
        "Zq-step-count",
        TrackerSource::Health { metric: Metric::Steps, stat: Stat::Auto },
        filed,
        Some(48_611.0),
    );
    vault
        .add_health_reading(&ManualReading {
            metric: Metric::Steps,
            at: now,
            value: 48_611.0,
            unit: String::new(),
            second: None,
            tz: tz.clone(),
        })
        .unwrap();
    let runs = keep(
        &vault,
        "Zq-long-runs",
        TrackerSource::Workouts { activity: None, measure: WorkoutMeasure::Kilometres },
        filed,
        Some(73.217),
    );
    let workout: Workout = serde_json::from_value(json!({
        "id": uuid::Uuid::now_v7(),
        "activity": "running",
        "start": (now - SignedDuration::from_hours(3)).to_string(),
        "end": (now - SignedDuration::from_hours(2)).to_string(),
        "distanceM": 73_217.0,
        "createdAt": now.to_string(),
        "updatedAt": now.to_string(),
    }))
    .unwrap();
    vault.save_workout(&workout).unwrap();

    // Tasks finished.
    let chores = keep(&vault, "Zq-chores-done", TrackerSource::TasksDone, None, None);
    let mut task = Task::new("Sweep");
    task.status = TaskStatus::Done;
    task.completed_at = Some(now);
    vault.save_task(&task).unwrap();

    // Speaking pace in one meeting.
    let pace = keep(
        &vault,
        "Zq-talking-speed",
        TrackerSource::Measure { measure: meetings::PACE.into(), only: Vec::new() },
        filed,
        Some(217.25),
    );
    vault
        .put_observation(&Observation {
            origin: Origin::transcript(TranscriptId::new()),
            at: now,
            until: None,
            tz: tz.clone(),
            local_date: today,
            values: [(
                meetings::PACE.to_string(),
                ObservedValue { value: 217.25, method: "voiced.1".into() },
            )]
            .into(),
            context: Default::default(),
            projector: 1,
            origin_updated_at: now,
        })
        .unwrap();

    // And one by hand, which every holder of Trackers may see.
    let water = keep(&vault, "Zq-water-cups", TrackerSource::Manual, filed, Some(4111.0));
    let reading = Reading::on(water.tracker, today, 4111.0);
    vault.save_reading(&reading).unwrap();

    let all = [&time, &finished, &screen, &steps, &runs, &chores, &pace, &water];
    let mut goal = vault.goal(goal.id).unwrap();
    goal.targets = all
        .iter()
        .map(|k| GoalTarget {
            metric: k.tracker,
            target: Target {
                min: Some(1.0),
                max: None,
                per: Period::Week,
                tally: Tally::Value,
                tiny: None,
            },
            karma: Some(3),
        })
        .collect();
    vault.save_goal(&goal).unwrap();

    let ago = |days: i64| today.saturating_sub(Span::new().days(days));
    let experiment = vault
        .start_experiment(
            goal.id,
            ExperimentDraft {
                question: "Does it help?".into(),
                measures: all.iter().map(|k| k.tracker).collect(),
                deciding: None,
                exposure: None,
                baseline: Baseline::Window { from: ago(20), to: ago(1) },
                check_by: today.saturating_add(Span::new().days(10)),
                changes: Vec::new(),
            },
            today,
        )
        .unwrap();

    World {
        goal: goal.id,
        experiment: experiment.id,
        time,
        finished,
        screen,
        steps,
        runs,
        chores,
        pace,
        water,
        reading: reading.id,
        svc,
        _dir: dir,
    }
}

/// Every scope but `kept_from`, and neither `All` nor `Any`.
fn without(kept_from: Scope) -> Ctx {
    let scopes = [
        Scope::Journals,
        Scope::Notes,
        Scope::Templates,
        Scope::Tasks,
        Scope::Calendars,
        Scope::Library,
        Scope::Trackers,
        Scope::Purpose,
        Scope::Accounts,
        Scope::Mail,
        Scope::Agent,
        Scope::Quick,
        Scope::Meetings,
        Scope::News,
        Scope::Money,
        Scope::ScreenTime,
        Scope::Files,
        Scope::Health,
    ]
    .into_iter()
    .filter(|s| *s != kept_from)
    .collect();
    Ctx { caller: Caller::Device("a-client".into()), scopes, ..Ctx::local() }
}

/// Where in `value` `kept` is told, if it is.
fn told(value: &Value, kept: &Kept) -> Option<String> {
    let is_figure = |v: f64| kept.figure.is_some_and(|f| (v - f).abs() < 1e-6);
    match value {
        Value::String(s) => {
            let figure = kept.figure.map(|f| f.to_string());
            let names = s.contains(kept.name);
            // A figure said in words stands apart, not inside an id.
            let says = figure.is_some_and(|f| {
                s.split(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '-'))
                    .any(|word| word.trim_end_matches('.') == f)
            });
            (names || says).then(|| s.clone())
        }
        Value::Number(n) => n.as_f64().filter(|v| is_figure(*v)).map(|v| v.to_string()),
        Value::Array(items) => items.iter().find_map(|v| told(v, kept)),
        Value::Object(map) => map.values().find_map(|v| told(v, kept)),
        _ => None,
    }
}

fn assert_silent(answer: &Value, world: &World, kept_from: Scope, asked: &str) {
    for kept in world.reading(kept_from) {
        assert_eq!(
            told(answer, kept),
            None,
            "without {kept_from:?}, {asked} told of {}",
            kept.name
        );
    }
}

/// The arguments each read of the modules a tracker's figures pass through is
/// asked with: every one there is, so that a new one has to be added here.
fn arguments(world: &World, name: &str) -> Vec<Value> {
    let today = local_date_in(Timestamp::now(), &system_tz());
    let ago = |days: i64| today.saturating_sub(Span::new().days(days));
    let goal = world.goal;
    let trackers: Vec<TrackerId> = [
        &world.time,
        &world.finished,
        &world.screen,
        &world.steps,
        &world.runs,
        &world.chores,
        &world.pace,
        &world.water,
    ]
    .iter()
    .map(|k| k.tracker)
    .collect();
    let measures: Vec<Value> = [
        "meetings.pace",
        "health.steps",
        "workouts.kilometres",
        "screentime.minutes",
        "time.minutes",
        "library.finished",
        "tasks.done",
    ]
    .iter()
    .map(|m| json!({ "measure": m }))
    .collect();
    let points =
        json!({ "from": ago(30), "to": today, "trackers": trackers, "measures": measures });
    let window = json!({ "from": ago(30), "to": today });
    let readings =
        |ids: &[TrackerId]| json!({ "query": { "from": ago(30), "to": today, "trackerIds": ids } });
    match name {
        "list_readings" | "tracker_days" => {
            let mut out = vec![json!({ "query": {} }), readings(&[])];
            out.extend(trackers.iter().map(|id| readings(&[*id])));
            out
        }
        "new_tracker" => vec![json!({ "name": "New", "kind": "amount" })],
        "list_goals" => vec![json!({ "query": {} })],
        "get_goal" | "goal_activity" | "goal_progress" => vec![json!({ "id": goal })],
        "new_area" => vec![json!({ "name": "Work" })],
        "new_goal" => vec![json!({ "areaId": uuid::Uuid::now_v7(), "title": "Another" })],
        "time_by_purpose" | "karma" => vec![window],
        "experiment_numbers" => {
            vec![json!({ "goal": goal, "experiment": world.experiment })]
        }
        "measure_points" => vec![json!({ "query": points })],
        "measure_summary" => ["day", "week", "month"]
            .iter()
            .map(|bucket| json!({ "query": points, "bucket": bucket }))
            .collect(),
        "glance" => vec![json!({ "stats": ["karmaToday", "goalProgress"] })],
        "quick_reading_from_line" => vec![json!({ "line": "a glass of water" })],
        _ => vec![json!({})],
    }
}

#[tokio::test]
async fn no_command_tells_of_a_tracker_that_reads_a_domain_the_caller_lacks() {
    let world = world().await;
    let names: Vec<&str> = [
        domains::trackers::COMMANDS,
        domains::purpose::COMMANDS,
        domains::measures::COMMANDS,
        domains::karma::COMMANDS,
        domains::quick::COMMANDS,
        domains::glance::COMMANDS,
        domains::briefs::COMMANDS,
        domains::insights::COMMANDS,
    ]
    .into_iter()
    .flatten()
    .map(|c| c.name)
    // Reads elsewhere that answer about trackers or goals.
    .chain(["list_trash", "boards", "search", "list_changes", "list_notices", "tray_summary"])
    .filter(|name| command::find(name).is_some_and(|c| c.effect == Effect::Read && !c.streams))
    .collect();

    for kept_from in SOURCE_DOMAINS {
        for name in &names {
            // `time_by_purpose`, `goal_activity` and `goal_progress` count
            // minutes of logged time by area and goal for anybody who may
            // read Purpose: the shape of a life is that scope's own, whether
            // or not a tracker counts the same minutes. So the 1237 they say
            // is not the tracker's to keep; its name still is.
            let time_by_shape = kept_from == Scope::Tasks
                && ["time_by_purpose", "goal_activity", "goal_progress"].contains(name);
            for args in arguments(&world, name) {
                let answer = match world.svc.call(without(kept_from), name, args.clone()).await {
                    Ok(answer) => answer,
                    Err(e) => json!(e.message),
                };
                if time_by_shape {
                    let said = format!("{name} {args}");
                    assert_eq!(told(&answer, &Kept { figure: None, ..world.time }), None, "{said}");
                    assert_eq!(told(&answer, &world.chores), None, "{said}");
                } else {
                    assert_silent(&answer, &world, kept_from, &format!("{name} {args}"));
                }
            }
        }
    }
}

/// A target says a goal is there and what it aims at, which is Purpose's to
/// say. Empty, not refused: the days read beside it are still theirs.
#[tokio::test]
async fn measured_targets_are_none_for_a_caller_without_purpose() {
    let world = world().await;
    let asked = |ctx| world.svc.call(ctx, "measured_targets", json!({}));
    let owner = asked(Ctx::local()).await.unwrap();
    assert_eq!(owner.as_array().map(Vec::len), Some(1), "{owner}");
    assert_eq!(asked(without(Scope::Purpose)).await.unwrap(), json!([]));
}

/// The owner is told, so that silence above is the scope's doing and not an
/// empty vault's.
#[tokio::test]
async fn the_owner_is_told_every_tracker_and_its_figure() {
    let world = world().await;
    let list = world.svc.call(Ctx::local(), "list_trackers", json!({})).await.unwrap();
    for kept_from in SOURCE_DOMAINS {
        for kept in world.reading(kept_from) {
            assert!(told(&list, &Kept { figure: None, ..*kept }).is_some(), "{}", kept.name);
        }
    }
    let mut said = Vec::new();
    for args in arguments(&world, "tracker_days") {
        said.push(world.svc.call(Ctx::local(), "tracker_days", args).await.unwrap());
    }
    let said = Value::Array(said);
    for kept_from in SOURCE_DOMAINS {
        for kept in world.reading(kept_from).into_iter().filter(|k| k.figure.is_some()) {
            let number = Kept { name: "\u{1}", ..*kept };
            assert!(told(&said, &number).is_some(), "{} has no figure to hide", kept.name);
        }
    }
}

#[tokio::test]
async fn no_tool_tells_of_a_tracker_that_reads_a_domain_the_caller_lacks() {
    let world = world().await;
    for kept_from in SOURCE_DOMAINS {
        for tool in tools::catalog().iter().filter(|t| t.effect == Effect::Read) {
            // The tools that reach outside this computer are not asked: none
            // of them reads a tracker.
            if tool.name.contains("web") || tool.name.starts_with("fetch") {
                continue;
            }
            for arguments in tool_arguments(&world, tool.name) {
                let call = json!({ "name": tool.name, "arguments": &arguments });
                let answer = match world.svc.call(without(kept_from), "run_tool", call).await {
                    Ok(answer) => answer,
                    Err(e) => json!(e.message),
                };
                // As above: minutes by area and goal are Purpose's own.
                let shape = kept_from == Scope::Tasks
                    && ["list_goals", "goal_progress", "time_by_area", "overview"]
                        .contains(&tool.name);
                if shape {
                    let time = Kept { figure: None, ..world.time };
                    assert_eq!(told(&answer, &time), None, "{}", tool.name);
                    assert_eq!(told(&answer, &world.chores), None, "{}", tool.name);
                } else {
                    let asked = format!("{} {arguments}", tool.name);
                    assert_silent(&answer, &world, kept_from, &asked);
                }
            }
        }
    }
}

fn tool_arguments(world: &World, name: &str) -> Vec<Value> {
    let each = |key: &str| -> Vec<Value> {
        SOURCE_DOMAINS
            .iter()
            .flat_map(|d| world.reading(*d))
            .map(|k| json!({ key: k.tracker }))
            .collect()
    };
    let mut out = vec![json!({})];
    match name {
        "tracker_summary" | "list_readings" | "habit_stats" => out.extend(each("tracker_id")),
        "list_goals" => out.push(json!({ "include_activity": true })),
        "goal_progress" => out.push(json!({ "goal": world.goal })),
        "experiment_numbers" => {
            out.push(json!({ "goal": world.goal, "experiment": world.experiment }));
        }
        "show_board" => out.push(json!({ "board": "overview" })),
        "search" => out.push(json!({ "query": "Zq" })),
        "period_numbers" | "read_numbers" | "numbers" => out.push(json!({ "period": "week" })),
        _ => {}
    }
    out
}

#[tokio::test]
async fn a_write_to_a_tracker_out_of_reach_finds_nothing() {
    let world = world().await;
    let today = local_date_in(Timestamp::now(), &system_tz());
    let vault = world.svc.require().unwrap();
    for kept_from in SOURCE_DOMAINS {
        for kept in world.reading(kept_from) {
            let id = kept.tracker;
            let water = world.water.tracker;
            let stored = vault
                .trackers(&jatayu_core::measure::Access::everything())
                .unwrap()
                .into_iter()
                .find(|t| t.id == id)
                .unwrap();
            let mut renamed = stored.clone();
            renamed.source = TrackerSource::Manual;
            let mut goal = vault.goal(world.goal).unwrap();
            goal.targets
                .iter_mut()
                .filter(|t| t.metric == id)
                .for_each(|t| t.target.min = Some(2.0));
            let mut moved = Reading::on(id, today, 1.0);
            moved.id = world.reading;
            for (name, args) in [
                ("log_reading", json!({ "trackerId": id, "value": 1, "date": today })),
                ("save_reading", json!({ "reading": Reading::on(id, today, 1.0) })),
                ("save_reading", json!({ "reading": moved })),
                ("merge_trackers", json!({ "from": id, "into": water })),
                ("merge_trackers", json!({ "from": water, "into": id })),
                ("delete_tracker", json!({ "id": id })),
                ("save_tracker", json!({ "tracker": renamed })),
                ("save_goal", json!({ "goal": goal })),
                ("save_goals", json!({ "goals": [goal] })),
                (
                    "start_experiment",
                    json!({ "goal": world.goal, "draft": {
                        "question": "Again?",
                        "measures": [id],
                        "baseline": { "kind": "collect", "days": 3 },
                        "checkBy": today.saturating_add(Span::new().days(30)),
                    }}),
                ),
            ] {
                let e = world
                    .svc
                    .call(without(kept_from), name, args)
                    .await
                    .expect_err(&format!("without {kept_from:?}, {name} on {}", kept.name));
                assert_eq!(e.code, "not_found", "without {kept_from:?}, {name}: {e:?}");
                assert!(!e.message.contains(kept.name), "{e:?}");
            }
            for (name, arguments) in [
                ("log_reading", json!({ "tracker_id": id, "value": 1 })),
                ("set_check_in", json!({ "tracker": id, "question": "How was it?" })),
                (
                    "set_target",
                    json!({ "goal": world.goal, "tracker": id, "per": "day", "min": 1 }),
                ),
            ] {
                let call = json!({ "name": name, "arguments": arguments });
                let e = world.svc.call(without(kept_from), "run_tool", call).await.expect_err(name);
                assert!(!e.message.contains(kept.name), "{name}: {e:?}");
            }
            assert_eq!(
                vault
                    .trackers(&jatayu_core::measure::Access::everything())
                    .unwrap()
                    .into_iter()
                    .find(|t| t.id == id)
                    .as_ref(),
                Some(&stored),
                "without {kept_from:?}, {} is as it was",
                kept.name
            );
        }
    }
}

#[tokio::test]
async fn naming_a_source_out_of_reach_is_refused_by_its_scope() {
    let world = world().await;
    for (kept_from, source) in [
        (Scope::Tasks, json!({ "type": "time" })),
        (Scope::Health, json!({ "type": "workouts" })),
        (Scope::Meetings, json!({ "type": "measure", "measure": "meetings.pace" })),
    ] {
        let mut tracker = serde_json::to_value(Tracker::new("Mine", TrackerKind::Amount)).unwrap();
        tracker["source"] = source;
        let e = world
            .svc
            .call(without(kept_from), "save_tracker", json!({ "tracker": tracker }))
            .await
            .expect_err("refused");
        assert_eq!(e.code, "forbidden", "{e:?}");
        assert!(e.message.contains(kept_from.as_str()), "{}", e.message);
    }
}
