//! Changing what is left of a sitting, for this once: a lighter bar, fewer
//! sets, another exercise, a wind-down cut short. What is saved stays as it
//! is, and what is done stays done.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::act::{MAX_KG, MAX_METRES, could_be};
use super::warmup::WARMUP_REST_SECONDS;
use super::{
    Amount, Exercise, MAX_HOW_CHARS, MAX_STEP_SECONDS, MAX_STEPS, MAX_WARMUP_SETS, MAX_WHAT_CHARS,
    PlannedSets, Ramp, STRETCH_SECONDS, Sitting, Step, StepAsk, StepKind, cut,
};
use crate::health::training::{ExerciseInfo, Measure};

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
    /// Whether the plates at hand are in pounds, when that is what changed:
    /// the warm-up sets to come are rounded to them. Goes with the whole list
    /// of exercises, like any other change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pounds: Option<bool>,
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
    /// Whether one added today is a stretch, and one done a side at a time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stretch: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sides: bool,
    /// How many sets in all, those done already among them and its warm-up
    /// left out.
    #[serde(default)]
    pub sets: u32,
    /// How many warm-up sets in all. None leaves them to follow the weight,
    /// and one added today without any: by then the person is warm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warmup_sets: Option<u32>,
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
    /// One added today, held when it is a stretch: for a time, and once for
    /// each side where it has two. `info` is it in the library, where it is.
    pub fn stretched(mut self, info: Option<&ExerciseInfo>) -> Self {
        let called = || self.name.to_lowercase().contains("stretch");
        if self.reps.is_some_and(|n| n > 1) || !info.map_or_else(called, ExerciseInfo::is_stretch) {
            return self;
        }
        self.stretch = true;
        self.sides = info.is_some_and(|i| i.sides);
        self.measure = Measure::Time;
        (self.reps, self.weight_kg) = (None, None);
        self.seconds = self.seconds.or(Some(STRETCH_SECONDS));
        if self.sides {
            self.sets = self.sets.max(2);
        }
        self
    }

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
    /// Its exercises as a [`TodayChange`] that changes none of them says them.
    pub fn exercises_today(&self) -> Vec<TodayExercise> {
        let as_it_is = |e: &Exercise| {
            let mine =
                || self.steps.iter().filter(|s| s.exercise == Some(e.id) && s.is_working_set());
            let next = mine().find(|s| s.waiting()).and_then(|s| s.amount);
            let amount = next.unwrap_or(e.planned.amount());
            TodayExercise {
                id: Some(e.id),
                name: e.name.clone(),
                exercise: e.exercise.clone(),
                measure: e.measure,
                sets: mine().count() as u32,
                reps: amount.reps,
                weight_kg: amount.weight_kg,
                seconds: amount.seconds,
                metres: amount.metres,
                ..TodayExercise::default()
            }
        };
        self.exercises.iter().map(as_it_is).collect()
    }

    /// Change what is left, for this once. Whether anything changed: a list
    /// that would leave nothing at all is not a change but a mistake.
    pub fn change(&mut self, change: &TodayChange, at: Timestamp) -> bool {
        let before = (self.steps.clone(), self.exercises.clone());
        if self.exercises.is_empty() {
            self.change_steps(&change.steps);
        } else {
            self.change_exercises(&change.exercises, change.pounds);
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
        // A warm-up asked for on the way to the first set comes before it.
        let first = here
            .map(|i| &self.steps[i])
            .filter(|now| now.is_working_set())
            .and_then(|now| {
                self.steps.iter().find(|s| s.warmup && s.waiting() && s.exercise == now.exercise)
            })
            .map(|s| s.id);
        if !stays {
            self.pick_up(at);
        } else if let Some(first) = first {
            self.enter(first, at);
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

    fn change_exercises(&mut self, wanted: &[TodayExercise], pounds: Option<bool>) {
        let mut next_id = self.next_id();
        let mut next_exercise = self.exercises.iter().map(|e| e.id).max().unwrap_or(0) + 1;
        let old_steps = std::mem::take(&mut self.steps);
        let mut old = std::mem::take(&mut self.exercises);
        if let Some(pounds) = pounds {
            old.iter_mut().filter_map(|e| e.ramp.as_mut()).for_each(|r| r.pounds = pounds);
        }
        // One added today is warmed up for on the same plates as the rest.
        let pounds =
            pounds.unwrap_or_else(|| old.iter().find_map(|e| e.ramp).is_some_and(|r| r.pounds));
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
                    let mut exercise = old.remove(place);
                    if let (Some(sets), Some(ramp)) = (want.warmup_sets, exercise.ramp.as_mut()) {
                        ramp.sets = Some(sets.min(MAX_WARMUP_SETS));
                    }
                    (exercise, steps_of(id))
                }
                None => {
                    let name = cut(&want.name, MAX_WHAT_CHARS);
                    if name.is_empty() || sets == 0 {
                        continue;
                    }
                    let id = next_exercise;
                    next_exercise += 1;
                    // As the lift before it is rested from. Nobody rests from a
                    // stretch.
                    let lift = exercises.iter().rev().chain(&old).find(|e| !e.stretch);
                    let rest = if want.stretch { 0 } else { lift.map_or(90, |e| e.rest_seconds) };
                    let exercise = Exercise {
                        id,
                        name,
                        exercise: want.exercise.clone(),
                        measure: want.measure,
                        planned: PlannedSets { sets, ..PlannedSets::of(amount) },
                        rest_seconds: rest,
                        ramp: (want.measure == Measure::WeightReps).then(|| Ramp {
                            sets: Some(want.warmup_sets.unwrap_or(0).min(MAX_WARMUP_SETS)),
                            pounds,
                            ..Ramp::default()
                        }),
                        stretch: want.stretch,
                        sides: want.sides,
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
        self.steps = with_the_rest(&old_steps, steps);
    }
}

/// An exercise's steps, and those of `old` that are no exercise's: ten minutes
/// on the bike, a foam roll. Each stays after the exercise it came after, or
/// after the nearest one before that when it is gone.
fn with_the_rest(old: &[Step], mut steps: Vec<Step>) -> Vec<Step> {
    let there: Vec<u32> = steps.iter().filter_map(|s| s.exercise).collect();
    let mut follows = None;
    let mut others: Vec<(Option<u32>, &Step)> = Vec::new();
    for step in old {
        match step.exercise {
            None => others.push((follows, step)),
            Some(id) if there.contains(&id) => follows = Some(id),
            Some(_) => {}
        }
    }
    // The last first, so that two in one place keep their order.
    for (exercise, step) in others.into_iter().rev() {
        let last = exercise.and_then(|id| steps.iter().rposition(|s| s.exercise == Some(id)));
        steps.insert(last.map_or(0, |i| i + 1), step.clone());
    }
    steps
}

/// The sets already done or skipped, with the rests between them.
fn keep_done(steps: Vec<Step>) -> Vec<Step> {
    steps.into_iter().filter(|s| !s.waiting()).collect()
}

/// An exercise's sets and rests, made `sets` long and asking `amount` of every
/// set still to come, with the warm-up that asks for before them. A set keeps
/// its number, so whatever was current still is.
pub(super) fn resize(
    exercise: &Exercise,
    have: Vec<Step>,
    sets: u32,
    amount: Amount,
    next_id: &mut u32,
) -> Vec<Step> {
    let (warm, have): (Vec<Step>, Vec<Step>) = have.into_iter().partition(|s| s.warmup);
    let finished = have.iter().filter(|s| s.kind == StepKind::Set && !s.waiting()).count() as u32;
    let sets = sets.max(finished);
    // With a set done there is nothing left to warm up for, nor with none to do.
    let ramp = exercise.ramp.filter(|_| finished == 0 && sets > 0);
    let mut wanted = ramp.map(|r| r.warm_ups(&amount)).unwrap_or_default();
    // Gone through already: a heavier bar brings none back by itself.
    let through = warm.iter().filter(|s| !s.is_rest()).count();
    if through > 0
        && ramp.is_some_and(|r| r.sets.is_none())
        && !warm.iter().any(|s| s.waiting() && !s.is_rest())
    {
        wanted.truncate(through);
    }
    let warm = resize_warm_up(exercise, warm, &wanted, next_id);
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
        if exercise.sides && sets > 1 {
            step.how = if n % 2 == 1 { "Left side" } else { "Right side" }.to_string();
        } else {
            step.how.clear();
        }
        if step.waiting() {
            step.amount = Some(amount);
            step.seconds = amount.seconds;
        }
    }
    warm.into_iter().chain(out).collect()
}

/// An exercise's warm-up sets made into `wanted`, each with the rest after it.
/// What is done or skipped stays.
fn resize_warm_up(
    exercise: &Exercise,
    have: Vec<Step>,
    wanted: &[Amount],
    next_id: &mut u32,
) -> Vec<Step> {
    let mut out: Vec<Step> = Vec::new();
    let mut count = 0;
    let mut kept = false;
    for step in have {
        // The rest goes with the set it is after.
        if !step.is_rest() {
            kept = !step.waiting() || count < wanted.len();
            count += usize::from(kept);
        }
        if kept {
            out.push(step);
        }
    }
    let mut fresh = |kind: StepKind, what: &str| {
        let id = *next_id;
        *next_id += 1;
        Step {
            id,
            kind,
            what: what.to_string(),
            exercise: Some(exercise.id),
            warmup: true,
            n: 1,
            of: 1,
            ..Step::default()
        }
    };
    let rest = exercise.rest_seconds.min(WARMUP_REST_SECONDS);
    while count < wanted.len() {
        out.push(fresh(StepKind::Set, &exercise.name));
        if rest > 0 {
            out.push(Step { seconds: Some(rest), ..fresh(StepKind::Rest, "Rest") });
        }
        count += 1;
    }
    for (i, step) in out.iter_mut().filter(|s| s.kind == StepKind::Set).enumerate() {
        step.n = i as u32 + 1;
        step.of = count as u32;
        if step.waiting() {
            step.amount = wanted.get(i).copied();
        }
    }
    out
}
