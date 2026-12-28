//! From what is saved, planned or asked for, to the steps of a sitting.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::change::{MAX_SETS, resize};
use super::{
    Amount, Exercise, MAX_STEP_SECONDS, MAX_WHAT_CHARS, Ramp, SavedStep, SessionLook, Sitting,
    SittingFrom, Step, StepKind, Why, cut,
};
use crate::health::Activity;
use crate::health::training::{self, Measure};
use crate::id::{GoalId, SittingId, TaskId};

/// The sets of an exercise, as planned: "5×5 @ 140 kg", "3 × 60 s".
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PlannedSets {
    #[serde(default)]
    pub sets: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reps: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight_kg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metres: Option<f64>,
}

impl PlannedSets {
    pub fn of(amount: Amount) -> Self {
        Self {
            sets: 0,
            reps: amount.reps,
            weight_kg: amount.weight_kg,
            seconds: amount.seconds,
            metres: amount.metres,
        }
    }

    pub fn amount(&self) -> Amount {
        Amount {
            reps: self.reps,
            weight_kg: self.weight_kg,
            seconds: self.seconds,
            metres: self.metres,
        }
    }
}

/// One thing to be done, on the way to being steps.
#[derive(Debug, Clone, PartialEq)]
pub enum Planned {
    Step(Step),
    Sets {
        name: String,
        /// Its id in the library or among the person's own; empty for neither.
        exercise: String,
        measure: Measure,
        planned: PlannedSets,
        rest_seconds: u32,
        ramp: Option<Ramp>,
        stretch: bool,
        sides: bool,
        why: Option<Why>,
    },
}

/// Everything a sitting starts with.
#[derive(Debug, Clone, PartialEq)]
pub struct Blueprint {
    pub name: String,
    pub look: SessionLook,
    pub activity: Option<Activity>,
    pub from: SittingFrom,
    pub goal_id: Option<GoalId>,
    pub task_id: Option<TaskId>,
    pub plan: Vec<Planned>,
}

impl Blueprint {
    /// The sitting, not yet begun: [`Sitting::begin`] puts it on its first
    /// step.
    pub fn sitting(self, now: Timestamp) -> Sitting {
        let mut steps: Vec<Step> = Vec::new();
        let mut exercises: Vec<Exercise> = Vec::new();
        let mut next_id = 1;
        for planned in self.plan {
            match planned {
                Planned::Step(mut step) => {
                    step.id = next_id;
                    next_id += 1;
                    steps.push(step);
                }
                Planned::Sets {
                    name,
                    exercise,
                    measure,
                    mut planned,
                    rest_seconds,
                    mut ramp,
                    stretch,
                    sides,
                    why,
                } => {
                    planned.sets = planned.sets.clamp(1, MAX_SETS);
                    // Five heavy and then three light: warm by then.
                    let again = |e: &Exercise| {
                        (e.exercise == exercise && !exercise.is_empty())
                            || e.name.trim().eq_ignore_ascii_case(name.trim())
                    };
                    if let Some(ramp) = ramp.as_mut().filter(|r| r.sets.is_none())
                        && exercises.iter().any(again)
                    {
                        ramp.sets = Some(0);
                    }
                    let exercise = Exercise {
                        id: exercises.len() as u32 + 1,
                        name: cut(&name, MAX_WHAT_CHARS),
                        exercise,
                        measure,
                        planned,
                        rest_seconds: rest_seconds.min(MAX_STEP_SECONDS),
                        ramp,
                        stretch,
                        sides,
                        eased: false,
                        why,
                    };
                    steps.extend(resize(
                        &exercise,
                        Vec::new(),
                        planned.sets,
                        planned.amount(),
                        &mut next_id,
                    ));
                    exercises.push(exercise);
                }
            }
        }
        // Nothing comes after the last break.
        while steps.last().is_some_and(|s| s.is_rest()) {
            steps.pop();
        }
        Sitting {
            id: SittingId::new(),
            // A task's title can be longer than a workout's name may be.
            name: cut(&self.name, MAX_WHAT_CHARS),
            look: self.look,
            activity: self.activity,
            from: self.from,
            goal_id: self.goal_id,
            task_id: self.task_id,
            steps,
            exercises,
            current: None,
            clock: None,
            started_at: now,
            paused_at: None,
            paused_seconds: 0,
            last_at: now,
            ended_at: None,
            outcome: None,
            effort: None,
            felt: String::new(),
            order: Vec::new(),
            ops: Vec::new(),
            rev: 0,
            workout_id: None,
            block_id: None,
            entry_id: None,
            answered: Vec::new(),
            updated_at: now,
        }
    }
}

impl Sitting {
    /// Be on the first step, from `now`.
    pub fn begin(&mut self, now: Timestamp) {
        self.started_at = now;
        self.last_at = now;
        self.updated_at = now;
        self.pick_up(now);
    }
}

/// The steps of a list gone through `rounds` times.
pub fn steps_of(steps: &[SavedStep], rounds: u32) -> Vec<Planned> {
    let rounds = rounds.clamp(1, super::MAX_ROUNDS);
    let mut out = Vec::with_capacity(steps.len() * rounds as usize);
    for n in 1..=rounds {
        for step in steps {
            out.push(Planned::Step(Step {
                kind: if step.rest && step.seconds.is_some() {
                    StepKind::Rest
                } else if step.ask.is_some() {
                    StepKind::Ask
                } else {
                    StepKind::Do
                },
                what: step.what.clone(),
                how: step.how.clone(),
                n,
                of: rounds,
                seconds: step.seconds,
                ask: if step.rest { None } else { step.ask.clone() },
                ..Step::default()
            }));
        }
    }
    out
}

/// One step that is only its words, and perhaps a time.
pub fn one_step(what: &str, how: &str, seconds: Option<u32>) -> Planned {
    Planned::Step(Step {
        what: cut(what, MAX_WHAT_CHARS),
        how: cut(how, super::MAX_HOW_CHARS),
        n: 1,
        of: 1,
        seconds: seconds.filter(|s| *s > 0).map(|s| s.min(MAX_STEP_SECONDS)),
        ..Step::default()
    })
}

/// What goes on the bar after a day when every rep was made, when nothing was
/// said: the usual jumps for a barbell, and none for anything else. A dumbbell
/// goes up when somebody picks up the next one.
pub fn default_step_kg(exercise: &str, equipment: &str, pounds: bool) -> Option<f64> {
    if equipment != "barbell" {
        return None;
    }
    const POUND: f64 = 0.453_592_37;
    let heavy = exercise.to_lowercase().contains("deadlift");
    Some(match (pounds, heavy) {
        (false, false) => 2.5,
        (false, true) => 5.0,
        (true, false) => 5.0 * POUND,
        (true, true) => 10.0 * POUND,
    })
}

/// The exercise a name means and how it is counted, from what was planned when
/// the library has nothing to say.
pub fn measure_of(info: Option<&training::ExerciseInfo>, planned: &PlannedSets) -> Measure {
    // One the library times is counted when it was written in reps.
    if let Some(info) = info
        && (info.measure != Measure::Time || planned.reps.is_none())
    {
        return info.measure;
    }
    if planned.weight_kg.is_some() {
        Measure::WeightReps
    } else if planned.metres.is_some() {
        Measure::DistanceTime
    } else if planned.seconds.is_some() && planned.reps.is_none() {
        Measure::Time
    } else {
        Measure::Reps
    }
}
