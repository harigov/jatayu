//! Changing what is left of a sitting, for this once: a lighter bar, fewer
//! sets, another exercise, a wind-down cut short. What is saved stays as it
//! is, and what is done stays done.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::act::{MAX_KG, MAX_METRES, could_be};
use super::{
    Amount, Exercise, MAX_HOW_CHARS, MAX_STEP_SECONDS, MAX_STEPS, MAX_WHAT_CHARS, PlannedSets,
    Sitting, Step, StepAsk, StepKind, cut,
};
use crate::health::training::Measure;

/// The most sets of one exercise.
pub(super) const MAX_SETS: u32 = 20;

/// What is left, as it is to be. `exercises` for a workout, `steps` for
/// anything else: whole lists, in order, and whatever is not in one is not
/// done today.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TodayChange {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exercises: Vec<TodayExercise>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<TodayStep>,
}

/// One exercise of a [`TodayChange`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TodayExercise {
    /// The [`Exercise`] it is; none for one added today.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u32>,
    /// For one added today, or put in the place of another.
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub exercise: String,
    #[serde(default)]
    pub measure: Measure,
    /// How many sets in all, those done already among them.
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

impl TodayExercise {
    fn amount(&self) -> Amount {
        Amount {
            reps: self.reps.map(|r| r.clamp(1, 1000)),
            weight_kg: could_be(self.weight_kg, MAX_KG),
            seconds: self.seconds.map(|s| s.clamp(1, MAX_STEP_SECONDS)),
            metres: could_be(self.metres, MAX_METRES),
        }
    }
}

/// One step of a [`TodayChange`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TodayStep {
    /// The step it is; none for one added today.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u32>,
    #[serde(default)]
    pub what: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub how: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rest: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<StepAsk>,
}

impl Sitting {
    /// Change what is left, for this once. Whether anything changed: a list
    /// that would leave nothing at all is not a change but a mistake.
    pub fn change(&mut self, change: &TodayChange, at: Timestamp) -> bool {
        let before = (self.steps.clone(), self.exercises.clone());
        if self.exercises.is_empty() {
            self.change_steps(&change.steps);
        } else {
            self.change_exercises(&change.exercises);
        }
        // Nothing may be all that was left.
        if self.steps.is_empty() || self.steps.len() > MAX_STEPS {
            (self.steps, self.exercises) = before;
            return false;
        }
        if (&self.steps, &self.exercises) == (&before.0, &before.1) {
            return false;
        }
        let ids: Vec<u32> = self.exercises.iter().map(|e| e.id).collect();
        for id in ids {
            self.note_eased(Some(id));
        }
        // Still on the same step, with the same clock, when there is one.
        let here = self.current.and_then(|id| self.steps.iter().position(|s| s.id == id));
        let stays = here.is_some_and(|i| {
            self.steps[i].waiting()
                && (!self.steps[i].is_rest()
                    || self.steps.get(i + 1).is_some_and(|next| next.waiting()))
        });
        if !stays {
            self.pick_up(at);
        } else if let Some(i) = here {
            let now = &self.steps[i];
            let was = before.0.iter().find(|s| s.id == now.id).and_then(|s| s.seconds);
            // The minutes added to a clock are the clock's, and stay on it.
            if was != now.seconds {
                self.retime(now.kind, now.seconds, at);
            }
        }
        true
    }

    /// The current step made shorter or longer, given a time or relieved of it.
    fn retime(&mut self, kind: StepKind, seconds: Option<u32>, at: Timestamp) {
        match (seconds, self.clock) {
            (Some(seconds), Some(clock)) => self.start_clock(seconds, clock.started_at),
            // A set held for a time waits to be told.
            (Some(seconds), None) if kind != StepKind::Set => self.start_clock(seconds, at),
            (Some(_), None) => {}
            (None, _) => self.clock = None,
        }
    }

    fn next_id(&self) -> u32 {
        self.steps.iter().map(|s| s.id).max().unwrap_or(0) + 1
    }

    fn change_steps(&mut self, wanted: &[TodayStep]) {
        let mut next_id = self.next_id();
        let old = std::mem::take(&mut self.steps);
        let (mut left, mut steps): (Vec<Step>, Vec<Step>) =
            old.into_iter().partition(|s| s.waiting());
        for want in wanted {
            let what = cut(&want.what, MAX_WHAT_CHARS);
            if what.is_empty() {
                continue;
            }
            let seconds = want.seconds.filter(|s| *s > 0).map(|s| s.min(MAX_STEP_SECONDS));
            let held = want.id.and_then(|id| left.iter().position(|s| s.id == id));
            let step = match held {
                Some(place) => {
                    let mut step = left.remove(place);
                    step.what = what;
                    step.how = cut(&want.how, MAX_HOW_CHARS);
                    // A rest without a time would never end.
                    step.seconds = if step.is_rest() { seconds.or(step.seconds) } else { seconds };
                    step
                }
                // Done, or taken away, since the list was opened.
                None if want.id.is_some() => continue,
                None => {
                    let id = next_id;
                    next_id += 1;
                    Step {
                        id,
                        kind: match (&want.ask, want.rest && seconds.is_some()) {
                            (_, true) => StepKind::Rest,
                            (Some(_), _) => StepKind::Ask,
                            (None, _) => StepKind::Do,
                        },
                        what,
                        how: cut(&want.how, MAX_HOW_CHARS),
                        n: 1,
                        of: 1,
                        seconds,
                        ask: if want.rest { None } else { want.ask.clone() },
                        ..Step::default()
                    }
                }
            };
            steps.push(step);
        }
        self.steps = steps;
    }

    fn change_exercises(&mut self, wanted: &[TodayExercise]) {
        let mut next_id = self.next_id();
        let mut next_exercise = self.exercises.iter().map(|e| e.id).max().unwrap_or(0) + 1;
        let old_steps = std::mem::take(&mut self.steps);
        let mut old = std::mem::take(&mut self.exercises);
        let steps_of = |id: u32| -> Vec<Step> {
            old_steps.iter().filter(|s| s.exercise == Some(id)).cloned().collect()
        };

        let listed: Vec<u32> = wanted.iter().filter_map(|w| w.id).collect();
        // What is not in the list keeps the sets it has done, ahead of the rest.
        let mut exercises: Vec<Exercise> = Vec::new();
        let mut steps: Vec<Step> = Vec::new();
        for exercise in old.iter().filter(|e| !listed.contains(&e.id)) {
            let kept = keep_done(steps_of(exercise.id));
            if !kept.is_empty() {
                exercises.push(exercise.clone());
                steps.extend(kept);
            }
        }

        for want in wanted {
            let amount = want.amount();
            let sets = want.sets.min(MAX_SETS);
            let (exercise, have) = match want.id {
                Some(id) => {
                    let Some(place) = old.iter().position(|e| e.id == id) else { continue };
                    (old.remove(place), steps_of(id))
                }
                None => {
                    let name = cut(&want.name, MAX_WHAT_CHARS);
                    if name.is_empty() || sets == 0 {
                        continue;
                    }
                    let id = next_exercise;
                    next_exercise += 1;
                    let rest = exercises.last().or(old.first()).map_or(90, |e| e.rest_seconds);
                    let exercise = Exercise {
                        id,
                        name,
                        exercise: want.exercise.clone(),
                        measure: want.measure,
                        planned: PlannedSets { sets, ..PlannedSets::of(amount) },
                        rest_seconds: rest,
                        eased: false,
                        why: None,
                    };
                    (exercise, Vec::new())
                }
            };
            let resized = resize(&exercise, have, sets, amount, &mut next_id);
            if resized.is_empty() {
                continue;
            }
            exercises.push(exercise);
            steps.extend(resized);
        }
        self.exercises = exercises;
        self.steps = steps;
    }
}

/// The sets already done or skipped, with the rests between them.
fn keep_done(steps: Vec<Step>) -> Vec<Step> {
    steps.into_iter().filter(|s| !s.waiting()).collect()
}

/// An exercise's sets and rests, made `sets` long and asking `amount` of every
/// set still to come. A set keeps its number, so whatever was current still is.
pub(super) fn resize(
    exercise: &Exercise,
    have: Vec<Step>,
    sets: u32,
    amount: Amount,
    next_id: &mut u32,
) -> Vec<Step> {
    let finished = have.iter().filter(|s| s.kind == StepKind::Set && !s.waiting()).count() as u32;
    let sets = sets.max(finished);
    let mut out: Vec<Step> = Vec::new();
    let mut rests: Vec<Step> = Vec::new();
    let mut count = 0;
    let mut fresh = |kind: StepKind| {
        let id = *next_id;
        *next_id += 1;
        Step { id, kind, exercise: Some(exercise.id), n: 1, of: 1, ..Step::default() }
    };
    // How many of the sets still to come are kept; every one done is.
    let mut to_come = sets - finished;
    for step in have {
        if step.is_rest() {
            rests.push(step);
            continue;
        }
        if step.waiting() {
            if to_come == 0 {
                rests.clear();
                continue;
            }
            to_come -= 1;
        }
        // The rest goes with the set it is before.
        out.append(&mut rests);
        out.push(step);
        count += 1;
    }
    rests.clear();
    while count < sets {
        if count > 0 && exercise.rest_seconds > 0 {
            out.push(Step {
                what: "Rest".to_string(),
                seconds: Some(exercise.rest_seconds),
                ..fresh(StepKind::Rest)
            });
        }
        out.push(Step { what: exercise.name.clone(), ..fresh(StepKind::Set) });
        count += 1;
    }
    let mut n = 0;
    for step in out.iter_mut().filter(|s| s.kind == StepKind::Set) {
        n += 1;
        step.n = n;
        step.of = sets;
        if step.waiting() {
            step.amount = Some(amount);
            step.seconds = amount.seconds;
        }
    }
    out
}
