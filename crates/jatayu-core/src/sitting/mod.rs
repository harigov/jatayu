//! Sessions done step by step: a workout set by set, an evening wind-down,
//! rounds of focus, a review, a checklist. See
//! `docs/plans/step-by-step-sessions.md`.
//!
//! Three things are kept apart:
//!
//! - a [`SavedSession`] is a list worth doing again;
//! - a [`Sitting`] is one doing of it: which step is current, what the clock
//!   says, what was done. "Session" was taken (a goal's plan has them, see
//!   [`crate::task::Session`]), so the doing has a word of its own in code and
//!   never on screen;
//! - what comes of it goes where such a thing already goes: a workout to
//!   Health, an hour to the calendar, a line to the journal.
//!
//! A sitting is changed only by an [`Act`] (`act.rs`), each with an id of its
//! own, so a phone that was offline can send what was pressed again without a
//! set counting twice. The rules are plain functions of the sitting and the
//! moment; `ui/src/lib/sessions/sitting.ts` follows them too, so a press shows
//! at once, and `tests/fixtures/sittings.json` holds the two to the same
//! answers.

mod act;
mod build;
mod cards;
mod change;
mod help;
mod kits;
mod next;
mod overview;
mod warmup;
mod written;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::health::Activity;
use crate::health::training::Measure;
use crate::id::{
    BlockId, EntryId, GoalId, SavedSessionId, SittingId, TaskId, TrackerId, WorkoutId,
};
use crate::task::BlockSubject;

pub use act::{Act, StampedAct};
pub use build::{Blueprint, Planned, PlannedSets, default_step_kg, measure_of, one_step, steps_of};
pub use cards::{SittingAlarm, SittingCard, SittingCards, cards};
pub use change::{TodayChange, TodayExercise, TodayStep};
pub use help::ToShow;
pub use kits::{FIVE_BY_FIVE, Kit, STRETCH, kit, kits, workout_kit_routines};
pub use next::{NextWeight, Why, WhyKind, next_weight};
pub use overview::{SessionsOverview, Startable};
pub use warmup::{MAX_WARMUP_SETS, Ramp};
pub use written::{Written, parse_sets, sets_words, with_weight};

pub use crate::record::aad::sittings::{saved_session_aad, sitting_aad};

/// The most steps one sitting or saved session holds, its rests included.
pub const MAX_STEPS: usize = 200;
/// The most rounds of a saved session.
pub const MAX_ROUNDS: u32 = 20;
/// The longest name of a session, in characters.
pub const MAX_NAME_CHARS: usize = 80;
/// The longest a step's own words may be, in characters.
pub const MAX_WHAT_CHARS: usize = 120;
/// The longest line about how a step is done, in characters.
pub const MAX_HOW_CHARS: usize = 400;
/// The longest clock on one step: eight hours.
pub const MAX_STEP_SECONDS: u32 = 8 * 3600;
/// The most saved sessions a vault keeps.
pub const MAX_SAVED: usize = 200;
/// How long there is to get into a stretch before its clock counts.
pub const STRETCH_LEAD_SECONDS: u32 = 5;
/// How long a stretch is held when nothing says.
pub const STRETCH_SECONDS: u32 = 30;
/// How many act ids a sitting remembers, to know one it has had before.
pub const MAX_OPS: usize = 400;
/// How long a session under way may sit with nothing pressed before it is
/// closed at the last thing that was.
pub const IDLE_HOURS: i64 = 4;
/// How long finished sittings are kept. What came of one is in Health, the
/// calendar or the journal; the sitting itself is only the working state.
pub const KEEP_DAYS: i64 = 30;

/// What sort of session it is: its picture and colour, and where it is logged
/// when it is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum SessionLook {
    /// Sets and rests. Logged as a workout in Health.
    Workout,
    /// Holding one stretch after another. Logged as a workout in Health too.
    Stretch,
    WindDown,
    Focus,
    Review,
    Checklist,
    /// A clock on something, and nothing else.
    Clock,
    #[default]
    Other,
}

impl SessionLook {
    /// Whether the time it took goes on the calendar as time spent. A workout
    /// is a workout, and nobody is billed for brushing their teeth.
    pub fn logs_time(self) -> bool {
        matches!(
            self,
            SessionLook::Focus | SessionLook::Review | SessionLook::Clock | SessionLook::Other
        )
    }
}

/// A question a step puts, and where the answer goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "to", rename_all = "camelCase")]
pub enum StepAsk {
    /// A line or two, written in the journal when the session is finished.
    Journal,
    /// A reading for a tracker of theirs.
    Tracker { id: TrackerId },
}

/// One step of a [`SavedSession`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SavedStep {
    pub what: String,
    /// How it is done, in a line: "In for 4, out for 6".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub how: String,
    /// How long it is for, when it is for a time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u32>,
    /// A break: it starts and moves on by itself. Needs `seconds`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rest: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<StepAsk>,
}

/// A list worth doing again. A workout is not one: the exercises and weights
/// of those are Health's saved workouts ([`crate::health::TrainingRoutine`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SavedSession {
    pub id: SavedSessionId,
    pub name: String,
    #[serde(default)]
    pub look: SessionLook,
    /// How many times the steps are gone through.
    #[serde(default = "one")]
    pub rounds: u32,
    pub steps: Vec<SavedStep>,
    /// The ready-made one it was, so that one is not offered beside it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_done: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

fn one() -> u32 {
    1
}

impl SavedSession {
    pub fn new(name: impl Into<String>, look: SessionLook, now: Timestamp) -> Self {
        Self {
            id: SavedSessionId::new(),
            name: name.into(),
            look,
            rounds: 1,
            steps: Vec::new(),
            kit: String::new(),
            last_done: None,
            created_at: now,
            updated_at: now,
        }
    }

    /// Trim the words, and refuse a list that could not be gone through.
    pub fn check(&mut self) -> Result<()> {
        self.name = self.name.trim().to_string();
        if self.name.is_empty() {
            return Err(Error::Invalid("a saved session needs a name".into()));
        }
        if self.name.chars().count() > MAX_NAME_CHARS {
            return Err(Error::Invalid(format!(
                "a session’s name is at most {MAX_NAME_CHARS} characters"
            )));
        }
        if self.look == SessionLook::Workout {
            return Err(Error::Invalid("a workout is saved in Health".into()));
        }
        self.rounds = self.rounds.clamp(1, MAX_ROUNDS);
        check_steps(&mut self.steps)?;
        if self.steps.len() * self.rounds as usize > MAX_STEPS {
            return Err(Error::Invalid(format!("a session has at most {MAX_STEPS} steps")));
        }
        Ok(())
    }

    /// How long it takes when every step with a time takes that long, and
    /// nothing else takes any.
    pub fn seconds(&self) -> u32 {
        let round: u32 = self.steps.iter().filter_map(|s| s.seconds).sum();
        let last_rest = match self.steps.last() {
            Some(s) if s.rest => s.seconds.unwrap_or(0),
            _ => 0,
        };
        (round * self.rounds).saturating_sub(last_rest)
    }

    /// The steps somebody does, breaks left out, over every round.
    pub fn to_do(&self) -> usize {
        self.steps.iter().filter(|s| !s.rest).count() * self.rounds as usize
    }
}

/// Trim a list of steps, drop the blank ones, and refuse one that is no list.
pub fn check_steps(steps: &mut Vec<SavedStep>) -> Result<()> {
    for step in steps.iter_mut() {
        step.what = cut(&step.what, MAX_WHAT_CHARS);
        step.how = cut(&step.how, MAX_HOW_CHARS);
        step.seconds = step.seconds.filter(|s| *s > 0).map(|s| s.min(MAX_STEP_SECONDS));
        step.rest = step.rest && step.seconds.is_some();
        if step.rest {
            step.ask = None;
            if step.what.is_empty() {
                step.what = "Rest".to_string();
            }
        }
    }
    steps.retain(|s| !s.what.is_empty());
    if !steps.iter().any(|s| !s.rest) {
        return Err(Error::Invalid("a session needs a step".into()));
    }
    if steps.len() > MAX_STEPS {
        return Err(Error::Invalid(format!("a session has at most {MAX_STEPS} steps")));
    }
    Ok(())
}

pub fn cut(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect::<String>().trim_end().to_string()
}

/// What a sitting was started from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SittingFrom {
    /// A task: a session of a goal's plan, one that starts something saved, one
    /// with subtasks, or just a task to put a clock on.
    Task {
        id: TaskId,
    },
    Saved {
        id: SavedSessionId,
    },
    /// One of Health's saved workouts, by its id there.
    Workout {
        id: String,
    },
    /// One of the ready-made lists ([`kits`]).
    Kit {
        id: String,
    },
    /// Only a clock, on a task, a project or nothing in particular. With
    /// `seconds` it counts down.
    Clock {
        subject: BlockSubject,
        #[serde(default)]
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seconds: Option<u32>,
    },
    /// A list written for this once: "walk me through descaling the coffee
    /// machine".
    Steps {
        name: String,
        #[serde(default)]
        look: SessionLook,
        #[serde(default = "one")]
        rounds: u32,
        steps: Vec<SavedStep>,
    },
}

/// What a set is, or was: whichever of these the exercise is counted in.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Amount {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reps: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight_kg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metres: Option<f64>,
}

/// What was done at a step, as far as it differs from what it asked for, or
/// what was answered.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Did {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reps: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight_kg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metres: Option<f64>,
    /// The answer to a [`StepAsk::Journal`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// The answer to a [`StepAsk::Tracker`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum StepKind {
    #[default]
    Do,
    /// One set of an exercise.
    Set,
    /// A break. The only kind that ends by itself.
    Rest,
    Ask,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum StepState {
    #[default]
    Waiting,
    Done,
    Skipped,
}

/// One step of a [`Sitting`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Step {
    /// Its number in this sitting, never used again: a step taken away today
    /// leaves a gap.
    pub id: u32,
    #[serde(default)]
    pub kind: StepKind,
    pub what: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub how: String,
    /// The [`Exercise`] a set, or the rest after one, belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exercise: Option<u32>,
    /// Which one this is of how many: set 3 of 5, round 2 of 4. `of` is 1 when
    /// there is only the one.
    #[serde(default = "one")]
    pub n: u32,
    #[serde(default = "one")]
    pub of: u32,
    /// A light set on the way to the ones that count, or the rest after one.
    /// Numbered apart from them: "Warm-up 2 of 3".
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub warmup: bool,
    /// How long it is for, on a clock of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u32>,
    /// What a set asks for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<Amount>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<StepAsk>,
    /// The subtask this step stands for, checked off with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    #[serde(default)]
    pub state: StepState,
    /// When it was done or skipped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub did: Option<Did>,
}

impl Step {
    pub fn waiting(&self) -> bool {
        self.state == StepState::Waiting
    }
    pub fn is_rest(&self) -> bool {
        self.kind == StepKind::Rest
    }
    /// A set that counts: not one to warm up with.
    pub fn is_working_set(&self) -> bool {
        self.kind == StepKind::Set && !self.warmup
    }
}

/// An exercise of a workout under way: what was planned for today, and how
/// today has turned out against it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Exercise {
    pub id: u32,
    pub name: String,
    /// A library id or an own exercise's; empty when it is neither.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub exercise: String,
    #[serde(default)]
    pub measure: Measure,
    /// What it was to be when the workout was started, before any change today.
    pub planned: PlannedSets,
    #[serde(default)]
    pub rest_seconds: u32,
    /// How it is warmed up to. None for one that is not lifted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ramp: Option<Ramp>,
    /// A stretch: the clock of each hold starts by itself, a moment after it
    /// is come to ([`STRETCH_LEAD_SECONDS`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stretch: bool,
    /// Done one side at a time: the odd sets are the left, the even the right.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sides: bool,
    /// Lighter or fewer than planned, by choice. Such a day is not held
    /// against the next one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub eased: bool,
    /// Why the planned weight is what it is, when last time decided it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<Why>,
}

/// A clock running on the current step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StepClock {
    pub started_at: Timestamp,
    pub ends_at: Timestamp,
    /// The whole of it, for drawing how far along it is.
    pub seconds: u32,
}

/// How a sitting ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Finished,
    /// Left alone for hours, and ended where it was left.
    Closed,
    /// Thrown away: nothing is logged.
    Dropped,
}

/// One doing of a session. See the module docs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Sitting {
    pub id: SittingId,
    pub name: String,
    #[serde(default)]
    pub look: SessionLook,
    /// What sort of exercise it is, for one that is any: what it is logged as
    /// in Health, and what an iPhone tells Apple Health is going on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<Activity>,
    pub from: SittingFrom,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal_id: Option<GoalId>,
    /// The task it does, marked done with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    pub steps: Vec<Step>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exercises: Vec<Exercise>,
    /// The current step. `None` once there is nothing left to do but finish.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clock: Option<StepClock>,
    pub started_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused_at: Option<Timestamp>,
    /// How long it has been paused for, over every pause that has ended.
    #[serde(default)]
    pub paused_seconds: u32,
    /// When something was last pressed.
    pub last_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Outcome>,
    /// How hard it was, 1 to 10, and a word on how it went.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<u8>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub felt: String,
    /// The steps done or skipped, in the order they were, for Undo.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<u32>,
    /// The ids of the acts it has had.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ops: Vec<String>,
    /// Goes up with every act. The higher of two copies is the newer.
    #[serde(default)]
    pub rev: u32,
    /// What came of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workout_id: Option<WorkoutId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_id: Option<BlockId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_id: Option<EntryId>,
    /// The steps whose answers are written down.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answered: Vec<u32>,
    pub updated_at: Timestamp,
}

impl Sitting {
    /// Whether it is under way.
    pub fn is_open(&self) -> bool {
        self.outcome.is_none()
    }

    pub fn step(&self, id: u32) -> Option<&Step> {
        self.steps.iter().find(|s| s.id == id)
    }

    pub(crate) fn step_mut(&mut self, id: u32) -> Option<&mut Step> {
        self.steps.iter_mut().find(|s| s.id == id)
    }

    pub fn current_step(&self) -> Option<&Step> {
        self.current.and_then(|id| self.step(id))
    }

    pub fn exercise(&self, id: u32) -> Option<&Exercise> {
        self.exercises.iter().find(|e| e.id == id)
    }

    /// Whether `step` is a hold, which has a moment to get into place before
    /// its clock counts: a stretch out of the library, or a step with a time in
    /// a list of stretches somebody wrote.
    pub(crate) fn is_stretch(&self, step: &Step) -> bool {
        step.seconds.is_some()
            && match step.kind {
                StepKind::Set => {
                    step.exercise.and_then(|id| self.exercise(id)).is_some_and(|e| e.stretch)
                }
                StepKind::Do => self.look == SessionLook::Stretch,
                StepKind::Rest | StepKind::Ask => false,
            }
    }

    /// The steps that are done or to be done, breaks left out.
    pub fn work(&self) -> impl Iterator<Item = &Step> {
        self.steps.iter().filter(|s| !s.is_rest())
    }

    pub fn done(&self) -> usize {
        self.work().filter(|s| s.state == StepState::Done).count()
    }

    /// Whether everything was done: a session left early is not one done. One
    /// with no warm-up is.
    pub fn all_done(&self) -> bool {
        self.work().filter(|s| !s.warmup).all(|s| s.state == StepState::Done)
    }

    /// Only a clock on something, which no number of quiet hours ends.
    pub fn is_clock(&self) -> bool {
        self.look == SessionLook::Clock
    }

    /// When it was over, as far as can be said at `at`: with nothing left to
    /// do, when the last of it was done.
    pub fn over_at(&self, at: Timestamp) -> Timestamp {
        if self.is_clock() || self.work().any(Step::waiting) {
            return at;
        }
        self.work().filter_map(|s| s.at).max().map_or(at, |last| last.min(at))
    }

    /// How long it has gone on at `now`, pauses left out.
    pub fn seconds(&self, now: Timestamp) -> i64 {
        let end = self.ended_at.or(self.paused_at).unwrap_or_else(|| self.over_at(now));
        (end.as_second() - self.started_at.as_second() - i64::from(self.paused_seconds)).max(0)
    }

    /// What is asked before a sitting is stored.
    pub fn check(&self) -> Result<()> {
        if self.name.trim().is_empty() {
            return Err(Error::Invalid("a session needs a name".into()));
        }
        if self.steps.is_empty() {
            return Err(Error::Invalid("a session needs a step".into()));
        }
        if self.steps.len() > MAX_STEPS {
            return Err(Error::Invalid(format!("a session has at most {MAX_STEPS} steps")));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
