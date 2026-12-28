//! Sessions gone through step by step, for the assistant: what can be started,
//! where the one under way stands, ticking off its steps, changing it for
//! today and saving a list to do again.
//!
//! The rules are the vault's (see [`jatayu_core::sitting`]): a step is changed
//! only by an act, so what is said in a chat and what is pressed on a phone
//! come to the same thing. There is no tool that deletes or throws one away.
//! A workout is Health's, so a caller kept from Health is told only that there
//! is one.
//!
//! See `docs/plans/step-by-step-sessions.md`.

use jiff::Timestamp;
use serde_json::{Map, Value, json};

use super::plan::refuse_chat_only;
use super::{
    Args, Domain, Hears, Keeps, Tool, ToolContext, decimal, done, number, one_of, schema, text,
};
use jatayu_core::error::Result;
use jatayu_core::health::training::{self, ExerciseInfo, Measure};
use jatayu_core::health::units::{from_canonical, to_canonical};
use jatayu_core::health::{HealthSettings, Metric};
use jatayu_core::id::TaskId;
use jatayu_core::sitting::{
    Act, Amount, Did, Outcome, SavedSession, SavedStep, SessionLook, Sitting, SittingFrom,
    StampedAct, Startable, Step, StepAsk, StepKind, StepState, TodayChange, TodayExercise,
    TodayStep,
};
use jatayu_core::task::TaskStarts;

const ACTIONS: &[&str] = &["done", "skip", "undo", "pause", "resume", "finish"];
const KINDS: &[&str] = &["stretch", "wind_down", "focus", "review", "checklist", "other"];
const LIFTING_UNITS: &[&str] = &["kg", "lb"];
/// What a caller kept from Health is told a workout is called.
const A_WORKOUT: &str = "a workout";
const WHICH: &str = "Which one under way, by id or name. Left out, the latest begun.";

/// A list of steps written out, for `start_session` and `save_session`.
fn steps_schema(desc: &str) -> Value {
    json!({
        "type": "array",
        "description": desc,
        "items": {
            "type": "object",
            "properties": {
                "what": { "type": "string", "description": "The step, in a few words." },
                "how": { "type": "string", "description": "How it is done, in a line." },
                "seconds": {
                    "type": "integer",
                    "description": "How long it is for, when it is for a time.",
                },
                "rest": {
                    "type": "boolean",
                    "description": "A break that moves on by itself. Needs seconds.",
                },
                "journal": {
                    "type": "boolean",
                    "description": "Its answer is a line written in their journal.",
                },
            },
            "required": ["what"],
            "additionalProperties": false,
        },
    })
}

pub(super) static TOOLS: &[Tool] = &[
    Tool {
        hears: Some(Hears::Saved),
        ..tool!(
            "list_sessions",
            Read,
            Tasks,
            schema(
                vec![(
                    "session",
                    text("A saved one, by handle or name, to read its steps. Not a workout.")
                )],
                &[]
            ),
            "What can be gone through step by step: the sessions under way, today's, the saved \
             ones and workouts, and the ready-made ones. Each has a `session` handle and a name \
             for start_session.",
            run_list_sessions
        )
    },
    Tool {
        hears: Some(Hears::Saved),
        ..tool!(
            "current_session",
            Read,
            Tasks,
            schema(vec![("session", text(WHICH))], &[]),
            "Where the session under way stands: the step they are on and how it is done, what \
             comes after it, the clock, what is done and what is still to come. For 'what's \
             next?', 'how do I do this one?', 'how long is left?' and before change_session.",
            run_current_session
        )
    },
    Tool {
        keeps: Some(Keeps::No),
        ..tool!(
            "start_session",
            Write,
            Tasks,
            schema(
                vec![
                    ("task_id", text("Start this task: a goal's session, or any task.")),
                    (
                        "session",
                        text("Or a saved session, workout or ready-made one, by handle or name.")
                    ),
                    (
                        "steps",
                        steps_schema("Or a list written now, for this once: every step in order.")
                    ),
                    ("name", text("With steps: what to call it.")),
                    ("kind", one_of("With steps: what sort it is. Left out, a checklist.", KINDS)),
                    ("rounds", number("With steps: how many times through. Defaults to 1.")),
                ],
                &[]
            ),
            "Start going through something step by step: a workout set by set, stretches on a \
             timer, a wind-down, rounds of focus, a checklist, or 'walk me through descaling the \
             coffee machine' with steps you write. Give exactly one of task_id, session or \
             steps. It answers with the first step. The Sessions pane shows it and they can tap \
             through it there, so tell them that and do not recite every set or step.",
            run_start_session
        )
    },
    Tool {
        keeps: Some(Keeps::No),
        ..tool!(
            "session_step",
            Write,
            Tasks,
            schema(
                vec![
                    ("action", one_of("What they did or want.", ACTIONS)),
                    ("reps", number("With done, on a set: reps made, when not what was asked.")),
                    ("weight", decimal("With done, on a set: the weight, in their own unit.")),
                    (
                        "note",
                        text(
                            "With done, the answer to a step that asks something. With finish, a \
                             word on how it went."
                        )
                    ),
                    ("effort", number("With finish: how hard it was, 1 to 10, if they said.")),
                    ("session", text(WHICH)),
                ],
                &["action"]
            ),
            "Move a session under way along, as they say: done, skip the step, undo the last \
             one, pause, resume or finish. Done during a rest ends the rest; done with reps or a \
             weight then means the set after it. To correct a set, undo and do it again. Nothing \
             is logged until it is finished, so finish only when they say so or agree.",
            run_session_step
        )
    },
    Tool {
        keeps: Some(Keeps::No),
        ..tool!(
            "change_session",
            Write,
            Tasks,
            schema(
                vec![
                    (
                        "exercises",
                        json!({
                            "type": "array",
                            "description": "For a workout: every exercise still wanted, in order. \
                                One left out is not done today.",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "name": { "type": "string" },
                                    "sets": {
                                        "type": "integer",
                                        "description": "Sets in all, those done among them.",
                                    },
                                    "reps": { "type": "integer" },
                                    "weight": {
                                        "type": "number",
                                        "description": "In their own unit.",
                                    },
                                    "seconds": { "type": "integer" },
                                    "warm_up_sets": {
                                        "type": "integer",
                                        "description": "Light sets before those, 0 for none. Not \
                                            counted in sets. Left out, they follow the weight; an \
                                            exercise added today then has none.",
                                    },
                                },
                                "required": ["name"],
                                "additionalProperties": false,
                            },
                        })
                    ),
                    (
                        "steps",
                        steps_schema(
                            "For anything else: every step still to come, breaks included, in \
                             order. One left out is not done today."
                        )
                    ),
                    (
                        "unit",
                        one_of(
                            "For a workout: the unit they lift in from now on, here and wherever \
                             lifting is shown. Can be sent alone; a weight sent with it is in it.",
                            LIFTING_UNITS
                        )
                    ),
                    ("session", text(WHICH)),
                ],
                &[]
            ),
            "Change what is left of a session under way, for this time only: a lighter weight, \
             fewer sets, another exercise, a shorter wind-down. Read current_session first and \
             send the whole of what is left, keeping the names of what stays; a number you leave \
             out stays as it is. The saved one is unchanged. Also switches a workout between kg \
             and lb.",
            run_change_session
        )
    },
    Tool {
        keeps: Some(Keeps::No),
        ..tool!(
            "save_session",
            Write,
            Tasks,
            schema(
                vec![
                    (
                        "session",
                        text(
                            "The saved session to change, by handle or name. Leave out for a new \
                             one."
                        )
                    ),
                    ("name", text("Its name. Required for a new one.")),
                    ("kind", one_of("What sort it is. A new one is other.", KINDS)),
                    ("rounds", number("How many times through.")),
                    (
                        "steps",
                        steps_schema(
                            "Every step, in order; replaces them all, so read them first with \
                             list_sessions and `session`. Required for a new one."
                        )
                    ),
                ],
                &[]
            ),
            "Save a list to go through again (a wind-down, a packing list, a review), or change \
             one. Not a workout, which is saved in Health. Saving does not start it.",
            run_save_session
        )
    },
];

// ---- finding ------------------------------------------------------------

/// Whether two names are the one somebody means: "5x5" is "5×5".
fn same(a: &str, b: &str) -> bool {
    let fold = |s: &str| s.trim().to_lowercase().replace('×', "x").replace('’', "'");
    fold(a) == fold(b)
}

/// The short name a row is started by.
fn handle(from: &SittingFrom) -> String {
    match from {
        SittingFrom::Task { id } => format!("task:{id}"),
        SittingFrom::Saved { id } => format!("saved:{id}"),
        SittingFrom::Workout { id } => format!("workout:{id}"),
        SittingFrom::Kit { id } => format!("kit:{id}"),
        SittingFrom::Clock { .. } | SittingFrom::Steps { .. } => String::new(),
    }
}

/// Whether this one is a workout this caller may not be told about.
fn kept_back(ctx: &ToolContext<'_>, sitting: &Sitting) -> bool {
    ctx.withholds(Domain::Health)
        && (sitting.look == SessionLook::Workout || !sitting.exercises.is_empty())
}

fn row_kept_back(ctx: &ToolContext<'_>, row: &Startable) -> bool {
    ctx.withholds(Domain::Health) && (row.look == SessionLook::Workout || !row.exercises.is_empty())
}

fn refuse_kept_back(ctx: &ToolContext<'_>, args: &Args<'_>, sitting: &Sitting) -> Result<()> {
    if kept_back(ctx, sitting) {
        return Err(args.bad(
            "that is a workout, and their health records are not shared with you here. They can \
             go through it in the Sessions pane",
        ));
    }
    Ok(())
}

/// An answer goes where its question says, which can be somewhere this caller
/// was not let into.
fn refuse_answer(ctx: &ToolContext<'_>, args: &Args<'_>, ask: &StepAsk) -> Result<()> {
    let (domain, place) = match ask {
        StepAsk::Journal => (Domain::Journals, "their journal"),
        StepAsk::Tracker { .. } => (Domain::Trackers, "one of their trackers"),
    };
    if ctx.withholds(domain) {
        return Err(args.bad(format!(
            "that answer goes in {place}, which is not shared with you here. They can write it \
             in the Sessions pane"
        )));
    }
    Ok(())
}

/// The session under way a call means: the one named, or the latest begun.
/// Moved on past a rest whose time is up, as every screen shows it.
fn under_way(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Option<Sitting>> {
    let mut open = ctx.vault.open_sittings()?.into_iter();
    let found = match args.opt_str("session") {
        None => open.next(),
        Some(said) => {
            let found = open.find(|s| {
                s.id.to_string() == said.trim() || (!kept_back(ctx, s) && same(&s.name, said))
            });
            Some(found.ok_or_else(|| {
                args.bad(format!(
                    "no session called {said:?} is under way. current_session without `session` \
                     shows the latest"
                ))
            })?)
        }
    };
    Ok(found.map(|mut sitting| {
        sitting.settle(Timestamp::now());
        sitting
    }))
}

fn required_under_way(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Sitting> {
    let sitting = under_way(ctx, args)?
        .ok_or_else(|| args.bad("no session is under way. start_session starts one"))?;
    refuse_kept_back(ctx, args, &sitting)?;
    Ok(sitting)
}

/// What a task is to start, from the name of a saved session or workout. For
/// `create_task` and `update_task`.
pub(super) fn starts_named(
    ctx: &ToolContext<'_>,
    args: &Args<'_>,
    said: &str,
) -> Result<TaskStarts> {
    if let Some(saved) = ctx.vault.saved_sessions()?.into_iter().find(|s| same(&s.name, said)) {
        return Ok(TaskStarts::Saved { id: saved.id });
    }
    if !ctx.withholds(Domain::Health)
        && let Ok(settings) = ctx.vault.health_settings()
        && let Some(workout) = settings.routines.into_iter().find(|r| same(&r.name, said))
    {
        return Ok(TaskStarts::Workout { id: workout.id });
    }
    Err(args.bad(format!(
        "there is no saved session or workout called {said:?}. list_sessions names them"
    )))
}

// ---- words --------------------------------------------------------------

/// The unit they lift in, to say what is stored in kilograms.
struct Units(String);

impl Units {
    fn of(ctx: &ToolContext<'_>) -> Self {
        let settings: HealthSettings = ctx.vault.health_settings().unwrap_or_default();
        Units(settings.units.lifting_unit().to_string())
    }

    fn shown(&self, kg: f64) -> f64 {
        (from_canonical(Metric::Weight, kg, &self.0) * 100.0).round() / 100.0
    }

    fn kg(&self, args: &Args<'_>, value: f64) -> Result<f64> {
        to_canonical(Metric::Weight, value, &self.0)
            .filter(|kg| kg.is_finite() && *kg >= 0.0)
            .ok_or_else(|| args.bad("`weight` must be a number, 0 or more"))
    }
}

fn kind_word(look: SessionLook) -> &'static str {
    match look {
        SessionLook::Workout => "workout",
        SessionLook::Stretch => "stretch",
        SessionLook::WindDown => "wind down",
        SessionLook::Focus => "focus",
        SessionLook::Review => "review",
        SessionLook::Checklist => "checklist",
        SessionLook::Clock => "clock",
        SessionLook::Other => "session",
    }
}

fn length(seconds: u32) -> String {
    match (seconds / 60, seconds % 60) {
        (0, s) => format!("{s} s"),
        (m, 0) => format!("{m} min"),
        (m, s) => format!("{m} min {s} s"),
    }
}

/// "60 kg × 5 reps", "45 s".
fn amount_words(amount: Amount, units: &Units) -> String {
    let mut bits = Vec::new();
    if let Some(kg) = amount.weight_kg {
        bits.push(format!("{} {}", units.shown(kg), units.0));
    }
    if let Some(reps) = amount.reps {
        bits.push(format!("{reps} reps"));
    }
    if let Some(seconds) = amount.seconds {
        bits.push(length(seconds));
    }
    if let Some(metres) = amount.metres {
        bits.push(format!("{} m", metres.round()));
    }
    bits.join(" × ")
}

/// One step as a person could be read it, with what was done at it when it was.
fn step_words(step: &Step, units: &Units) -> String {
    let mut out = step.what.clone();
    if step.kind == StepKind::Set {
        let asked = step.amount.unwrap_or_default();
        let amount = match &step.did {
            Some(did) => Amount {
                reps: did.reps,
                weight_kg: did.weight_kg,
                seconds: did.seconds,
                metres: did.metres,
            },
            None => asked,
        };
        let which = if step.warmup { "warm-up set" } else { "set" };
        // Of two sides, "left side" says which; the only set needs no number.
        if step.of > 1 && (step.how.is_empty() || step.of > 2) {
            out.push_str(&format!(", {which} {} of {}", step.n, step.of));
        } else if step.warmup {
            out.push_str(&format!(", {which}"));
        }
        if !step.how.is_empty() {
            out.push_str(&format!(", {}", step.how.to_lowercase()));
        }
        out.push_str(&format!(": {}", amount_words(amount, units)));
    } else {
        if step.of > 1 && !step.is_rest() {
            out.push_str(&format!(", round {} of {}", step.n, step.of));
        }
        if let Some(seconds) = step.seconds {
            out.push_str(&format!(", {}", length(seconds)));
        }
        if !step.how.is_empty() {
            out.push_str(&format!(". {}", step.how));
        }
        if step.kind == StepKind::Ask {
            out.push_str(" (asks for an answer)");
        }
    }
    if step.state == StepState::Skipped {
        out.push_str(" (skipped)");
    }
    out
}

/// Where a session stands: the current step, the one after, and the clock.
fn view(sitting: &Sitting, units: &Units) -> Map<String, Value> {
    let now = Timestamp::now();
    let state = match sitting.outcome {
        None if sitting.paused_at.is_some() => "paused",
        None => "under way",
        Some(Outcome::Finished) => "finished",
        Some(Outcome::Closed) => "closed",
        Some(Outcome::Dropped) => "thrown away",
    };
    let mut out = Map::new();
    out.insert("id".into(), json!(sitting.id.to_string()));
    out.insert("name".into(), json!(sitting.name));
    out.insert("kind".into(), json!(kind_word(sitting.look)));
    out.insert("state".into(), json!(state));
    out.insert("done".into(), json!(sitting.done()));
    out.insert("of".into(), json!(sitting.work().count()));
    out.insert("minutes_so_far".into(), json!(sitting.seconds(now) / 60));
    if let Some(step) = sitting.current_step() {
        out.insert("current".into(), json!(step_words(step, units)));
        let after = sitting.steps.iter().skip_while(|s| s.id != step.id).skip(1);
        if let Some(next) = after.filter(|s| s.waiting()).map(|s| step_words(s, units)).next() {
            out.insert("next".into(), json!(next));
        }
    } else if sitting.is_open() {
        out.insert("note".into(), json!("Nothing is left to do. Finishing it logs it."));
    }
    if let Some(clock) = sitting.clock {
        // A stretch's clock starts a moment from now, once they are in it.
        let at = sitting.paused_at.unwrap_or(now).max(clock.started_at);
        let left = (clock.ends_at.as_second() - at.as_second()).max(0);
        out.insert("clock_seconds_left".into(), json!(left));
    }
    out
}

/// A row of the list.
fn row(ctx: &ToolContext<'_>, item: &Startable) -> Value {
    let mut out = Map::new();
    out.insert("session".into(), json!(handle(&item.from)));
    out.insert("name".into(), json!(item.name));
    out.insert("kind".into(), json!(kind_word(item.look)));
    if item.exercises.is_empty() {
        out.insert("steps".into(), json!(item.steps));
        if item.rounds > 1 {
            out.insert("rounds".into(), json!(item.rounds));
        }
    } else {
        out.insert("exercises".into(), json!(item.exercises));
    }
    if let Some(seconds) = item.seconds {
        out.insert("about_minutes".into(), json!(seconds.div_ceil(60)));
    }
    if let Some(time) = item.time {
        out.insert("time".into(), json!(time.strftime("%H:%M").to_string()));
    }
    if let Some(goal) = &item.goal {
        out.insert("goal".into(), json!(goal));
    }
    if let Some(at) = item.last_done {
        out.insert("last_done".into(), json!(ctx.local_time(at)));
    }
    if let Some(id) = item.task_id {
        out.insert("task_id".into(), json!(id.to_string()));
    }
    if item.done {
        out.insert("done".into(), json!(true));
    }
    if item.sitting.is_some() {
        out.insert("under_way".into(), json!(true));
    }
    Value::Object(out)
}

// ---- reads --------------------------------------------------------------

/// The saved session a call names.
fn saved_named(args: &Args<'_>, kept: &[SavedSession], said: &str) -> Result<SavedSession> {
    let found = kept
        .iter()
        .find(|s| handle(&SittingFrom::Saved { id: s.id }) == said.trim() || same(&s.name, said));
    found.cloned().ok_or_else(|| {
        args.bad(format!("there is no saved session {said:?}. list_sessions names them"))
    })
}

/// A saved session with its steps, as `save_session` takes them.
fn read_saved(saved: &SavedSession) -> Value {
    let steps: Vec<Value> = saved
        .steps
        .iter()
        .map(|step| {
            let mut out = Map::new();
            out.insert("what".into(), json!(step.what));
            if !step.how.is_empty() {
                out.insert("how".into(), json!(step.how));
            }
            if let Some(seconds) = step.seconds {
                out.insert("seconds".into(), json!(seconds));
            }
            if step.rest {
                out.insert("rest".into(), json!(true));
            }
            match step.ask {
                Some(StepAsk::Journal) => out.insert("journal".into(), json!(true)),
                // Kept by save_session for as long as the step keeps its name.
                Some(StepAsk::Tracker { .. }) => out.insert("asks_a_reading".into(), json!(true)),
                None => None,
            };
            Value::Object(out)
        })
        .collect();
    json!({
        "count": 1,
        "session": handle(&SittingFrom::Saved { id: saved.id }),
        "name": saved.name,
        "kind": kind_word(saved.look),
        "rounds": saved.rounds,
        "steps": steps,
    })
}

fn run_list_sessions(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    if let Some(said) = args.opt_str("session") {
        return Ok(read_saved(&saved_named(args, &ctx.vault.saved_sessions()?, said)?));
    }
    let overview = ctx.vault.sessions_overview(Timestamp::now())?;
    let rows = |items: &[Startable]| -> Vec<Value> {
        items.iter().filter(|i| !row_kept_back(ctx, i)).map(|i| row(ctx, i)).collect()
    };
    let open: Vec<Value> = overview
        .open
        .iter()
        .map(|s| {
            let name = if kept_back(ctx, s) { A_WORKOUT } else { &s.name };
            json!({ "id": s.id.to_string(), "name": name })
        })
        .collect();
    let (today, saved, ready) =
        (rows(&overview.today), rows(&overview.saved), rows(&overview.ready));
    let count = open.len() + today.len() + saved.len() + ready.len();
    Ok(json!({
        "count": count,
        "under_way": open,
        "today": today,
        "saved": saved,
        "ready_made": ready,
    }))
}

fn run_current_session(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let Some(sitting) = under_way(ctx, args)? else {
        return Ok(json!({ "count": 0, "note": "No session is under way." }));
    };
    if kept_back(ctx, &sitting) {
        return Ok(json!({ "count": 1, "id": sitting.id.to_string(), "name": A_WORKOUT }));
    }
    let units = Units::of(ctx);
    let mut out = view(&sitting, &units);
    out.insert("count".into(), json!(1));
    if let Some(cues) = how_it_is_done(ctx, &sitting)? {
        out.insert("how_it_is_done".into(), json!(cues));
    }
    let finished: Vec<String> =
        sitting.work().filter(|s| !s.waiting()).map(|s| step_words(s, &units)).collect();
    out.insert("done_so_far".into(), json!(finished));
    if sitting.exercises.is_empty() {
        let to_come: Vec<Value> = sitting
            .steps
            .iter()
            .filter(|s| s.waiting())
            .map(|s| json!({ "what": s.what, "seconds": s.seconds, "rest": s.is_rest() }))
            .collect();
        out.insert("to_come".into(), json!(to_come));
    } else {
        let exercises: Vec<Value> = sitting
            .exercises
            .iter()
            .map(|e| {
                let sets: Vec<&Step> = sets_of(&sitting, e.id).collect();
                let left = sets.iter().filter(|s| s.waiting()).count();
                let warming = sitting.steps.iter().filter(|s| s.exercise == Some(e.id) && s.warmup);
                let warm = warming.filter(|s| !s.is_rest() && s.waiting()).count();
                let mut out = json!({
                    "name": e.name,
                    "sets": sets.len(),
                    "sets_left": left,
                    "each": amount_words(amount_of(&sets), &units),
                });
                if warm > 0 {
                    out["warm_up_sets_left"] = json!(warm);
                }
                out
            })
            .collect();
        out.insert("exercises".into(), json!(exercises));
    }
    let others: Vec<String> = ctx
        .vault
        .open_sittings()?
        .iter()
        .filter(|s| s.id != sitting.id)
        .map(|s| if kept_back(ctx, s) { A_WORKOUT.to_string() } else { s.name.clone() })
        .collect();
    if !others.is_empty() {
        out.insert("also_under_way".into(), json!(others));
    }
    Ok(Value::Object(out))
}

/// How the exercise they are at is done, in the library's words.
fn how_it_is_done(ctx: &ToolContext<'_>, sitting: &Sitting) -> Result<Option<Vec<String>>> {
    let at = match sitting.current_step() {
        // Asked in the rest, it is about the set the rest is before.
        Some(rest) if rest.is_rest() => {
            sitting.steps.iter().skip_while(|s| s.id != rest.id).find(|s| !s.is_rest())
        }
        at => at,
    };
    let at = at.filter(|s| s.kind == StepKind::Set).and_then(|s| s.exercise);
    let Some(exercise) = at.and_then(|id| sitting.exercise(id)) else { return Ok(None) };
    let known = ctx.vault.exercise_known(&exercise.exercise, &exercise.name)?;
    Ok(known
        .map(|e| if e.cues.is_empty() { e.instructions } else { e.cues })
        .filter(|lines| !lines.is_empty()))
}

/// The sets of an exercise that count, its warm-up left out.
fn sets_of(sitting: &Sitting, exercise: u32) -> impl Iterator<Item = &Step> {
    sitting.steps.iter().filter(move |s| s.exercise == Some(exercise) && s.is_working_set())
}

/// What an exercise's sets ask: the next one's, or the last one's once all are
/// done.
fn amount_of(sets: &[&Step]) -> Amount {
    sets.iter().find(|s| s.waiting()).or(sets.last()).and_then(|s| s.amount).unwrap_or_default()
}

// ---- writes -------------------------------------------------------------

/// The steps of a `steps` argument.
fn steps_from(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Vec<SavedStep>> {
    let rows = objects(args, "steps")?;
    rows.iter()
        .map(|row| {
            let rest = row.get("rest").and_then(Value::as_bool).unwrap_or(false);
            let journal = row.get("journal").and_then(Value::as_bool).unwrap_or(false);
            if journal {
                refuse_answer(ctx, args, &StepAsk::Journal)?;
            }
            let what = words(row, "what");
            if what.is_empty() && !rest {
                return Err(args.bad("every step needs `what`"));
            }
            Ok(SavedStep {
                what,
                how: words(row, "how"),
                seconds: whole(row, "seconds"),
                rest,
                ask: journal.then_some(StepAsk::Journal),
            })
        })
        .collect()
}

fn objects<'a>(args: &Args<'a>, key: &str) -> Result<Vec<&'a Map<String, Value>>> {
    let bad = || args.bad(format!("`{key}` must be a list of objects"));
    let Some(value) = args.get(key) else { return Ok(Vec::new()) };
    value.as_array().ok_or_else(bad)?.iter().map(|v| v.as_object().ok_or_else(bad)).collect()
}

fn words(row: &Map<String, Value>, key: &str) -> String {
    row.get(key).and_then(Value::as_str).unwrap_or_default().trim().to_string()
}

fn figure(row: &Map<String, Value>, key: &str) -> Option<f64> {
    let value = row.get(key)?;
    value.as_f64().or_else(|| value.as_str()?.trim().parse().ok())
}

fn whole(row: &Map<String, Value>, key: &str) -> Option<u32> {
    figure(row, key).filter(|n| *n >= 0.0).map(|n| n.round().min(f64::from(u32::MAX)) as u32)
}

fn run_start_session(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    refuse_chat_only(ctx, args, "starting a session")?;
    let now = Timestamp::now();
    let task: Option<TaskId> = args.opt_id("task_id", "task")?;
    let named = args.opt_str("session");
    let steps = steps_from(ctx, args)?;
    let from = match (task, named, steps.is_empty()) {
        (Some(id), None, true) => SittingFrom::Task { id },
        (None, Some(said), true) => {
            let overview = ctx.vault.sessions_overview(now)?;
            let found = [&overview.today, &overview.saved, &overview.ready]
                .into_iter()
                .flatten()
                .filter(|item| !row_kept_back(ctx, item))
                .find(|item| handle(&item.from) == said.trim() || same(&item.name, said));
            found.map(|item| item.from.clone()).ok_or_else(|| {
                args.bad(format!("there is nothing called {said:?}. list_sessions names them"))
            })?
        }
        (None, None, false) => SittingFrom::Steps {
            name: args.opt_str("name").unwrap_or_default().to_string(),
            look: kind_from(args)?.unwrap_or(SessionLook::Checklist),
            rounds: args.opt_u32("rounds").unwrap_or(1),
            steps,
        },
        _ => return Err(args.bad("give exactly one of `task_id`, `session` or `steps`")),
    };
    refuse_kept_back(ctx, args, &ctx.vault.preview_sitting(&from, now)?)?;
    let before = ctx.vault.open_sittings()?;
    let sitting = ctx.vault.start_sitting(&from, None, now)?;
    let mut out = view(&sitting, &Units::of(ctx));
    out.insert("ok".into(), json!(true));
    if before.iter().any(|s| s.id == sitting.id) {
        out.insert("already_under_way".into(), json!(true));
    }
    Ok(Value::Object(out))
}

/// Do one act on a session, as of now.
fn act(ctx: &ToolContext<'_>, sitting: &Sitting, act: Act) -> Result<Sitting> {
    let now = Timestamp::now();
    let act = StampedAct::new(uuid::Uuid::now_v7().to_string(), now, act);
    ctx.vault.act_on_sitting(sitting.id, &[act], now)
}

/// The step "done" means, and what was done at it.
fn done_act(
    ctx: &ToolContext<'_>,
    args: &Args<'_>,
    sitting: &Sitting,
    units: &Units,
) -> Result<Act> {
    let reps = args.opt_u32("reps");
    let weight_kg = args.opt_f64("weight").map(|w| units.kg(args, w)).transpose()?;
    let note = args.opt_str("note");
    let nothing_left = || args.bad("nothing is left to do: finish it");
    let mut step = sitting.current_step().ok_or_else(nothing_left)?;
    // Reps said during a rest are of the set after it.
    if step.is_rest() && (reps.is_some() || weight_kg.is_some() || note.is_some()) {
        let after = sitting.steps.iter().skip_while(|s| s.id != step.id);
        step = after.filter(|s| !s.is_rest()).find(|s| s.waiting()).ok_or_else(nothing_left)?;
    }
    if (reps.is_some() || weight_kg.is_some()) && step.kind != StepKind::Set {
        return Err(args.bad(format!("{:?} is not a set: leave out reps and weight", step.what)));
    }
    let mut did = Did { reps, weight_kg, ..Did::default() };
    if let Some(note) = note {
        if let Some(ask) = &step.ask {
            refuse_answer(ctx, args, ask)?;
        }
        match &step.ask {
            Some(StepAsk::Journal) => did.text = note.to_string(),
            Some(StepAsk::Tracker { .. }) => {
                let value = note.trim().parse().map_err(|_| {
                    args.bad("this step asks for a number: give it alone as `note`")
                })?;
                did.value = Some(value);
            }
            None => {
                return Err(args.bad(format!("{:?} asks nothing: leave out `note`", step.what)));
            }
        }
    }
    Ok(Act::Done { step: step.id, did: (did != Did::default()).then_some(did) })
}

fn run_session_step(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let action = args.str("action")?.trim().to_lowercase();
    let sitting = required_under_way(ctx, args)?;
    let units = Units::of(ctx);
    if action != "done" && (args.has_key("reps") || args.has_key("weight")) {
        return Err(args.bad("`reps` and `weight` go with done"));
    }
    if action != "done" && action != "finish" && args.has_key("note") {
        return Err(args.bad("`note` goes with done or finish"));
    }
    let pressed = match action.as_str() {
        "done" => done_act(ctx, args, &sitting, &units)?,
        "skip" => {
            let step =
                sitting.current.ok_or_else(|| args.bad("nothing is left to skip: finish it"))?;
            Act::Skip { step }
        }
        "undo" => Act::Undo,
        "pause" => Act::Pause,
        "resume" => Act::Resume,
        "finish" => Act::Finish {
            effort: args.opt_u32("effort").map(|e| e.clamp(1, 10) as u8),
            felt: args.opt_str("note").unwrap_or_default().to_string(),
        },
        other => {
            return Err(
                args.bad(format!("`action` must be one of {}, got {other:?}", ACTIONS.join(", ")))
            );
        }
    };
    let after = act(ctx, &sitting, pressed)?;
    let mut out = view(&after, &units);
    out.insert("ok".into(), json!(true));
    if after.rev == sitting.rev {
        out.insert("changed".into(), json!(false));
    }
    if !after.is_open() {
        let mut logged = Vec::new();
        if after.workout_id.is_some() {
            logged.push("a workout in Health");
        }
        if after.block_id.is_some() {
            logged.push("the time on their calendar");
        }
        if after.entry_id.is_some() {
            logged.push("a line in their journal");
        }
        out.insert("logged".into(), json!(logged));
    }
    Ok(Value::Object(out))
}

/// What is left of a workout, from the call's `exercises`. A number left out
/// stays as it is.
fn today_exercises(
    ctx: &ToolContext<'_>,
    args: &Args<'_>,
    sitting: &Sitting,
    units: &Units,
) -> Result<Vec<TodayExercise>> {
    let own = ctx.vault.health_settings().unwrap_or_default().exercises;
    let mut held: Vec<_> = sitting.exercises.iter().collect();
    let mut out = Vec::new();
    for row in objects(args, "exercises")? {
        let name = words(row, "name");
        if name.is_empty() {
            return Err(args.bad("every exercise needs a `name`"));
        }
        let weight_kg = figure(row, "weight").map(|w| units.kg(args, w)).transpose()?;
        let (reps, seconds) = (whole(row, "reps"), whole(row, "seconds"));
        let sets = whole(row, "sets");
        let warmup_sets = whole(row, "warm_up_sets");
        if let Some(place) = held.iter().position(|e| same(&e.name, &name)) {
            let exercise = held.remove(place);
            let have: Vec<&Step> = sets_of(sitting, exercise.id).collect();
            let amount = amount_of(&have);
            out.push(TodayExercise {
                id: Some(exercise.id),
                name: exercise.name.clone(),
                exercise: exercise.exercise.clone(),
                measure: exercise.measure,
                sets: sets.unwrap_or(have.len() as u32),
                reps: reps.or(amount.reps),
                weight_kg: weight_kg.or(amount.weight_kg),
                seconds: seconds.or(amount.seconds),
                metres: amount.metres,
                warmup_sets,
                ..TodayExercise::default()
            });
            continue;
        }
        let Some(sets) = sets.filter(|s| *s > 0) else {
            return Err(args.bad(format!("{name:?} is new today: give its `sets`")));
        };
        let theirs = own.iter().find(|e| same(&e.name, &name));
        let info = match theirs {
            Some(own) => Some(ExerciseInfo::from_own(own)),
            None => training::best_exercise(&name),
        };
        let (exercise, measure) = match &info {
            Some(info) => (info.id.clone(), info.measure),
            None if weight_kg.is_some() => (String::new(), Measure::WeightReps),
            None if seconds.is_some() && reps.is_none() => (String::new(), Measure::Time),
            None => (String::new(), Measure::Reps),
        };
        let added = TodayExercise {
            name,
            exercise,
            measure,
            sets,
            reps,
            weight_kg,
            seconds,
            warmup_sets,
            ..TodayExercise::default()
        };
        out.push(added.stretched(info.as_ref()));
    }
    Ok(out)
}

/// What is left of a list, from the call's `steps`: one that is named as a step
/// still to come is that step.
fn today_steps(
    ctx: &ToolContext<'_>,
    args: &Args<'_>,
    sitting: &Sitting,
) -> Result<Vec<TodayStep>> {
    let mut held: Vec<&Step> = sitting.steps.iter().filter(|s| s.waiting()).collect();
    Ok(steps_from(ctx, args)?
        .into_iter()
        .map(|want| {
            let place = held.iter().position(|s| {
                s.is_rest() == want.rest && (want.what.is_empty() || same(&s.what, &want.what))
            });
            match place.map(|i| held.remove(i)) {
                Some(step) => TodayStep {
                    id: Some(step.id),
                    what: step.what.clone(),
                    how: if want.how.is_empty() { step.how.clone() } else { want.how },
                    seconds: want.seconds.or(step.seconds),
                    rest: want.rest,
                    ask: step.ask.clone(),
                },
                None => TodayStep {
                    id: None,
                    what: if want.what.is_empty() { "Rest".to_string() } else { want.what },
                    how: want.how,
                    seconds: want.seconds,
                    rest: want.rest,
                    ask: want.ask,
                },
            }
        })
        .collect())
}

fn run_change_session(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let sitting = required_under_way(ctx, args)?;
    let workout = !sitting.exercises.is_empty();
    let (wanted, other) = if workout { ("exercises", "steps") } else { ("steps", "exercises") };
    let unit = lifting_unit_from(args)?.filter(|_| workout);
    if (!args.has_key(wanted) && unit.is_none()) || args.has_key(other) {
        return Err(args.bad(format!("this one is changed with `{wanted}`, not `{other}`")));
    }
    let units = unit.map_or_else(|| Units::of(ctx), |unit| Units(unit.to_string()));
    let change = if workout {
        let exercises = if args.has_key(wanted) {
            today_exercises(ctx, args, &sitting, &units)?
        } else {
            sitting.exercises_today()
        };
        TodayChange { exercises, pounds: unit.map(|u| u == "lb"), ..TodayChange::default() }
    } else {
        TodayChange { steps: today_steps(ctx, args, &sitting)?, ..TodayChange::default() }
    };
    if let Some(unit) = unit {
        let mut settings = ctx.vault.health_settings()?;
        settings.units.lifting = Some(unit.to_string());
        ctx.vault.save_health_settings(&settings)?;
    }
    let mut after = act(ctx, &sitting, Act::Change { change })?;
    // A change goes on from a pause, and the unit alone is not to.
    if !args.has_key(wanted) && sitting.paused_at.is_some() && after.paused_at.is_none() {
        after = act(ctx, &after, Act::Pause)?;
    }
    let mut out = view(&after, &units);
    out.insert("ok".into(), json!(true));
    if let Some(unit) = unit {
        out.insert("unit".into(), json!(unit));
    }
    let changed = after.rev != sitting.rev;
    out.insert("changed".into(), json!(changed || unit.is_some()));
    if changed && args.has_key(wanted) {
        out.insert("note".into(), json!("Changed for this time only: the saved one is unchanged."));
    }
    Ok(Value::Object(out))
}

fn lifting_unit_from(args: &Args<'_>) -> Result<Option<&'static str>> {
    let Some(said) = args.opt_str("unit") else { return Ok(None) };
    let known = LIFTING_UNITS.iter().find(|u| u.eq_ignore_ascii_case(said.trim()));
    known.copied().map(Some).ok_or_else(|| args.bad("`unit` must be kg or lb"))
}

fn kind_from(args: &Args<'_>) -> Result<Option<SessionLook>> {
    let Some(said) = args.opt_str("kind") else { return Ok(None) };
    Ok(Some(match said.trim().to_lowercase().replace(' ', "_").as_str() {
        "stretch" => SessionLook::Stretch,
        "wind_down" => SessionLook::WindDown,
        "focus" => SessionLook::Focus,
        "review" => SessionLook::Review,
        "checklist" => SessionLook::Checklist,
        "other" | "session" => SessionLook::Other,
        _ => {
            return Err(
                args.bad(format!("`kind` must be one of {}, got {said:?}", KINDS.join(", ")))
            );
        }
    }))
}

fn run_save_session(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let now = Timestamp::now();
    let kept = ctx.vault.saved_sessions()?;
    let mut steps = steps_from(ctx, args)?;
    let mut saved = match args.opt_str("session") {
        Some(said) => saved_named(args, &kept, said)?,
        None => {
            let name = args.str("name")?;
            if steps.is_empty() {
                return Err(args.bad("`steps` is required for a new one"));
            }
            if let Some(taken) = kept.iter().find(|s| same(&s.name, name)) {
                return Err(args.bad(format!(
                    "there is already a saved session of that name. To change it, pass \
                     session: \"saved:{}\"",
                    taken.id
                )));
            }
            SavedSession::new(name, SessionLook::Other, now)
        }
    };
    if let Some(name) = args.opt_str("name") {
        saved.name = name.to_string();
    }
    if let Some(look) = kind_from(args)? {
        saved.look = look;
    }
    if let Some(rounds) = args.opt_u32("rounds") {
        saved.rounds = rounds;
    }
    if !steps.is_empty() {
        // A step that stays keeps the question it put, which a tracker's cannot
        // be written here.
        for step in steps.iter_mut().filter(|s| s.ask.is_none()) {
            step.ask = saved
                .steps
                .iter()
                .find(|old| same(&old.what, &step.what))
                .and_then(|old| old.ask.clone());
        }
        saved.steps = steps;
    }
    saved.updated_at = now;
    let saved = ctx.vault.save_saved_session(&saved)?;
    done("saved", "saved session", &saved.name, saved.id.to_string())
}
