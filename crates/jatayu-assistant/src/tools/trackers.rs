//! What a day produced in numbers rather than in prose: habits, doses,
//! symptoms, counts.

use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

use super::{
    Args, Domain, Hears, Keeps, Recoverable, Tool, ToolContext, Window, access, day, decimal,
    describe_by_id, empty_schema, flag, limit_arg, log_change, number, one_of, resolve_purpose,
    run_delete, schema, text,
};
use jatayu_core::agent::changes::{Before, ChangeArea};
use jatayu_core::error::{Error, Result};
use jatayu_core::health::report::resolve_stat;
use jatayu_core::health::{Metric, Stat, units};
use jatayu_core::id::{GoalId, KindId, ReadingId, TrackerId};
use jatayu_core::karma::HABIT_LIMIT;
use jatayu_core::measure::{
    self, Bucket, Circumstance, CountedTarget, MeasureInfo, Only, Point, PointQuery, eloquence,
    meetings,
};
use jatayu_core::plan::{GoalTarget, TargetLine};
use jatayu_core::purpose::Purpose;
use jatayu_core::store::purpose::GoalQuery;
use jatayu_core::store::trackers::ReadingQuery;
use jatayu_core::timestamped::Timestamped;
use jatayu_core::tracker::{
    Aggregate, MAX_QUESTION_CHARS, Period, Reading, Standing, Tally, Target, TargetProgress,
    Tracker, TrackerKind, TrackerSource, format_number,
};
use jiff::civil::Date;

const PERIODS: [&str; 5] = ["day", "week", "month", "quarter", "year"];

pub(super) static TOOLS: &[Tool] = &[
    Tool {
        hears: Some(Hears::Own),
        ..tool!(
            "list_trackers",
            Read,
            Trackers,
            empty_schema(),
            "What this vault records in numbers rather than prose \u{2014} habits, doses, \
             symptoms, counts \u{2014} with what each one's values mean, which goal or area \
             it is filed under, and the targets on goals that name it (e.g. 'at most 60 min \
             a day', 'at least 12 a year'), each measured over its current period: the period's dates, the \
             value so far, whether that is short, within or over, and for a period longer \
             than a day what an even pace would have reached by today. Weeks run Monday \
             to Sunday. A tracker whose source is not 'manual' is worked out from other \
             records \u{2014} 'time' is minutes of logged time filed under its goal or \
             area, 'finished' is library items finished or re-read, 'health' is a day's \
             figure from the Health app and 'measures' says which, 'workouts' counts \
             sessions, minutes or kilometres of workouts, 'tasksDone' counts tasks \
             finished and 'measure' follows something an app measures at each event, such \
             as speaking pace in meetings (`measures` says what, and its unit) \u{2014} and \
             cannot be logged to. A tracker with a `question` is \
             one you ask by hand to take a reading.",
            run_list_trackers
        )
    },
    Tool {
        keeps: Some(Keeps::Always),
        ..tool!(
            "create_tracker",
            Write,
            Trackers,
            schema(
                vec![
                    ("name", text("What is being recorded, e.g. 'Water', 'Creatine', 'Flossed'.")),
                    (
                        "kind",
                        one_of(
                            "'check' for a yes/no habit, 'amount' for a quantity (the \
                             default), 'dose' for medication taken in the unit given, 'scale' \
                             for a rating out of `scale_max`.",
                            &["check", "amount", "dose", "scale"]
                        )
                    ),
                    (
                        "unit",
                        text("The unit, e.g. 'min', 'glasses', 'mg'. Empty for a plain count.")
                    ),
                    ("scale_max", decimal("For 'scale': the top of the rating. Defaults to 10.")),
                    (
                        "question",
                        text(
                            "What to ask to take a reading, in one line, for something nothing \
                             else measures: 'How present were you with the kids this week, 1 \
                             to 5?'. The answer is logged with log_reading."
                        )
                    ),
                    ("goal_id", text("File it under this goal, from list_goals.")),
                    ("area_id", text("Or under this area directly, from list_areas.")),
                    ("measure", observed_measure_schema()),
                ],
                &["name"]
            ),
            "Start tracking something new by hand \u{2014} a habit, a dose, a count \u{2014} \
             so there is a tracker log_reading can record against afterwards. Refuses a \
             second tracker of a name already in use; log_reading against the existing \
             one instead, or tracker_summary to see what it already holds. File it under \
             a goal or area straight away with goal_id or area_id, or leave both out and \
             file it later with set_purpose. A target on it is set on a goal with \
             set_target. Trackers already worked out from logged time, tasks, workouts or \
             Health \u{2014} list_trackers names their sources \u{2014} are not made here. \
             To follow something an app measures, give `measure` and leave out the kind, \
             unit and question.",
            run_create_tracker
        )
    },
    Tool {
        keeps: Some(Keeps::No),
        ..tool!(
            "log_reading",
            Write,
            Trackers,
            schema(
                vec![
                    ("tracker_id", text("From list_trackers.")),
                    ("value", decimal("The number. For a yes/no tracker, 1 or 0.")),
                    ("date", day("The day it belongs to. Defaults to today.")),
                    ("note", text("Anything worth noting alongside it.")),
                ],
                &["tracker_id", "value"]
            ),
            "Record one reading against a tracker. The value is clamped to whatever \
             the tracker's scale allows. Only for trackers whose source is 'manual': \
             the others are worked out from time blocks and the library, and are \
             changed by logging time or finishing something there. Not for a health \
             measurement (log_health_reading), a meal (log_meal), a dose (log_dose) or a \
             line in a library item's history (log_item).",
            run_log_reading
        )
    },
    Tool {
        keeps: Some(Keeps::No),
        ..tool!(
            "update_reading",
            Write,
            Trackers,
            schema(
                vec![
                    ("reading_id", text("From list_readings.")),
                    ("value", decimal("The corrected number. For a yes/no tracker, 1 or 0.")),
                    ("date", day("The corrected day it belongs to.")),
                    ("note", text("Replaces the note entirely.")),
                ],
                &["reading_id"]
            ),
            "Correct a reading that was logged wrong \u{2014} the wrong number, the wrong \
             day, or a note that needs fixing \u{2014} rather than leaving a bad row \
             beside a good one. Give only what changed. The value is clamped to the \
             tracker's scale the same way log_reading already clamps it, and moving a \
             reading to a different day drops whatever time of day it carried. Refused for a \
             reading on a derived tracker ('time', 'finished' in list_trackers): there \
             is no row there to correct, only the time blocks or the library log it was \
             worked out from.",
            run_update_reading
        )
    },
    Tool {
        keeps: Some(Keeps::No),
        recoverable: Recoverable::Yes,
        ..tool!(
            "delete_reading",
            Destructive,
            Trackers,
            schema(vec![("reading_id", text("From list_readings."))], &["reading_id"]),
            "Delete one reading that should never have been logged \u{2014} not a \
             correction, which is update_reading. Refused for a reading on a derived \
             tracker ('time', 'finished' in list_trackers): there is no row there to \
             delete, only the time blocks or the library log it was worked out from \
             \u{2014} change those instead if they are wrong.",
            run_delete_reading,
            Some(describe_delete_reading)
        )
    },
    Tool {
        hears: Some(Hears::Own),
        ..tool!(
            "tracker_summary",
            Read,
            Trackers,
            schema(
                vec![
                    ("tracker_id", text("From list_trackers. Omit for every tracker.")),
                    ("from", day("Start of the window, inclusive. Defaults to 30 days back.")),
                    ("to", day("End of the window, inclusive. Defaults to today.")),
                ],
                &[]
            ),
            "One row per tracker per day over a window, already aggregated. Use this \
             rather than reading every reading: it is what answers 'how has my sleep \
             been' without pulling a year of rows through the conversation. Derived \
             trackers ('time', 'finished') are included, one row per day they have \
             anything. A tracker that follows a measure has its day's own number (a \
             median, for most) and `measured` says it over the whole window: quote that, \
             and never add such numbers up. For how a target is going this period, list_trackers or \
             list_goals with include_activity already says.",
            run_tracker_summary
        )
    },
    Tool {
        hears: Some(Hears::Own),
        ..tool!(
            "list_readings",
            Read,
            Trackers,
            schema(
                vec![
                    ("tracker_id", text("From list_trackers. Omit for every tracker.")),
                    ("from", day("Start of the window, inclusive. Defaults to 30 days back.")),
                    ("to", day("End of the window, inclusive. Defaults to today.")),
                    ("timed_only", flag("Only readings that know their time of day.")),
                    limit_arg(),
                ],
                &[]
            ),
            "Every individual reading over a window, with its id, its day and \u{2014} \
             where it is known \u{2014} its time. Prefer tracker_summary for 'how has my \
             sleep been': this is for questions that need the readings themselves, such \
             as each meeting a measured tracker was worked out from (in `points`, newest \
             last, with what was true at the time), lining up the days one thing happened against what another said the day \
             after, or finding the id of one to fix with update_reading or delete it \
             with delete_reading.",
            run_list_readings
        )
    },
    Tool {
        keeps: Some(Keeps::Always),
        ..tool!(
            "set_target",
            Write,
            Trackers,
            schema(
                vec![
                    (
                        "goal",
                        text(
                            "The goal the target belongs to: its id or exact title, from list_goals."
                        )
                    ),
                    (
                        "tracker",
                        text(
                            "The tracker that measures it: its id or exact name, from \
                             list_trackers. Or leave it out and give `measure`."
                        )
                    ),
                    ("measure", set_target_measure_schema()),
                    (
                        "shelf_id",
                        text(
                            "For 'finished': which shelf. From list_shelves. Omit for every shelf."
                        )
                    ),
                    (
                        "screen_category",
                        text(
                            "For 'screen': only this screen time category, by name, e.g. 'Social'."
                        )
                    ),
                    (
                        "screen_item",
                        text(
                            "For 'screen': only this app or site, as screen_time names it \
                             (app:firefox, site:youtube.com) or by its name or web address."
                        )
                    ),
                    (
                        "health_metric",
                        text(
                            "For 'health': which measurement, by its key, e.g. steps, \
                             resting_heart_rate, weight, blood_glucose, active_energy, sleep_stage."
                        )
                    ),
                    (
                        "health_stat",
                        one_of(
                            "For 'health': how a day is worked out. Defaults to the metric's own \
                             (steps add up, heart rate averages, weight takes the last reading). \
                             in_range is the share of the day inside health_low..health_high, as \
                             a percentage.",
                            &["auto", "sum", "mean", "min", "max", "last", "count", "in_range"]
                        )
                    ),
                    (
                        "health_low",
                        decimal(
                            "For health_stat in_range: the bottom of the range, in their unit."
                        )
                    ),
                    (
                        "health_high",
                        decimal("For health_stat in_range: the top of the range, in their unit.")
                    ),
                    (
                        "activity",
                        text(
                            "For 'workouts': only this activity, e.g. running, cycling, \
                             strength_training, yoga. Omit for every workout."
                        )
                    ),
                    (
                        "workout_measure",
                        one_of(
                            "For 'workouts': what to count. Kilometres come from the \
                             workout's recorded distance.",
                            &["sessions", "minutes", "kilometres"]
                        )
                    ),
                    ("name", text("For 'new': what is being recorded, e.g. 'TV'.")),
                    (
                        "question",
                        text(
                            "For 'new': what to ask to take a reading by hand, in one line, e.g. \
                             'How present were you with the kids this week, 1 to 5?'."
                        )
                    ),
                    ("unit", text("For 'new': the unit, e.g. 'min', 'pages'. Empty for a count.")),
                    (
                        "kind",
                        one_of(
                            "For 'new': 'check' for a yes/no habit, 'amount' for a quantity \
                             (the default), 'dose' for medication, 'scale' for a rating \
                             out of 10.",
                            &["check", "amount", "dose", "scale"]
                        )
                    ),
                    ("per", one_of("The calendar period the target is counted over.", &PERIODS)),
                    ("min", decimal("At least this much per period. In the tracker's unit.")),
                    ("max", decimal("At most this much per period. In the tracker's unit.")),
                    (
                        "tally",
                        one_of(
                            "What the target counts: 'value' adds values up (the default), \
                             'days' counts days with something recorded.",
                            &["value", "days"]
                        )
                    ),
                    (
                        "tiny",
                        decimal(
                            "The tiny version of a target with a `min`: a smaller amount, above \
                             zero and below `min`, that still keeps the habit alive on a hard day \
                             (5 minutes of a 30-minute walk). It counts as kept for streaks, \
                             consistency and Karma. 0 or null clears it; leave it out to keep \
                             what is there."
                        )
                    ),
                    (
                        "karma",
                        number(
                            "Points a day for keeping it (a cost, when negative), clamped to \
                             \u{00b1}50. Null clears it; leave it out to keep what is there."
                        )
                    ),
                    (
                        "remove",
                        flag(
                            "Remove the goal's target on this tracker for this period instead of setting it."
                        )
                    ),
                ],
                &["goal", "per"]
            ),
            "Say how much of something a goal is measured by, per day, week, month, quarter \
             or year, naming the `tracker` that counts it or, when none does yet, the \
             `measure` to make one under the goal: 'between 1 and 2 hours of piano a week' is \
             the piano goal, measure 'time', per week, min 60, max 120; 'twelve books this \
             year' is measure 'finished' on the books shelf, per year, min 12; 'under an hour \
             of social media a day' is measure 'screen', screen_category 'Social', per day, max \
             60; 'eight thousand steps a day' is measure 'health', health_metric 'steps', per \
             day, min 8000; 'glucose in range 70% of the time' is measure 'health', \
             health_metric 'blood_glucose', health_stat 'in_range', health_low 70, health_high \
             180 in their glucose unit, per day, min 70; 'no more than an hour of TV a day' is \
             measure 'new', name 'TV', unit 'min', per day, max 60. A measure that already has \
             a tracker (time on the same goal, the same shelf, the same screen time, the same \
             health metric, a tracker of the same name) reuses it rather than making another. \
             Time is always in minutes, and a health target's min and max are in the unit \
             list_trackers gives that tracker (kilograms, not pounds), a share in range being a \
             percentage. The target lives on the goal: one per tracker, period and tally, so \
             setting one again replaces it. Give min, max or both. Only in a conversation with \
             them: how a goal is measured is theirs to say.",
            run_set_target
        )
    },
    Tool {
        keeps: Some(Keeps::Always),
        ..tool!(
            "set_check_in",
            Write,
            Trackers,
            schema(
                vec![
                    ("tracker", text("A tracker's id, or its exact name. From list_trackers.")),
                    (
                        "question",
                        text(
                            "What to ask to take a reading, in one line, e.g. 'How present \
                             were you with the kids this week, 1 to 5?'."
                        )
                    ),
                    ("clear", flag("Take the question off instead of setting one.")),
                ],
                &["tracker"]
            ),
            "Give a tracker you record by hand a question to ask, for what nothing measures: \
             the answer is logged with log_reading. Only a tracker whose source is 'manual' -- \
             one worked out from time, tasks, workouts or Health already counts itself. A new \
             one is made with create_tracker, a 'scale' kind and its question.",
            run_set_check_in
        )
    },
];

// ---- measures -------------------------------------------------------------

/// Can a tracker be made that follows this as it is observed?
fn is_followed(info: &MeasureInfo) -> bool {
    info.observed && info.offered
}

/// The measures a tracker can follow as they are observed.
fn observed_measures() -> impl Iterator<Item = &'static MeasureInfo> {
    measure::catalogue().iter().filter(|m| is_followed(m))
}

/// The observed measures of `keys`, as a schema's description lists them.
fn measure_list<'a>(keys: impl Iterator<Item = &'a &'static MeasureInfo>) -> String {
    keys.map(|m| {
        let unit = if m.unit.is_empty() { String::new() } else { format!(", {}", m.unit) };
        format!("'{}' ({}{unit})", m.key, m.name.to_lowercase())
    })
    .collect::<Vec<_>>()
    .join(", ")
}

/// What the observed measures are, for a description: what may be brought up
/// freely, then the scores.
fn measures_described() -> String {
    let (scores, plain): (Vec<&MeasureInfo>, Vec<&MeasureInfo>) =
        observed_measures().partition(|m| eloquence::ALL.contains(&m.key.as_ref()));
    format!(
        "{}; and, only where the person has turned scoring on, {}",
        measure_list(plain.iter()),
        measure_list(scores.iter())
    )
}

fn observed_measure_schema() -> Value {
    let keys: Vec<&str> = observed_measures().map(|m| m.key.as_ref()).collect();
    one_of(
        &format!(
            "Follow something an app measures at each event, by its key: {}.",
            measures_described()
        ),
        &keys,
    )
}

fn set_target_measure_schema() -> Value {
    let mut values = vec!["time", "finished", "screen", "health", "workouts", "tasks_done", "new"];
    // No target can be set on a loudness, so it is not offered one.
    values.extend(
        observed_measures().map(|m| m.key.as_ref()).filter(|key| *key != meetings::LOUDNESS),
    );
    one_of(
        &format!(
            "Instead of `tracker`, what to count: 'time' is minutes of logged time filed under \
             the goal; 'finished' is things finished off a shelf (a re-read counts); 'screen' \
             is minutes of screen time from the Screen time app, all of it or narrowed by \
             `screen_category` or `screen_item`; 'health' is a day's figure from the Health \
             app, named by `health_metric` (or written 'health:<metric>'); 'workouts' counts \
             workouts from the Health app -- `workout_measure` sessions (the default), minutes \
             or kilometres, of one `activity` or of all; 'tasks_done' counts tasks finished, \
             those filed under the goal; 'new' makes a tracker recorded by hand, named by \
             `name`. Or what an app measures at each event, by its key, where a period's \
             number is made of every event in it: {}.",
            measures_described()
        ),
        &values,
    )
}

/// The observed measure `key` names, if this call may follow it.
fn observed_measure(
    ctx: &ToolContext<'_>,
    args: &Args<'_>,
    key: &str,
) -> Result<&'static MeasureInfo> {
    let missing = || args.bad(format!("there is no measure called {key:?}"));
    let info = measure::find(key).filter(|m| is_followed(m)).ok_or_else(missing)?;
    let allowed = access(ctx);
    if !allowed.reads(info.domain) {
        return Err(refuse_measuring(args, info.domain));
    }
    let score = eloquence::ALL.contains(&key);
    if !allowed.measure(info) || (score && ctx.vault.eloquence_trusted()?.is_none()) {
        return Err(missing());
    }
    Ok(info)
}

fn refuse_measuring(args: &Args<'_>, domain: Domain) -> Error {
    args.bad(format!(
        "this connection may not see {}, so it cannot measure anything from it",
        domain.label()
    ))
}

/// The domain a `measure` argument of `set_target` reads. `None` for one
/// recorded by hand, and for a word that names nothing.
fn measure_domain(measure: &str) -> Option<Domain> {
    match measure {
        m if is_health(m) => Some(Domain::Health),
        "workouts" => Some(Domain::Health),
        "screen" => Some(Domain::ScreenTime),
        "time" | "tasks_done" => Some(Domain::Tasks),
        "finished" => Some(Domain::Library),
        key => measure::find(key).filter(|m| is_followed(m)).map(|m| m.domain),
    }
}

/// A new tracker's source, unit and icon for an observed measure.
fn follow(tracker: &mut Tracker, info: &MeasureInfo) {
    tracker.source = TrackerSource::Measure { measure: info.key.to_string(), only: Vec::new() };
    tracker.unit = info.unit.to_string();
    tracker.icon = "headphones".into();
}

fn stat_of_events(stat: Aggregate) -> &'static str {
    match stat {
        Aggregate::Sum => "total",
        Aggregate::Count => "count",
        Aggregate::Mean => "mean",
        Aggregate::Median => "median",
        Aggregate::Min => "lowest",
        Aggregate::Max => "highest",
        Aggregate::Last => "latest",
    }
}

fn events_word(info: &MeasureInfo, count: usize) -> &'static str {
    match (info.domain, count) {
        (Domain::Meetings, 1) => "meeting",
        (Domain::Meetings, _) => "meetings",
        (_, 1) => "event",
        _ => "events",
    }
}

/// What a measured tracker measures, in a sentence.
fn measured_words(info: &MeasureInfo, only: &[Only]) -> String {
    let mut out = format!(
        "{}: the {} of each day's {}",
        info.name,
        stat_of_events(info.stat),
        events_word(info, 2)
    );
    if !info.unit.is_empty() {
        out.push_str(&format!(", in {}", info.unit));
    }
    for o in only {
        let is = match &o.is {
            Circumstance::Text(text) => text.clone(),
            Circumstance::Flag(flag) => flag.to_string(),
            Circumstance::Mixed => "mixed".into(),
        };
        out.push_str(&format!("; only where {} is {is}", o.key.replace('_', " ")));
    }
    out
}

fn tenth(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// What a measured tracker's points come to by its own aggregate, never
/// added up unless that is it: "median 142 wpm over 6 meetings". One line for
/// each lot that may be put into one number: a way of measuring, and for a
/// loudness a microphone. An amount is one line, whatever way each was
/// measured; a point like no other is in none.
fn summed_up(tracker: &Tracker, points: &[&Point]) -> Vec<String> {
    let Some(info) = tracker.source.measure() else { return Vec::new() };
    let mut lots: BTreeMap<_, Vec<f64>> = BTreeMap::new();
    for p in points {
        if let Some(like) = p.like_for(tracker.aggregate()) {
            lots.entry(like).or_default().push(p.value);
        }
    }
    let methods = lots.keys().map(|(method, _)| method).collect::<BTreeSet<_>>().len();
    lots.iter()
        .filter_map(|(&(method, within), values)| {
            let value = measure::reduce(values, tracker.aggregate())?;
            let unit =
                if tracker.unit.is_empty() { String::new() } else { format!(" {}", tracker.unit) };
            let mut line = format!(
                "{} {}{unit} over {} {}",
                stat_of_events(tracker.aggregate()),
                format_number(tenth(value)),
                values.len(),
                events_word(&info, values.len())
            );
            if let Some((within, key)) = within.zip(info.within) {
                line.push_str(&format!(" ({key}: {within})"));
            }
            if let Some(method) = method.filter(|_| methods > 1) {
                line.push_str(&format!(" (measured as {method})"));
            }
            Some(line)
        })
        .collect()
}

/// Every point of `trackers` from `from` to `to`, oldest first.
fn points_of(
    ctx: &ToolContext<'_>,
    trackers: &[&Tracker],
    from: Date,
    to: Date,
) -> Result<Vec<Point>> {
    if trackers.is_empty() {
        return Ok(Vec::new());
    }
    let query = PointQuery {
        from,
        to,
        trackers: trackers.iter().map(|t| t.id).collect(),
        measures: Vec::new(),
    };
    let mut points = ctx.vault.measured(&access(ctx), &query)?;
    points.sort_by_key(|p| (p.date, p.at));
    Ok(points)
}

/// Each measured tracker's points in the window, summed up in words.
fn measured_lines(trackers: &[&Tracker], points: &[Point]) -> Vec<Value> {
    trackers
        .iter()
        .filter_map(|t| {
            let mine: Vec<&Point> = points.iter().filter(|p| p.tracker_id == Some(t.id)).collect();
            let words = summed_up(t, &mine);
            (!words.is_empty()).then(|| {
                json!({ "tracker_id": t.id.to_string(), "tracker": t.name, "over_window": words })
            })
        })
        .collect()
}

fn run_list_trackers(ctx: &ToolContext<'_>, _args: &Args<'_>) -> Result<Value> {
    let allowed = access(ctx);
    let live: Vec<Tracker> =
        ctx.vault.trackers(&allowed)?.into_iter().filter(|t| !t.archived).collect();
    let mut measured: BTreeMap<TrackerId, Vec<Value>> = BTreeMap::new();
    if ctx.vault.supports_purpose() {
        let goals = ctx.vault.goals(&GoalQuery::default())?;
        let mut lines = ctx.vault.target_lines(&allowed, &goals, ctx.today)?;
        lines.retain(|l| live.iter().any(|t| t.id == l.line.tracker.id));
        for (_, tracker_id, row) in target_lines_json(&lines) {
            measured.entry(tracker_id).or_default().push(row);
        }
    }
    let rows: Vec<Value> = live
        .iter()
        .map(|t| {
            let mut row = json!({
                "id": t.id.to_string(),
                "name": t.name,
                "kind": t.kind.as_str(),
                "unit": t.unit,
                "scale_max": t.scale_max,
                "source": t.source.as_str(),
            });
            let m = row.as_object_mut().expect("just built an object");
            if let Some(label) = filed_under(ctx, t.purpose) {
                m.insert("filed_under".into(), json!(label));
            }
            if let TrackerSource::Health { metric, stat } = &t.source {
                m.insert("measures".into(), json!(health_words(*metric, *stat)));
            }
            if let TrackerSource::Workouts { activity, measure } = &t.source {
                m.insert("measures".into(), json!(workout_words(*activity, *measure)));
            }
            if let TrackerSource::Measure { only, .. } = &t.source
                && let Some(info) = t.source.measure()
            {
                m.insert("measures".into(), json!(measured_words(&info, only)));
            }
            if let Some(question) = &t.question {
                m.insert("question".into(), json!(question));
            }
            if let Some(each) = measured.get(&t.id) {
                m.insert("targets".into(), json!(each));
            }
            row
        })
        .collect();
    Ok(json!({ "count": rows.len(), "trackers": rows }))
}

/// One goal target and how its current period stands, naming the goal it
/// belongs to beside the tracker that measures it.
fn target_line_json(line: &TargetLine) -> Value {
    let mut row = progress_json(&line.tracker, &line.target, &line.progress);
    let map = row.as_object_mut().expect("just built an object");
    map.insert("goal".into(), json!(line.goal_title));
    map.insert("goal_id".into(), json!(line.goal_id.to_string()));
    map.insert("tracker".into(), json!(line.tracker.name));
    map.insert("tracker_id".into(), json!(line.tracker.id.to_string()));
    if let Some(karma) = line.karma {
        map.insert("karma".into(), json!(karma));
    }
    row
}

/// [`target_line_json`] for each line, with the goal and tracker it is of.
///
/// The nought a line holds is no number where nothing has been measured yet,
/// or where this build cannot read what is measured: it says so, and claims
/// neither short nor over.
pub(super) fn target_lines_json(lines: &[CountedTarget]) -> Vec<(GoalId, TrackerId, Value)> {
    lines
        .iter()
        .map(|CountedTarget { line, points }| {
            let mut row = target_line_json(line);
            let instead = if line.tracker.source.is_unknown() {
                Some("cannot be read here: this copy of Jatayu is out of date")
            } else {
                (*points == Some(0)).then_some("nothing measured yet")
            };
            if let Some(words) = instead
                && let Some(map) = row.as_object_mut()
            {
                for key in ["so_far", "kept", "on_pace"] {
                    map.remove(key);
                }
                map.insert("standing".into(), json!(words));
            }
            (line.goal_id, line.tracker.id, row)
        })
        .collect()
}

/// The goal's title or the area's name a tracker is filed under.
fn filed_under(ctx: &ToolContext<'_>, purpose: Option<Purpose>) -> Option<String> {
    match purpose? {
        Purpose::Goal { id } => ctx.vault.goal(id).ok().map(|g| format!("goal: {}", g.title)),
        Purpose::Area { id } => ctx.vault.area(id).ok().map(|r| format!("area: {}", r.name)),
    }
}

/// One target and how its current period stands, the way every tool that
/// reports a target says it: the sentence, the dates counted, the number so
/// far, and -- for a period longer than a day -- what an even pace would
/// have reached. Numbers are rounded so a model does not read 0.1 + 0.2.
pub(super) fn progress_json(tracker: &Tracker, target: &Target, p: &TargetProgress) -> Value {
    let round = |v: f64| (v * 10.0).round() / 10.0;
    let mut out = json!({
        "target": target.describe(&tracker.unit),
        "from": p.from.to_string(),
        "to": p.to.to_string(),
        "so_far": round(p.value),
        "standing": match p.standing {
            Standing::Short => "short",
            Standing::Within => "within",
            Standing::Over => "over",
        },
    });
    let map = out.as_object_mut().expect("just built an object");
    if let Some(tiny) = target.tiny {
        map.insert("tiny".into(), json!(round(tiny)));
    }
    // Whether the period is kept so far: within the bounds, or at least the
    // tiny version. `standing` stays the bounds-only answer.
    map.insert("kept".into(), json!(p.kept));
    if let Some(pace) = p.on_pace {
        out.as_object_mut()
            .expect("just built an object")
            .insert("on_pace".into(), json!(round(pace)));
    }
    out
}

fn run_create_tracker(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let name = args.str("name")?.trim();
    let allowed = access(ctx);
    let existing = ctx.vault.trackers(&allowed)?;
    if let Some(dup) = find_by_name(&existing, name) {
        return Err(args.bad(format!(
            "there is already a tracker called {name:?} (id {}); log_reading against \
             it, or pick a different name",
            dup.id
        )));
    }

    let kind = match args.opt_str("kind").map(|k| k.trim().to_lowercase()).as_deref() {
        Some("check") => TrackerKind::Check,
        Some("dose") => TrackerKind::Dose,
        Some("scale") => TrackerKind::Scale,
        None | Some("amount") => TrackerKind::Amount,
        Some(other) => {
            return Err(
                args.bad(format!("`kind` must be check, amount, dose or scale, not {other:?}"))
            );
        }
    };

    let mut tracker = Tracker::new(name, kind);
    tracker.unit = args.opt_str("unit").unwrap_or_default().trim().to_string();
    if let Some(max) = args.opt_f64("scale_max").filter(|_| kind == TrackerKind::Scale) {
        tracker.scale_max = max;
    }
    tracker.question = args.opt_str("question").map(str::to_string);
    tracker.purpose = resolve_purpose(ctx, args)?;
    if let Some(key) = args.opt_str("measure").map(str::trim).filter(|m| !m.is_empty()) {
        if ["kind", "unit", "question", "scale_max"].iter().any(|a| args.opt_str(a).is_some()) {
            return Err(args.bad("a `measure` has its own kind and unit, and nothing to ask"));
        }
        follow(&mut tracker, observed_measure(ctx, args, &key.to_lowercase())?);
    }

    tracker.check()?;
    ctx.vault.save_tracker(&tracker)?;
    let saved = ctx.vault.tracker(&allowed, tracker.id)?;
    Ok(json!({
        "ok": true,
        "action": "created",
        "kind": "tracker",
        "name": saved.name,
        "id": saved.id.to_string(),
        "filed_under": filed_under(ctx, saved.purpose),
    }))
}

/// The live tracker already called `name`, matched the same
/// case-insensitive way [`existing_for`]'s "new" case already treats a
/// manual tracker's name as its identity. Unlike that one, `create_tracker`
/// is "start tracking something new": a match here is refused rather than
/// silently reused, so a second "Water" is never made by mistake. An
/// archived tracker's name is free again -- the point of archiving rather
/// than deleting is that the name can be picked up once more without the
/// old history in the way. Pulled out so the matching can be tested without
/// a vault behind it.
fn find_by_name<'a>(trackers: &'a [Tracker], name: &str) -> Option<&'a Tracker> {
    trackers.iter().find(|t| !t.archived && t.name.eq_ignore_ascii_case(name))
}

fn run_log_reading(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let tracker_id: TrackerId = args.id("tracker_id", "tracker")?;
    let value = args
        .opt_f64("value")
        .ok_or_else(|| args.bad("`value` is required and must be a number"))?;
    let date = args.opt_date("date")?.unwrap_or(ctx.today);
    let allowed = access(ctx);
    let tracker = ctx.vault.tracker(&allowed, tracker_id)?;

    let mut reading = Reading::on(tracker_id, date, value);
    reading.note = args.opt_str("note").unwrap_or_default().to_string();
    // The vault clamps to the tracker's scale on the way in, which is why
    // the stored value is read back rather than echoed: a model told it
    // logged 99 when the vault stored 10 would report the wrong thing.
    ctx.vault.save_reading(&reading)?;
    let stored = ctx.vault.reading(&allowed, reading.id)?;
    Ok(json!({
        "ok": true,
        "action": "recorded",
        "kind": "reading",
        "name": tracker.name,
        "id": reading.id.to_string(),
        "date": date.to_string(),
        "value": stored.value,
    }))
}

/// Refuse to edit or delete a reading whose tracker works its numbers out
/// rather than taking them by hand -- see [`TrackerSource`]. In practice
/// this can never actually fire through a `reading_id`: a derived day's
/// reading is synthesised on the spot and never stored (see
/// `Vault::derived_reading`), so looking one up by id already answers "not
/// found" before either `run_update_reading` or `run_delete_reading` gets
/// this far. Kept anyway, the same way `Vault::save_reading` keeps its own
/// `refuse_derived` for a call that reaches it directly: a defence that is
/// currently unreachable through this door is cheaper than explaining later
/// why editing a number the vault computed was ever allowed.
fn refuse_if_derived(tracker: &Tracker) -> Result<()> {
    if tracker.is_manual() {
        return Ok(());
    }
    Err(Error::Invalid(format!(
        "\u{201c}{}\u{201d} is worked out from what the vault already records, and its \
         readings cannot be edited or deleted by hand",
        tracker.name
    )))
}

/// How one reading is named for a person to recognise: the tracker it
/// belongs to, what was recorded, and the day. Shared between
/// `describe_delete_reading`'s confirmation card and the receipt
/// `run_update_reading` and `run_delete_reading` each hand back, so the
/// question and the answer agree on what they were talking about.
fn reading_label(tracker: &Tracker, reading: &Reading) -> String {
    let value = if tracker.kind == TrackerKind::Check {
        if reading.value > 0.0 { "done".to_string() } else { "not done".to_string() }
    } else if tracker.unit.is_empty() {
        format_number(reading.value)
    } else {
        format!("{} {}", format_number(reading.value), tracker.unit)
    };
    format!("{}: {value} on {}", tracker.name, reading.local_date)
}

/// A reading and its tracker, when this call may see them. One on a tracker it
/// may not see is a reading that is not there: naming the tracker in the
/// refusal would say what it counts.
fn reading_of(ctx: &ToolContext<'_>, id: ReadingId) -> Result<(Tracker, Reading)> {
    let allowed = access(ctx);
    let reading = ctx.vault.reading(&allowed, id)?;
    match ctx.vault.tracker(&allowed, reading.tracker_id) {
        Ok(tracker) => Ok((tracker, reading)),
        Err(Error::NotFound { .. }) => Err(Error::NotFound { kind: "reading", id: id.to_string() }),
        Err(e) => Err(e),
    }
}

fn run_update_reading(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let id: ReadingId = args.id("reading_id", "reading")?;
    let (tracker, mut reading) = reading_of(ctx, id)?;
    refuse_if_derived(&tracker)?;

    if let Some(v) = args.opt_f64("value") {
        reading.value = v;
    }
    if let Some(d) = args.opt_date("date")? {
        // A reading's day and its instant have to agree, and `save_reading`
        // derives the day straight back from `at` whenever it is still set
        // -- so correcting the day means the old time no longer belongs to
        // it, the same trade `log_reading` already makes for a day with no
        // known minute.
        reading.local_date = d;
        reading.at = None;
    }
    if let Some(note) = args.opt_str("note") {
        reading.note = note.to_string();
    }

    ctx.vault.save_reading(&reading)?;
    let saved = ctx.vault.reading(&access(ctx), id)?;
    Ok(json!({
        "ok": true,
        "action": "updated",
        "kind": "reading",
        "name": reading_label(&tracker, &saved),
        "id": saved.id.to_string(),
        "date": saved.local_date.to_string(),
        "value": saved.value,
    }))
}

fn run_delete_reading(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    run_delete::<ReadingId, (Tracker, Reading)>(
        args,
        "reading_id",
        "reading",
        |id| {
            let (tracker, reading) = reading_of(ctx, id)?;
            refuse_if_derived(&tracker)?;
            Ok((tracker, reading))
        },
        |id| ctx.vault.delete_reading(id),
        |(tracker, reading)| reading_label(&tracker, &reading),
    )
}

fn describe_delete_reading(ctx: &ToolContext<'_>, args: &Args<'_>) -> Option<String> {
    describe_by_id::<ReadingId, (Tracker, Reading)>(
        args,
        "reading_id",
        "reading",
        |id| reading_of(ctx, id),
        |(tracker, reading)| reading_label(&tracker, &reading),
    )
}

fn run_tracker_summary(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let (from, to) = args.window(ctx, Window::Back(30))?;

    let allowed = access(ctx);
    let mut query = ReadingQuery::between(from, to);
    let named = args.opt_id::<TrackerId>("tracker_id", "tracker")?;
    if let Some(id) = named {
        ctx.vault.tracker(&allowed, id)?;
        query.tracker_ids = vec![id];
    }

    // A day's one number depends on what the tracker *is*: doses sum, a
    // severity scale takes the worst of the day, a habit counts. Picking one
    // here would make half the charts wrong, so each day is reduced by its
    // own tracker's aggregate -- and the aggregate is named in the reply, so
    // the model can say "3 doses" rather than "3".
    let trackers = ctx.vault.trackers(&allowed)?;
    let aggregates: BTreeMap<TrackerId, Aggregate> =
        trackers.iter().map(|t| (t.id, t.aggregate())).collect();
    let followed: Vec<&Tracker> = trackers
        .iter()
        .filter(|t| t.source.is_measured() && named.is_none_or(|id| t.id == id))
        .collect();

    let mut days: Vec<(Date, TrackerId, Value)> = ctx
        .vault
        .tracker_days(&allowed, &query)?
        .iter()
        // A measured tracker's days are read below, a row for each way of
        // measuring.
        .filter(|d| !followed.iter().any(|t| t.id == d.tracker_id))
        .map(|d| {
            // A tracker that has been deleted still has readings; sum
            // is the least wrong answer for one whose definition is gone.
            let aggregate = aggregates.get(&d.tracker_id).copied().unwrap_or(Aggregate::Sum);
            let row = json!({
                "tracker_id": d.tracker_id.to_string(),
                "date": d.date.to_string(),
                "value": d.value_for(aggregate),
                "aggregate": format!("{aggregate:?}").to_lowercase(),
                "readings": d.count,
            });
            (d.date, d.tracker_id, row)
        })
        .collect();
    if !followed.is_empty() {
        let measures = PointQuery {
            from,
            to,
            trackers: followed.iter().map(|t| t.id).collect(),
            measures: Vec::new(),
        };
        for s in ctx.vault.measure_summary(&allowed, &measures, Bucket::Day)? {
            let Some(id) = s.tracker_id else { continue };
            let aggregate = aggregates.get(&id).copied().unwrap_or(Aggregate::Median);
            let mut row = json!({
                "tracker_id": id.to_string(),
                "date": s.from.to_string(),
                "value": tenth(s.value),
                "aggregate": format!("{aggregate:?}").to_lowercase(),
                "events": s.count,
            });
            if let Some(method) = s.method {
                row["method"] = json!(method);
            }
            if let Some(within) = s.within
                && let Some(key) = measure::find(&s.measure).and_then(|info| info.within)
            {
                row[key] = json!(within);
            }
            days.push((s.from, id, row));
        }
        days.sort_by_key(|(date, id, _)| (*date, *id));
    }

    let mut out = json!({
        "from": from.to_string(),
        "to": to.to_string(),
        "count": days.len(),
        "days": days.into_iter().map(|(_, _, row)| row).collect::<Vec<_>>(),
    });
    let measured = measured_lines(&followed, &points_of(ctx, &followed, from, to)?);
    if !measured.is_empty() {
        out["measured"] = json!(measured);
    }
    Ok(out)
}

fn effective_tally(tracker: &Tracker, args: &Args<'_>) -> Result<Tally> {
    if tracker.kind == TrackerKind::Check {
        return Ok(Tally::Days);
    }
    if !tracker.is_manual() {
        return Ok(Tally::Value);
    }
    match args.opt_str("tally").map(|t| t.trim().to_lowercase()).as_deref() {
        None | Some("value") => Ok(Tally::Value),
        Some("days") => Ok(Tally::Days),
        Some(other) => Err(args.bad(format!("`tally` must be value or days, not {other:?}"))),
    }
}

/// The goal target value and the tracker it names by id or exact name.
pub(super) fn lookup_tracker(ctx: &ToolContext<'_>, args: &Args<'_>, raw: &str) -> Result<Tracker> {
    let raw = raw.trim();
    let allowed = access(ctx);
    if let Ok(id) = raw.parse::<TrackerId>() {
        return ctx.vault.tracker(&allowed, id);
    }
    let wanted = raw.to_lowercase();
    let mut found: Vec<Tracker> = ctx
        .vault
        .trackers(&allowed)?
        .into_iter()
        .filter(|t| !t.archived && t.name.trim().to_lowercase() == wanted)
        .collect();
    match found.len() {
        0 => Err(args.bad(format!("no tracker is called {raw:?}; list_trackers names them"))),
        1 => Ok(found.remove(0)),
        _ => Err(args.bad(format!("more than one tracker is called {raw:?}; pass its id"))),
    }
}

fn find_tracker(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Tracker> {
    lookup_tracker(ctx, args, args.str("tracker")?)
}

fn karma_arg(args: &Args<'_>) -> Result<Option<Option<i32>>> {
    let Some(raw) = args.value.get("karma") else { return Ok(None) };
    if raw.is_null() {
        return Ok(Some(None));
    }
    let parsed = raw
        .as_i64()
        .or_else(|| raw.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
        .ok_or_else(|| args.bad("`karma` must be a whole number, or null to clear it"))?;
    let limit = i64::from(HABIT_LIMIT);
    Ok(Some(Some(parsed.clamp(-limit, limit) as i32)))
}

fn run_set_target(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    super::plan::refuse_chat_only(ctx, args, "setting how a goal is measured")?;
    let per: Period = args
        .opt_enum("per", &PERIODS)?
        .ok_or_else(|| args.bad("`per` is required: day, week, month, quarter or year"))?;
    let remove = args.bool_or("remove", false);
    let (min, max) = (args.opt_f64("min"), args.opt_f64("max"));
    if !remove && min.is_none() && max.is_none() {
        return Err(args.bad("give `min`, `max` or both, or `remove`"));
    }

    let named = args.opt_str("tracker").map(str::trim).filter(|t| !t.is_empty());
    let measure =
        args.opt_str("measure").map(|m| m.trim().to_lowercase()).filter(|m| !m.is_empty());
    // Before anything is looked up or made: a target on the Health app's
    // steps or on a site's screen time is a tracker that reads them back,
    // and a caller kept out of those is kept out of this too.
    if let Some(measure) = &measure {
        if let Some(domain) = measure_domain(measure).filter(|d| !access(ctx).reads(*d)) {
            return Err(refuse_measuring(args, domain));
        }
        // Said before the tracker is made, which the goal's own refusal
        // would come after.
        if measure == meetings::LOUDNESS && !remove {
            return Err(args.bad("a loudness only means something against the same microphone"));
        }
    }
    let before = super::plan::find_goal(ctx, args)?;
    // A tracker named, or the one a measure counts: found when it is there
    // already ("an hour of piano a week" said twice changes one target), and
    // otherwise made, filed under the goal -- saved only once the target is
    // known to be good, so a refusal leaves nothing behind.
    let (tracker, made) = match (named, &measure) {
        (Some(_), Some(_)) => return Err(args.bad("pass `tracker` or `measure`, not both")),
        (Some(raw), None) => (lookup_tracker(ctx, args, raw)?, false),
        (None, Some(_)) => {
            let purpose = Some(Purpose::Goal { id: before.id });
            match existing_for(ctx, args, purpose)? {
                Some(found) => (found, false),
                None if remove => {
                    return Err(
                        args.bad("there is no tracker for that measure to remove a target from")
                    );
                }
                None => (new_tracker(ctx, args, purpose)?, true),
            }
        }
        (None, None) => {
            return Err(args
                .bad("pass `tracker` (from list_trackers), or `measure` to count something new"));
        }
    };
    let tally = effective_tally(&tracker, args)?;
    let mut goal = before.clone();
    let previous = goal
        .targets
        .iter()
        .find(|gt| gt.metric == tracker.id && gt.target.per == per && gt.target.tally == tally)
        .copied();
    let previous_karma = previous.and_then(|gt| gt.karma).or_else(|| {
        goal.targets
            .iter()
            .find(|gt| gt.metric == tracker.id && gt.karma.is_some())
            .and_then(|gt| gt.karma)
    });
    let tiny_given = args.value.get("tiny").is_some();
    let karma = match karma_arg(args)? {
        Some(karma) => karma,
        None => previous_karma,
    };
    // One target per tracker, period and tally: saying it again changes it.
    goal.targets.retain(|gt| {
        !(gt.metric == tracker.id && gt.target.per == per && gt.target.tally == tally)
    });
    if !remove {
        let tiny =
            if tiny_given { args.opt_f64("tiny") } else { previous.and_then(|gt| gt.target.tiny) };
        let mut target = Target { min, max, per, tally, tiny };
        if !target.normalize() {
            return Err(args.bad("`min` and `max` must be numbers, and not both zero or empty"));
        }
        goal.targets.push(GoalTarget { metric: tracker.id, target, karma });
    }
    if made {
        tracker.check()?;
        ctx.vault.save_tracker(&tracker)?;
    }
    goal.touch();
    ctx.vault.save_goal(&goal)?;
    let saved = ctx.vault.goal(goal.id)?;
    let targets: Vec<String> = saved
        .targets
        .iter()
        .filter(|gt| gt.metric == tracker.id)
        .map(|gt| gt.target.describe(&tracker.unit))
        .collect();
    log_change(
        ctx,
        args,
        ChangeArea::Goal,
        format!(
            "{} on \u{201c}{}\u{201d} for {}",
            if remove { "Removed a target" } else { "Set a target" },
            saved.title,
            tracker.name
        ),
        vec![Before::Goal(Box::new(before))],
        vec![],
    )?;
    Ok(json!({
        "ok": true,
        "action": if remove { "removed target" } else { "set target" },
        "kind": "goal",
        "name": saved.title,
        "id": saved.id.to_string(),
        "goal_id": saved.id.to_string(),
        "tracker": tracker.name,
        "tracker_id": tracker.id.to_string(),
        "made_tracker": made,
        "source": tracker.source.as_str(),
        "filed_under": filed_under(ctx, tracker.purpose),
        "targets": targets,
    }))
}

/// The live tracker a `measure` names, if there already is one.
///
/// Time is one per goal or area; finished is one per shelf and filing; a new
/// tracker is one per name, among the ones recorded by hand. Anything else
/// -- a measure with nothing to match on -- answers `None`, and
/// [`new_tracker`] is where it is refused.
fn existing_for(
    ctx: &ToolContext<'_>,
    args: &Args<'_>,
    purpose: Option<Purpose>,
) -> Result<Option<Tracker>> {
    let Some(measure) = args.opt_str("measure").map(|m| m.trim().to_lowercase()) else {
        return Ok(None);
    };
    let live = ctx.vault.trackers(&access(ctx))?.into_iter().filter(|t| !t.archived);
    let found = match measure.as_str() {
        "time" if purpose.is_some() => {
            live.into_iter().find(|t| t.source == TrackerSource::Time && t.purpose == purpose)
        }
        "finished" => {
            let wanted = TrackerSource::Finished { kind_id: args.opt_id("shelf_id", "shelf")? };
            live.into_iter().find(|t| t.source == wanted && t.purpose == purpose)
        }
        // Without a label for its app, no tracker can be counting it yet.
        "screen" => match screen_source(ctx, args, false)? {
            Some((wanted, _)) => live.into_iter().find(|t| t.source == wanted),
            None => None,
        },
        // A metric under the same stat is the same measure, whether the stat
        // was named or left to the metric's own.
        m if is_health(m) => {
            let (wanted, _) = health_source(ctx, args)?;
            live.into_iter().find(|t| same_health(&t.source, &wanted))
        }
        "workouts" => {
            let wanted = workouts_source(args)?;
            live.into_iter().find(|t| t.source == wanted && t.purpose == purpose)
        }
        "tasks_done" => {
            live.into_iter().find(|t| t.source == TrackerSource::TasksDone && t.purpose == purpose)
        }
        "new" => {
            let name = args.opt_str("name").map(str::trim).unwrap_or_default();
            live.into_iter()
                .find(|t| t.is_manual() && !name.is_empty() && t.name.eq_ignore_ascii_case(name))
        }
        key if measure_domain(key).is_some() => {
            let info = observed_measure(ctx, args, key)?;
            let wanted = TrackerSource::Measure { measure: info.key.to_string(), only: Vec::new() };
            live.into_iter().find(|t| t.source == wanted)
        }
        _ => None,
    };
    Ok(found)
}

/// The tracker `set_target` makes when it is not given one.
fn new_tracker(
    ctx: &ToolContext<'_>,
    args: &Args<'_>,
    purpose: Option<Purpose>,
) -> Result<Tracker> {
    let measure = args
        .opt_str("measure")
        .ok_or_else(|| args.bad("pass `tracker_id`, or `measure` to make a new one"))?;
    let named = |p: Option<Purpose>| -> Option<String> {
        match p? {
            Purpose::Goal { id } => ctx.vault.goal(id).ok().map(|g| g.title),
            Purpose::Area { id } => ctx.vault.area(id).ok().map(|r| r.name),
        }
    };
    let mut tracker = match measure.trim().to_lowercase().as_str() {
        "time" => {
            // Time on nothing is not a measure of anything.
            let Some(on) = named(purpose) else {
                return Err(args.bad(
                    "'time' counts what is filed under a goal or area: pass `goal_id` or `area_id`",
                ));
            };
            let mut t = Tracker::new(format!("Time on {on}"), TrackerKind::Amount);
            t.source = TrackerSource::Time;
            t.icon = "clock".into();
            t
        }
        "finished" => {
            let kind_id = args.opt_id::<KindId>("shelf_id", "shelf")?;
            let name = match kind_id {
                Some(id) => {
                    let shelf = ctx.vault.kind(id)?;
                    format!("{}: {}", shelf.name, shelf.verbs.done.to_lowercase())
                }
                None => "Things finished".to_string(),
            };
            let mut t = Tracker::new(name, TrackerKind::Amount);
            t.source = TrackerSource::Finished { kind_id };
            t.icon = "trophy".into();
            t
        }
        "screen" => {
            let (source, name) = screen_source(ctx, args, true)?
                .ok_or_else(|| args.bad("could not label that app or site to measure it"))?;
            let mut t = Tracker::new(name, TrackerKind::Amount);
            t.source = source;
            t.icon = "eye".into();
            t
        }
        m if is_health(m) => {
            let (source, name) = health_source(ctx, args)?;
            let mut t = Tracker::new(name, TrackerKind::Amount);
            t.source = source;
            t.icon = "heart".into();
            t
        }
        "workouts" => {
            let source = workouts_source(args)?;
            let TrackerSource::Workouts { activity, measure } = &source else {
                unreachable!("workouts_source makes a workouts source")
            };
            let mut t = Tracker::new(workout_name(*activity, *measure), TrackerKind::Amount);
            t.source = source;
            t.icon = "heart".into();
            t
        }
        "tasks_done" => {
            let name = match named(purpose) {
                Some(on) => format!("Tasks done: {on}"),
                None => "Tasks done".to_string(),
            };
            let mut t = Tracker::new(name, TrackerKind::Amount);
            t.source = TrackerSource::TasksDone;
            t.icon = "check".into();
            t
        }
        "new" => {
            let name = args.opt_str("name").map(str::trim).unwrap_or_default();
            if name.is_empty() {
                return Err(args.bad("'new' needs a `name`"));
            }
            let kind = match args.opt_str("kind").map(|k| k.trim().to_lowercase()).as_deref() {
                Some("check") => TrackerKind::Check,
                Some("dose") => TrackerKind::Dose,
                Some("scale") => TrackerKind::Scale,
                _ => TrackerKind::Amount,
            };
            let mut t = Tracker::new(name, kind);
            t.unit = args.opt_str("unit").unwrap_or_default().trim().to_string();
            t.question = args.opt_str("question").map(str::to_string);
            t.icon = "target".into();
            t
        }
        key if measure_domain(key).is_some() => {
            let info = observed_measure(ctx, args, key)?;
            let mut t = Tracker::new(info.name, TrackerKind::Amount);
            follow(&mut t, info);
            t
        }
        other => {
            return Err(args.bad(format!(
                "`measure` must be time, finished, screen, health, workouts, tasks_done, new \
                 or the key of something measured, not {other:?}"
            )));
        }
    };
    tracker.purpose = purpose;
    Ok(tracker)
}

/// The workouts source `activity` and `workout_measure` describe.
fn workouts_source(args: &Args<'_>) -> Result<TrackerSource> {
    use jatayu_core::health::Activity;
    use jatayu_core::tracker::WorkoutMeasure;
    let activity =
        match args.opt_str("activity").map(|a| a.trim().to_lowercase().replace([' ', '-'], "_")) {
            None => None,
            Some(a) if a.is_empty() || a == "any" || a == "all" => None,
            Some(a) => Some(serde_json::from_value::<Activity>(json!(a)).map_err(|_| {
                args.bad(format!(
                    "no activity called {a:?}; try running, walking, cycling, swimming, hiking, \
                 rowing, strength_training, yoga, pilates, flexibility, hiit, dance, tennis or \
                 other"
                ))
            })?),
        };
    let measure = match args.opt_str("workout_measure").map(|m| m.trim().to_lowercase()).as_deref()
    {
        None | Some("sessions") => WorkoutMeasure::Sessions,
        Some("minutes") => WorkoutMeasure::Minutes,
        Some("kilometres" | "kilometers" | "km") => WorkoutMeasure::Kilometres,
        Some(other) => {
            return Err(args.bad(format!(
                "`workout_measure` must be sessions, minutes or kilometres, not {other:?}"
            )));
        }
    };
    Ok(TrackerSource::Workouts { activity, measure })
}

/// What a workouts tracker is called when `set_target` makes it.
fn workout_name(
    activity: Option<jatayu_core::health::Activity>,
    measure: jatayu_core::tracker::WorkoutMeasure,
) -> String {
    use jatayu_core::tracker::WorkoutMeasure;
    let what = activity.map_or("workouts".to_string(), activity_word);
    match measure {
        WorkoutMeasure::Sessions => format!("Sessions of {what}"),
        WorkoutMeasure::Minutes => format!("Minutes of {what}"),
        WorkoutMeasure::Kilometres => format!("Kilometres of {what}"),
    }
}

/// Is this `measure` the Health app's: "health", or "health:<metric>"?
fn is_health(measure: &str) -> bool {
    measure == "health" || measure.starts_with("health:")
}

/// Two health sources count the same thing: one metric, under one stat once
/// each has been resolved to the metric's own default if it left it unsaid.
fn same_health(a: &TrackerSource, b: &TrackerSource) -> bool {
    match (a, b) {
        (
            TrackerSource::Health { metric: m1, stat: s1 },
            TrackerSource::Health { metric: m2, stat: s2 },
        ) => m1 == m2 && resolve_stat(*m1, *s1) == resolve_stat(*m2, *s2),
        _ => false,
    }
}

/// The Health source `health_metric`, `health_stat` and its bounds describe --
/// or `measure` written `health:<metric>` -- and the name a new tracker for it
/// gets.
///
/// The stat is stored resolved, so "steps" and "steps, summed" are one
/// tracker. An in-range bound is taken in the person's own glucose or blood
/// pressure unit and filed in the canonical whole number a stat holds.
fn health_source(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<(TrackerSource, String)> {
    let spelled = args
        .opt_str("measure")
        .and_then(|m| m.trim().split_once(':'))
        .map(|(_, key)| key.to_string());
    let key = args.opt_str("health_metric").map(str::to_string).or(spelled).ok_or_else(|| {
        args.bad(
            "'health' needs `health_metric`: a key such as steps, resting_heart_rate, weight \
             or blood_glucose",
        )
    })?;
    let wanted = key.trim().to_lowercase().replace([' ', '-'], "_");
    let metric = Metric::from_key(&wanted).ok_or_else(|| {
        let keys: Vec<&str> = Metric::ALL.iter().map(|m| m.key()).collect();
        args.bad(format!("no health metric called {key:?}; they are: {}", keys.join(", ")))
    })?;

    let stat = match args.opt_str("health_stat").map(|s| s.trim().to_lowercase()).as_deref() {
        None | Some("auto") => Stat::Auto,
        Some("sum") => Stat::Sum,
        Some("mean") => Stat::Mean,
        Some("min") => Stat::Min,
        Some("max") => Stat::Max,
        Some("last") => Stat::Last,
        Some("count") => Stat::Count,
        Some("in_range") => {
            let (Some(low), Some(high)) = (args.opt_f64("health_low"), args.opt_f64("health_high"))
            else {
                return Err(args.bad("'in_range' needs `health_low` and `health_high`"));
            };
            let unit = units::display_unit(metric, &ctx.vault.health_settings()?.units);
            let canonical = |v: f64| {
                units::to_canonical(metric, v, &unit).map(f64::round).ok_or_else(|| {
                    args.bad(format!("{} cannot be given in {unit:?}", metric.info().name))
                })
            };
            let (low, high) = (canonical(low)?, canonical(high)?);
            if low.partial_cmp(&high) != Some(std::cmp::Ordering::Less)
                || low.abs() > 1e9
                || high.abs() > 1e9
            {
                return Err(args.bad("`health_low` must be below `health_high`"));
            }
            Stat::InRange { low: low as i32, high: high as i32 }
        }
        Some(other) => {
            return Err(args.bad(format!(
                "`health_stat` must be auto, sum, mean, min, max, last, count or in_range, not \
                 {other:?}"
            )));
        }
    };

    let resolved = resolve_stat(metric, stat);
    let info = metric.info();
    let name = match resolved {
        Stat::InRange { low, high } => format!("{} in range {low}-{high}", info.name),
        other if other == resolve_stat(metric, Stat::Auto) => info.name.to_string(),
        other => format!("{} ({})", info.name, stat_word(other)),
    };
    Ok((TrackerSource::Health { metric, stat: resolved }, name))
}

/// The screen-time source `screen_category` and `screen_item` describe, and
/// the name a new tracker for it gets.
///
/// A source names an app or a site by its item key. Without `make`, an item
/// never seen and never labelled answers `None`: there is no tracker for
/// something that was never there to count.
fn screen_source(
    ctx: &ToolContext<'_>,
    args: &Args<'_>,
    make: bool,
) -> Result<Option<(TrackerSource, String)>> {
    let category = match args.opt_str("screen_category").map(str::trim) {
        None => None,
        Some(wanted) => {
            let found = ctx
                .vault
                .screen_categories()?
                .into_iter()
                .find(|c| c.name.trim().eq_ignore_ascii_case(wanted));
            match found {
                Some(c) => Some((c.id, c.name)),
                None => {
                    return Err(args.bad(format!(
                        "there is no screen time category called {wanted:?}; screen_time \
                         lists them under categories"
                    )));
                }
            }
        }
    };
    let item = match args.opt_str("screen_item").map(str::trim) {
        None => None,
        Some(wanted) => {
            // One read of the list labels are edited in: every app and site
            // used lately, and every labelled one, used or not.
            let rows = ctx.vault.screen_apps()?;
            let key = screen_item_key(args, &rows, wanted)?;
            // The source holds the key, not a label: a label can be reset
            // or deleted, and the goal must go on counting the same thing.
            let row = rows.iter().find(|r| r.key == key);
            if row.is_none() && !make {
                return Ok(None);
            }
            let name = row
                .map(|r| match &r.label {
                    Some(label) if !label.name.trim().is_empty() => label.name.clone(),
                    _ => r.default_name.clone(),
                })
                .unwrap_or_else(|| jatayu_core::screentime::key_text(&key).to_string());
            Some((key, name))
        }
    };
    let name = match (&category, &item) {
        (_, Some((_, item))) => format!("Screen time: {item}"),
        (Some((_, category)), None) => format!("Screen time: {category}"),
        (None, None) => "Screen time".to_string(),
    };
    let source = TrackerSource::ScreenTime {
        category: category.map(|(id, _)| id),
        item: item.map(|(key, _)| key),
    };
    Ok(Some((source, name)))
}

/// The item key `screen_item` names: a key as given, the name or key text
/// of an app or site used lately or labelled, or a web address.
fn screen_item_key(
    args: &Args<'_>,
    rows: &[jatayu_core::screentime::ScreenAppRow],
    wanted: &str,
) -> Result<String> {
    let lowered = wanted.to_lowercase();
    if lowered.starts_with("app:") {
        return Ok(lowered);
    }
    if let Some(rest) = lowered.strip_prefix("site:") {
        // A host is its own item only when its domain is split -- which is
        // when the list has a row for it. Otherwise it is its domain.
        let host = jatayu_core::screentime::domain::normalize_host(rest);
        let own = format!("site:{host}");
        if rows.iter().any(|r| r.key == own) {
            return Ok(own);
        }
        return Ok(format!("site:{}", jatayu_core::screentime::domain::registrable(&host)));
    }
    let found = rows.iter().find(|r| {
        r.label.as_ref().is_some_and(|l| l.name.trim().to_lowercase() == lowered)
            || r.default_name.trim().to_lowercase() == lowered
            || jatayu_core::screentime::key_text(&r.key) == lowered
    });
    if let Some(row) = found {
        return Ok(row.key.clone());
    }
    if wanted.contains('.') && !wanted.contains(char::is_whitespace) {
        return Ok(format!("site:{}", jatayu_core::screentime::domain::registrable(wanted)));
    }
    Err(args.bad(format!(
        "no app or site called {wanted:?} has screen time lately; give its key, like \
         app:firefox or site:youtube.com"
    )))
}

// ---- set_check_in ---------------------------------------------------------

/// What a tracker that is not recorded by hand already counts, in a phrase.
fn counts_words(source: &TrackerSource) -> &'static str {
    match source {
        TrackerSource::Manual => "what is recorded by hand",
        TrackerSource::Time => "the time logged under its goal or area",
        TrackerSource::Finished { .. } => "what is finished in the library",
        TrackerSource::ScreenTime { .. } => "screen time",
        TrackerSource::Health { .. } => "a measurement from the Health app",
        TrackerSource::Workouts { .. } => "workouts from the Health app",
        TrackerSource::TasksDone => "tasks finished",
        TrackerSource::Measure { .. } => "what an app measures",
        TrackerSource::Unknown(_) => "something only a newer version of the app can read",
    }
}

fn run_set_check_in(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let mut tracker = find_tracker(ctx, args)?;
    let clear = args.bool_or("clear", false);
    let question = args.opt_str("question").map(str::trim).filter(|q| !q.is_empty());
    if clear == question.is_some() {
        return Err(args.bad("give either `question` or `clear`"));
    }
    if !clear && !tracker.is_manual() {
        return Err(args.bad(format!(
            "\u{201c}{}\u{201d} already counts {} by itself, so there is nothing to ask. A \
             question is for a tracker recorded by hand: make one with create_tracker.",
            tracker.name,
            counts_words(&tracker.source)
        )));
    }
    if let Some(q) = question {
        if q.chars().count() > MAX_QUESTION_CHARS {
            return Err(args.bad(format!(
                "the question is at most {MAX_QUESTION_CHARS} characters; ask it shorter"
            )));
        }
        if q.contains(['\n', '\r']) {
            return Err(args.bad("the question is one line"));
        }
    }
    tracker.question = question.map(str::to_string);
    ctx.vault.save_tracker(&tracker)?;
    Ok(json!({
        "ok": true,
        "action": if clear { "cleared the question" } else { "set the question" },
        "kind": "tracker",
        "name": tracker.name,
        "id": tracker.id.to_string(),
        "question": tracker.question,
    }))
}

fn activity_word(activity: jatayu_core::health::Activity) -> String {
    serde_json::to_value(activity)
        .ok()
        .and_then(|v| v.as_str().map(|s| s.replace('_', " ")))
        .unwrap_or_else(|| "workouts".into())
}

/// What a workouts tracker measures, in a sentence.
fn workout_words(
    activity: Option<jatayu_core::health::Activity>,
    measure: jatayu_core::tracker::WorkoutMeasure,
) -> String {
    use jatayu_core::tracker::WorkoutMeasure;
    let what =
        activity.map_or("every workout".to_string(), |a| format!("{} workouts", activity_word(a)));
    match measure {
        WorkoutMeasure::Sessions => format!("how many of {what} a day, from the Health app"),
        WorkoutMeasure::Minutes => format!("minutes of {what} a day, from the Health app"),
        WorkoutMeasure::Kilometres => {
            format!("kilometres of {what} a day, from their recorded distance")
        }
    }
}

/// A stat other than an in-range share, in a word.
fn stat_word(stat: Stat) -> &'static str {
    match stat {
        Stat::Auto => "auto",
        Stat::Sum => "sum",
        Stat::Mean => "mean",
        Stat::Min => "min",
        Stat::Max => "max",
        Stat::Last => "last",
        Stat::Count => "count",
        Stat::InRange { .. } => "in range",
    }
}

/// What a Health tracker measures, in a sentence: the metric, how each day is
/// worked out, and the canonical unit its targets are set in.
fn health_words(metric: Metric, stat: Stat) -> String {
    let info = metric.info();
    match resolve_stat(metric, stat) {
        Stat::InRange { low, high } => format!(
            "{}: the share of each day between {low} and {high} {}, as a percentage",
            info.name, info.unit
        ),
        other => format!("{}: the {} of each day, in {}", info.name, stat_word(other), info.unit),
    }
}

fn run_list_readings(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let (from, to) = args.window(ctx, Window::Back(30))?;

    let allowed = access(ctx);
    let limit = args.limit() as usize;
    let mut query = ReadingQuery::between(from, to);
    query.timed_only = args.bool_or("timed_only", false);
    let named = args.opt_id::<TrackerId>("tracker_id", "tracker")?;
    if let Some(id) = named {
        ctx.vault.tracker(&allowed, id)?;
        query.tracker_ids = vec![id];
    }

    // Names, once, so a hundred rows do not each carry one -- and so the
    // model can say "swimming" rather than a uuid.
    let trackers = ctx.vault.trackers(&allowed)?;
    let names: BTreeMap<TrackerId, &str> =
        trackers.iter().map(|t| (t.id, t.name.as_str())).collect();
    let followed: Vec<&Tracker> = trackers
        .iter()
        .filter(|t| t.source.is_measured() && named.is_none_or(|id| t.id == id))
        .collect();

    // A measured tracker is answered by its points below, not by a made-up
    // reading a day, so the limit is applied after those are set aside.
    if followed.is_empty() {
        query.limit = Some(args.limit());
    }
    let rows: Vec<Value> = ctx
        .vault
        .readings(&allowed, &query)?
        .into_iter()
        .filter(|r| !followed.iter().any(|t| t.id == r.tracker_id))
        .take(limit)
        .map(|r| {
            let mut row = json!({
                "id": r.id.to_string(),
                "date": r.local_date.to_string(),
                "value": r.value,
                "tracker": names.get(&r.tracker_id).copied().unwrap_or_default(),
                "tracker_id": r.tracker_id.to_string(),
            });
            let m = row.as_object_mut().expect("just built an object");
            // The time only when there is one. A reading ticked while
            // writing up yesterday knows its day and nothing about 23:04,
            // and a defaulted instant is the answer that poisons every
            // hour-of-day question anybody asks of this data.
            if let Some(at) = r.at {
                m.insert("at".into(), json!(at.to_string()));
            }
            if !r.note.is_empty() {
                m.insert("note".into(), json!(r.note));
            }
            row
        })
        .collect();

    let mut out = json!({
        "from": from.to_string(),
        "to": to.to_string(),
        "count": rows.len(),
        "readings": rows,
    });
    let mut points = points_of(ctx, &followed, from, to)?;
    if query.timed_only {
        points.retain(|p| p.at.is_some());
    }
    if !points.is_empty() {
        let measured = measured_lines(&followed, &points);
        let all = points.len();
        // Oldest first, so what is dropped to fit is the oldest.
        let shown = &points[all.saturating_sub(limit)..];
        out["points"] =
            json!(shown.iter().filter_map(|p| point_json(&followed, p)).collect::<Vec<_>>());
        out["measured"] = json!(measured);
        if all > shown.len() {
            out["points_left_out"] = json!(format!(
                "the newest {} of {all} are listed; `measured` is over all of them",
                shown.len()
            ));
        }
    }
    Ok(out)
}

/// One event's number, with when it was and what was true at the time.
fn point_json(trackers: &[&Tracker], p: &Point) -> Option<Value> {
    let tracker = trackers.iter().find(|t| p.tracker_id == Some(t.id))?;
    let mut row = json!({
        "tracker": tracker.name,
        "tracker_id": tracker.id.to_string(),
        "date": p.date.to_string(),
        "value": tenth(p.value),
        "unit": tracker.unit,
    });
    if let Some(at) = p.at {
        row["at"] = json!(at.to_string());
    }
    if let Some(method) = &p.method {
        row["method"] = json!(method);
    }
    if !p.context.is_empty() {
        let context: serde_json::Map<String, Value> = p
            .context
            .iter()
            .map(|(key, held)| {
                let held = match held {
                    Circumstance::Text(text) => json!(text),
                    Circumstance::Flag(flag) => json!(flag),
                    Circumstance::Mixed => json!("mixed"),
                };
                (key.clone(), held)
            })
            .collect();
        row["context"] = Value::Object(context);
    }
    Some(row)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    // ---- create_tracker ----------------------------------------------------

    #[test]
    fn a_tracker_with_the_same_name_is_found_case_insensitively() {
        let trackers = vec![Tracker::new("Water", TrackerKind::Amount)];
        assert!(find_by_name(&trackers, "water").is_some());
        assert!(find_by_name(&trackers, "WATER").is_some());
        assert!(find_by_name(&trackers, "Juice").is_none());
    }

    #[test]
    fn an_archived_trackers_name_is_free_again() {
        let mut t = Tracker::new("Water", TrackerKind::Amount);
        t.archived = true;
        assert!(
            find_by_name(&[t], "Water").is_none(),
            "archiving rather than deleting frees the name up"
        );
    }

    // ---- what a caller kept out of a domain may not see -----------------------

    fn health_tracker() -> Tracker {
        let mut t = Tracker::new("Steps", TrackerKind::Amount);
        t.source = TrackerSource::Health { metric: Metric::Steps, stat: Stat::Auto };
        t
    }

    fn screen_tracker() -> Tracker {
        let mut t = Tracker::new("Screen time: Social", TrackerKind::Amount);
        t.source = TrackerSource::ScreenTime { category: None, item: None };
        t
    }

    fn test_vault() -> (jatayu_core::vault::Vault, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let v = jatayu_core::vault::Vault::create(
            dir.path(),
            jatayu_core::vault::VaultConfig {
                name: "Test".into(),
                backend: "memory".into(),
                password: None,
                ..Default::default()
            },
            jatayu_core::testing::registry(),
        )
        .unwrap();
        (v, dir)
    }

    #[test]
    fn a_tracker_is_out_of_reach_only_of_a_caller_kept_from_the_domain_it_reads() {
        let (v, _dir) = test_vault();
        let today = date(2026, 9, 16);
        let is_out_of_reach = |ctx: &ToolContext<'_>, t: &Tracker| !access(ctx).tracker(t);
        let nothing = ToolContext::new(&v, today, "UTC");
        let no_health = [Domain::Health];
        let no_screen = [Domain::ScreenTime];
        let no_tasks = [Domain::Tasks];
        let without_health = ToolContext::new(&v, today, "UTC").with_withheld(&no_health);
        let without_screen = ToolContext::new(&v, today, "UTC").with_withheld(&no_screen);
        let without_tasks = ToolContext::new(&v, today, "UTC").with_withheld(&no_tasks);
        let manual = Tracker::new("Water", TrackerKind::Amount);
        let mut time = Tracker::new("Time on Piano", TrackerKind::Amount);
        time.source = TrackerSource::Time;

        for t in [&manual, &time, &health_tracker(), &screen_tracker()] {
            assert!(!is_out_of_reach(&nothing, t), "{}: the owner sees everything", t.name);
        }
        assert!(is_out_of_reach(&without_health, &health_tracker()));
        assert!(!is_out_of_reach(&without_health, &screen_tracker()));
        assert!(is_out_of_reach(&without_screen, &screen_tracker()));
        assert!(!is_out_of_reach(&without_screen, &health_tracker()));
        // Time blocks are read with the tasks.
        assert!(is_out_of_reach(&without_tasks, &time));
        assert!(!is_out_of_reach(&without_health, &time));
        assert!(!is_out_of_reach(&without_tasks, &manual));
    }

    #[test]
    fn a_turn_nobody_asked_for_reads_no_scores() {
        let (v, _dir) = test_vault();
        let today = date(2026, 9, 16);
        let mut score = Tracker::new("Eloquence", TrackerKind::Amount);
        follow(&mut score, measure::find(eloquence::OVERALL).unwrap());
        let mut pace = Tracker::new("Pace", TrackerKind::Amount);
        follow(&mut pace, measure::find(meetings::PACE).unwrap());

        let is_out_of_reach = |ctx: &ToolContext<'_>, t: &Tracker| !access(ctx).tracker(t);
        let asked = ToolContext::new(&v, today, "UTC");
        assert!(!is_out_of_reach(&asked, &score));
        for unasked in [
            ToolContext::new(&v, today, "UTC").with_unattended(true),
            ToolContext::new(&v, today, "UTC").with_follow_up(true),
        ] {
            assert!(is_out_of_reach(&unasked, &score));
            assert!(!is_out_of_reach(&unasked, &pace));
        }
    }

    #[test]
    fn a_caller_kept_from_health_or_screen_time_cannot_ask_for_a_tracker_that_reads_them() {
        let (v, _dir) = test_vault();
        let today = date(2026, 9, 16);
        let withheld = [Domain::Health, Domain::ScreenTime];
        let ctx = ToolContext::new(&v, today, "UTC").with_withheld(&withheld);
        // Refused before the goal is even looked up.
        let goal = "Move more";
        for measure in ["health", "health:steps", " Health:Weight "] {
            let value = json!({ "goal": goal, "measure": measure, "per": "day", "min": 1 });
            let err = run_set_target(&ctx, &Args::new("set_target", &value)).unwrap_err();
            assert!(err.to_string().contains("Health"), "{measure}: {err}");
        }
        let value = json!({ "goal": goal, "measure": "screen", "per": "day", "max": 60 });
        let err = run_set_target(&ctx, &Args::new("set_target", &value)).unwrap_err();
        assert!(err.to_string().contains("Screen time"), "{err}");
    }

    // ---- measured trackers ---------------------------------------------------

    fn said(value: f64, method: &str) -> Point {
        Point {
            measure: meetings::PACE.into(),
            tracker_id: None,
            value,
            date: date(2026, 9, 16),
            at: None,
            until: None,
            method: Some(method.into()),
            context: Default::default(),
            origin: None,
        }
    }

    #[test]
    fn a_measured_tracker_is_summed_up_by_its_own_aggregate_and_one_method_at_a_time() {
        let mut pace = Tracker::new("Pace", TrackerKind::Amount);
        follow(&mut pace, measure::find(meetings::PACE).unwrap());
        let points = [said(120.0, "a"), said(142.0, "a"), said(200.0, "a")];
        let all: Vec<&Point> = points.iter().collect();
        assert_eq!(summed_up(&pace, &all), ["median 142 wpm over 3 meetings"]);
        assert_eq!(summed_up(&pace, &all[..1]), ["median 120 wpm over 1 meeting"]);
        assert!(summed_up(&pace, &[]).is_empty());

        let other = said(90.0, "b");
        assert_eq!(
            summed_up(&pace, &[all[0], &other]),
            [
                "median 120 wpm over 1 meeting (measured as a)",
                "median 90 wpm over 1 meeting (measured as b)",
            ]
        );
    }

    #[test]
    fn every_observed_measure_is_offered_by_key_and_no_target_on_a_loudness() {
        let keys = |schema: Value| -> Vec<String> {
            schema["enum"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().into()).collect()
        };
        let create = keys(observed_measure_schema());
        let target = keys(set_target_measure_schema());
        for info in observed_measures() {
            assert!(create.iter().any(|k| k == info.key.as_ref()), "{}", info.key);
            assert_eq!(
                target.iter().any(|k| k == info.key.as_ref()),
                info.key != meetings::LOUDNESS,
                "{}",
                info.key
            );
        }
        assert!(!create.iter().any(|k| k == "workouts.minutes"), "worked out, not observed");
    }

    #[test]
    fn a_caller_kept_from_meetings_cannot_measure_them() {
        let (v, _dir) = test_vault();
        let withheld = [Domain::Meetings];
        let ctx = ToolContext::new(&v, date(2026, 9, 16), "UTC").with_withheld(&withheld);
        let value =
            json!({ "goal": "Speak well", "measure": "meetings.pace", "per": "week", "min": 1 });
        let err = run_set_target(&ctx, &Args::new("set_target", &value)).unwrap_err();
        assert!(err.to_string().contains("Meetings"), "{err}");
    }

    // ---- health measures ----------------------------------------------------

    #[test]
    fn a_health_measure_is_the_word_or_the_word_and_a_metric() {
        assert!(is_health("health"));
        assert!(is_health("health:steps"));
        assert!(!is_health("screen"));
        assert!(!is_health("healthy"));
    }

    #[test]
    fn the_same_metric_under_the_same_stat_is_one_tracker_whether_or_not_it_was_named() {
        let auto = TrackerSource::Health { metric: Metric::Steps, stat: Stat::Auto };
        let named = TrackerSource::Health {
            metric: Metric::Steps,
            stat: resolve_stat(Metric::Steps, Stat::Auto),
        };
        assert!(same_health(&auto, &named));
        let weight = TrackerSource::Health { metric: Metric::Weight, stat: Stat::Auto };
        assert!(!same_health(&auto, &weight), "another metric");
        let range = TrackerSource::Health {
            metric: Metric::BloodGlucose,
            stat: Stat::InRange { low: 70, high: 180 },
        };
        let narrower = TrackerSource::Health {
            metric: Metric::BloodGlucose,
            stat: Stat::InRange { low: 70, high: 140 },
        };
        assert!(!same_health(&range, &narrower), "another range");
        assert!(!same_health(&auto, &TrackerSource::Time), "not a health source at all");
    }

    #[test]
    fn a_health_tracker_says_what_it_measures_and_in_what_unit() {
        let said = health_words(Metric::BloodGlucose, Stat::InRange { low: 70, high: 180 });
        assert!(said.contains("between 70 and 180") && said.contains("percentage"), "{said}");
        let said = health_words(Metric::Steps, Stat::Sum);
        assert!(said.contains("sum of each day"), "{said}");
    }

    // ---- editing and deleting readings --------------------------------------

    #[test]
    fn only_a_manual_trackers_readings_can_be_touched_by_hand() {
        let manual = Tracker::new("Water", TrackerKind::Amount);
        assert!(refuse_if_derived(&manual).is_ok());

        let mut piano = Tracker::new("Time on Piano", TrackerKind::Amount);
        piano.source = TrackerSource::Time;
        let err = refuse_if_derived(&piano).unwrap_err().to_string();
        assert!(err.contains("Time on Piano"), "got {err}");
    }

    #[test]
    fn a_readings_label_names_the_tracker_the_value_and_the_day() {
        let mut water = Tracker::new("Water", TrackerKind::Amount);
        water.unit = "glasses".into();
        let r = Reading::on(water.id, date(2026, 9, 10), 2.0);
        assert_eq!(reading_label(&water, &r), "Water: 2 glasses on 2026-09-10");

        let floss = Tracker::new("Flossed", TrackerKind::Check);
        let done = Reading::on(floss.id, date(2026, 9, 10), 1.0);
        assert_eq!(reading_label(&floss, &done), "Flossed: done on 2026-09-10");
        let not_done = Reading::on(floss.id, date(2026, 9, 10), 0.0);
        assert_eq!(reading_label(&floss, &not_done), "Flossed: not done on 2026-09-10");

        let count = Tracker::new("Push-ups", TrackerKind::Amount);
        let r = Reading::on(count.id, date(2026, 9, 10), 20.0);
        assert_eq!(
            reading_label(&count, &r),
            "Push-ups: 20 on 2026-09-10",
            "no unit is still named"
        );
    }
}
