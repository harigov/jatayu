//! What can be pressed during a sitting, and what each press does.
//!
//! No press is refused: one that makes no sense any more (a set already done
//! on the watch, a step taken away on the computer) changes nothing. A phone
//! sends what was pressed while it had no signal all at once, and one of those
//! must not hold up the rest.

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use super::{
    Amount, Did, IDLE_HOURS, MAX_OPS, MAX_STEP_SECONDS, Outcome, STRETCH_LEAD_SECONDS, Sitting,
    Step, StepClock, StepKind, StepState, TodayChange,
};
use crate::id::SittingId;

/// The longest answer to a step, or word on how a session went, in characters.
const MAX_TEXT_CHARS: usize = 2000;

/// Something pressed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Act {
    /// The step is done, as it asked unless `did` says otherwise. For a rest:
    /// enough of it.
    Done {
        step: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        did: Option<Did>,
    },
    Skip {
        step: u32,
    },
    /// Take back the last step done or skipped, and be on it again.
    Undo,
    /// Correct what was done at a step already done.
    Fix {
        step: u32,
        did: Did,
    },
    /// Start the clock of a set held for a time.
    Clock {
        step: u32,
    },
    /// Do this one now. What was left is come back to at the end.
    Jump {
        step: u32,
    },
    /// Give the clock more, or with a negative number less. `step` is whose
    /// clock was meant: pressed on a phone with no signal, it is not for the
    /// one running by the time it arrives.
    More {
        seconds: i32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        step: Option<u32>,
    },
    Pause,
    Resume,
    /// Change what is left, for this once.
    Change {
        change: TodayChange,
    },
    Finish {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        effort: Option<u8>,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        felt: String,
    },
    /// Throw it away. Nothing is logged.
    Drop,
}

/// An [`Act`], when it was pressed, and an id of its own so that sending it
/// twice does it once.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct StampedAct {
    pub op: String,
    pub at: Timestamp,
    /// Which sitting it was pressed on, where a list of them is kept apart
    /// from the sitting: the queue of a phone's lock screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sitting: Option<SittingId>,
    pub act: Act,
}

impl StampedAct {
    pub fn new(op: impl Into<String>, at: Timestamp, act: Act) -> Self {
        Self { op: op.into(), at, sitting: None, act }
    }
}

fn plus(at: Timestamp, seconds: i64) -> Timestamp {
    at.checked_add(SignedDuration::from_secs(seconds)).unwrap_or(at)
}

impl Sitting {
    /// Do what was pressed. Whether anything changed.
    ///
    /// A press is never earlier than the one before it: one from a phone that
    /// was offline, sent after the computer did something, counts as pressed
    /// just then.
    ///
    /// One pressed on a phone with no signal can arrive after the session was
    /// ended for being left alone, which it was not: that takes it up again.
    pub fn act(&mut self, stamped: &StampedAct) -> bool {
        if self.ops.contains(&stamped.op) {
            return false;
        }
        let at = stamped.at.max(self.last_at);
        if !self.is_open() {
            let quiet = at.as_second() - self.last_at.as_second();
            if self.outcome != Some(Outcome::Closed)
                || quiet >= IDLE_HOURS * 3600
                || matches!(stamped.act, Act::Drop)
            {
                return false;
            }
            let ended = self.clone();
            self.outcome = None;
            self.ended_at = None;
            self.pick_up(self.last_at);
            if self.act(stamped) {
                return true;
            }
            *self = ended;
            return false;
        }
        self.settle(at);
        let changed = self.apply(&stamped.act, at);
        self.ops.push(stamped.op.clone());
        let over = self.ops.len().saturating_sub(MAX_OPS);
        self.ops.drain(..over);
        if changed {
            self.last_at = at;
            self.updated_at = at;
            self.rev += 1;
        }
        changed
    }

    /// Move on past a rest whose time is up. The only thing that happens with
    /// nothing pressed. Whether anything changed.
    pub fn settle(&mut self, now: Timestamp) -> bool {
        let mut changed = false;
        // A rest is followed by a step, but a list written by hand could have
        // two in a row.
        while self.is_open()
            && self.paused_at.is_none()
            && let Some(clock) = self.clock
            && clock.ends_at <= now
            && let Some(rest) = self.current
            && self.step(rest).is_some_and(|s| s.is_rest())
        {
            self.end_step(rest, StepState::Done, clock.ends_at, None);
            self.advance(rest, clock.ends_at);
            changed = true;
        }
        changed
    }

    fn apply(&mut self, act: &Act, at: Timestamp) -> bool {
        if self.paused_at.is_none() || matches!(act, Act::Pause | Act::Resume | Act::Drop) {
            return self.press(act, at);
        }
        // Pressing something goes on from a pause, unless it did nothing.
        let held = (self.paused_at, self.paused_seconds, self.clock);
        self.resume(at);
        let changed = self.press(act, at);
        if !changed {
            (self.paused_at, self.paused_seconds, self.clock) = held;
        }
        changed
    }

    fn press(&mut self, act: &Act, at: Timestamp) -> bool {
        match act {
            Act::Done { step, did } => {
                let done = self.do_done(*step, did.as_ref(), at);
                // A clock is one step, and to be done with it is to stop it.
                if done && self.is_clock() && self.current.is_none() {
                    self.end(Outcome::Finished, at);
                }
                done
            }
            Act::Skip { step } => self.do_skip(*step, at),
            Act::Undo => self.do_undo(at),
            Act::Fix { step, did } => self.do_fix(*step, did),
            Act::Clock { step } => self.do_clock(*step, at),
            Act::Jump { step } => self.do_jump(*step, at),
            Act::More { seconds, step } => self.do_more(*seconds, *step, at),
            Act::Pause => {
                // With nothing left to do there is nothing to stop for.
                if self.paused_at.is_some() || self.current.is_none() {
                    return false;
                }
                self.paused_at = Some(at);
                true
            }
            Act::Resume => self.resume(at),
            Act::Change { change } => self.change(change, at),
            Act::Finish { effort, felt } => {
                self.effort = effort.map(|e| e.clamp(1, 10));
                self.felt = super::cut(felt, MAX_TEXT_CHARS);
                self.end(Outcome::Finished, at);
                true
            }
            Act::Drop => {
                self.end(Outcome::Dropped, at);
                true
            }
        }
    }

    /// End it, as `outcome`, at `at`. With everything done it was over when
    /// the last of it was, however long after that Finish was pressed.
    pub fn end(&mut self, outcome: Outcome, at: Timestamp) {
        self.resume(at);
        let over = self.over_at(at);
        // What was done stands; a rest under way was not.
        self.clock = None;
        self.current = None;
        self.outcome = Some(outcome);
        self.ended_at = Some(over.max(self.started_at));
        self.updated_at = at;
    }

    fn resume(&mut self, at: Timestamp) -> bool {
        let Some(paused) = self.paused_at.take() else { return false };
        let away = (at.as_second() - paused.as_second()).max(0);
        self.paused_seconds =
            self.paused_seconds.saturating_add(u32::try_from(away).unwrap_or(u32::MAX));
        if let Some(clock) = self.clock.as_mut() {
            clock.started_at = plus(clock.started_at, away);
            clock.ends_at = plus(clock.ends_at, away);
        }
        true
    }

    fn do_done(&mut self, id: u32, did: Option<&Did>, at: Timestamp) -> bool {
        let Some(step) = self.step(id).cloned() else { return false };
        if step.state == StepState::Done {
            return false;
        }
        if step.is_rest() {
            if self.current != Some(id) {
                return false;
            }
            self.end_step(id, StepState::Done, at, None);
            self.advance(id, at);
            return true;
        }
        let mut done = clean(did.cloned().unwrap_or_default());
        if step.kind == StepKind::Set {
            let asked = step.amount.unwrap_or_default();
            // Let go of early, a hold is as long as it was held. Done before
            // a stretch's clock counts, it is as good as done without one.
            let held = match self.clock {
                Some(clock) if self.current == Some(id) && clock.started_at < at => {
                    let held = (at.as_second() - clock.started_at.as_second()).max(0);
                    Some(u32::try_from(held).unwrap_or(0).min(clock.seconds))
                }
                _ => None,
            };
            done.reps = done.reps.or(asked.reps);
            done.weight_kg = done.weight_kg.or(asked.weight_kg);
            done.seconds = done.seconds.or(held).or(asked.seconds);
            done.metres = done.metres.or(asked.metres);
        }
        let weight = done.weight_kg;
        // Done from somewhere else while the rest before it still ran.
        let resting = self.current.filter(|now| {
            *now != id
                && self.step(*now).is_some_and(|s| s.is_rest())
                && self.after(*now).is_some_and(|next| self.steps[next].id == id)
        });
        if let Some(rest) = resting {
            self.end_step(rest, StepState::Done, at, None);
        }
        // Not where the session is: one ticked off out of turn, or a press
        // that arrived late. It is done, and the session stays where it is.
        let here = resting.is_some() || self.current.is_none_or(|now| now == id);
        let did = (step.kind != StepKind::Do && done != Did::default()).then_some(done);
        self.end_step(id, StepState::Done, at, did);
        self.order.push(id);
        // Past the warm-up, whatever of it was left out: these sets are under
        // way, or the last of them was ticked off from the warm-up.
        let warming = self.warming_up(step.exercise);
        let over = warming && step.is_working_set() && !self.sets_left(step.exercise);
        if step.is_working_set() && (!warming || over) {
            self.skip_warm_ups(step.exercise, at);
        }
        // The bar has another weight on it now, so the sets to come do too. On
        // the way up it says nothing about them.
        if here
            && step.is_working_set()
            && let Some(weight) = weight
            && step.amount.and_then(|a| a.weight_kg) != Some(weight)
        {
            for set in self.sets_to_come(step.exercise) {
                set.weight_kg = Some(weight);
            }
        }
        self.note_eased(step.exercise);
        if here || over {
            self.advance(id, at);
        }
        true
    }

    fn do_skip(&mut self, id: u32, at: Timestamp) -> bool {
        let Some(step) = self.step(id).cloned() else { return false };
        if !step.waiting() {
            return false;
        }
        if step.is_rest() {
            return self.current == Some(id) && self.do_done(id, None, at);
        }
        self.end_step(id, StepState::Skipped, at, None);
        self.order.push(id);
        // Nothing was done to rest from.
        if let Some(next) = self.after(id)
            && self.steps[next].is_rest()
            && self.steps[next].waiting()
        {
            let rest = self.steps[next].id;
            self.end_step(rest, StepState::Skipped, at, None);
        }
        if self.current == Some(id) || self.current.is_none() {
            self.advance(id, at);
        }
        true
    }

    fn do_undo(&mut self, at: Timestamp) -> bool {
        let id = loop {
            let Some(id) = self.order.pop() else { return false };
            if self.step(id).is_some_and(|s| !s.waiting()) {
                break id;
            }
        };
        let Some(place) = self.steps.iter().position(|s| s.id == id) else { return false };
        let lifted = self.steps[place].did.as_ref().and_then(|d| d.weight_kg);
        // The breaks after it, up to the next step, are to come again.
        for i in place..self.steps.len() {
            if i > place && !self.steps[i].is_rest() {
                break;
            }
            self.steps[i].state = StepState::Waiting;
            self.steps[i].at = None;
            self.steps[i].did = None;
        }
        let step = self.steps[place].clone();
        if step.warmup {
            self.bring_back_warm_ups(place);
        }
        if step.is_working_set() {
            // The sets that took their weight from this one have their own
            // again. One changed for today since keeps what it was changed to,
            // and this one is to come like the rest, so it is changed too.
            let asked = step.amount.and_then(|a| a.weight_kg);
            if lifted != asked {
                for set in self.sets_to_come(step.exercise) {
                    if set.weight_kg == lifted {
                        set.weight_kg = asked;
                    }
                }
            }
            let next = self.steps[place + 1..]
                .iter()
                .find(|s| s.exercise == step.exercise && s.is_working_set() && s.waiting())
                .and_then(|s| s.amount);
            if let Some(amount) = next {
                self.steps[place].amount = Some(amount);
                self.steps[place].seconds = amount.seconds;
            }
        }
        self.note_eased(step.exercise);
        self.enter(id, at);
        true
    }

    fn do_fix(&mut self, id: u32, did: &Did) -> bool {
        let fixed = clean(did.clone());
        let Some(step) = self.step_mut(id) else { return false };
        if step.state != StepState::Done || step.is_rest() {
            return false;
        }
        let mut now = step.did.clone().unwrap_or_default();
        now.reps = fixed.reps.or(now.reps);
        now.weight_kg = fixed.weight_kg.or(now.weight_kg);
        now.seconds = fixed.seconds.or(now.seconds);
        now.metres = fixed.metres.or(now.metres);
        now.value = fixed.value.or(now.value);
        if !fixed.text.is_empty() {
            now.text = fixed.text;
        }
        if step.did.as_ref() == Some(&now) {
            return false;
        }
        step.did = Some(now);
        let exercise = step.exercise;
        self.note_eased(exercise);
        true
    }

    fn do_clock(&mut self, id: u32, at: Timestamp) -> bool {
        if self.current != Some(id) {
            return false;
        }
        let Some(seconds) = self.step(id).and_then(|s| s.seconds) else { return false };
        self.start_clock(seconds, at);
        true
    }

    fn do_jump(&mut self, id: u32, at: Timestamp) -> bool {
        if self.current == Some(id) {
            return false;
        }
        let Some(step) = self.step(id) else { return false };
        if step.is_rest() || step.state == StepState::Done {
            return false;
        }
        if let Some(now) = self.current
            && self.step(now).is_some_and(|s| s.is_rest())
        {
            self.end_step(now, StepState::Skipped, at, None);
        }
        if let Some(step) = self.step_mut(id) {
            step.state = StepState::Waiting;
            step.at = None;
        }
        // Undo comes back to the warm-up this leaves out.
        let left_out = self.step(id).filter(|s| s.is_working_set()).and_then(|to| {
            let warm = |s: &&Step| s.warmup && !s.is_rest() && s.waiting();
            self.steps.iter().filter(warm).find(|s| s.exercise == to.exercise).map(|s| s.id)
        });
        self.order.extend(left_out);
        self.enter(id, at);
        true
    }

    fn do_more(&mut self, seconds: i32, step: Option<u32>, at: Timestamp) -> bool {
        if step.is_some() && step != self.current {
            return false;
        }
        let Some(clock) = self.clock.as_mut() else { return false };
        let from = if seconds > 0 { clock.ends_at.max(at) } else { clock.ends_at };
        let longest = plus(clock.started_at, i64::from(MAX_STEP_SECONDS));
        let ends = plus(from, i64::from(seconds)).min(longest).max(at);
        let whole = (ends.as_second() - clock.started_at.as_second()).max(1);
        clock.ends_at = ends;
        clock.seconds = u32::try_from(whole).unwrap_or(MAX_STEP_SECONDS).min(MAX_STEP_SECONDS);
        // Less of a rest than is left of it is the end of it.
        self.settle(at);
        true
    }

    // ---- moving along -------------------------------------------------------

    fn end_step(&mut self, id: u32, state: StepState, at: Timestamp, did: Option<Did>) {
        if let Some(step) = self.step_mut(id) {
            step.state = state;
            step.at = Some(at);
            step.did = did;
        }
    }

    /// The place after `id`, when there is one.
    fn after(&self, id: u32) -> Option<usize> {
        let place = self.steps.iter().position(|s| s.id == id)?;
        (place + 1 < self.steps.len()).then_some(place + 1)
    }

    /// Go on from `id`: to what is next after it, then to whatever was left
    /// behind, then to nothing.
    fn advance(&mut self, id: u32, at: Timestamp) {
        let start = self.after(id).unwrap_or(self.steps.len());
        for i in start..self.steps.len() {
            if !self.steps[i].waiting() {
                continue;
            }
            if !self.steps[i].is_rest() {
                return self.enter(self.steps[i].id, at);
            }
            // A rest is for what comes straight after it. With that already
            // done there is nothing to rest for.
            let next = self.steps.get(i + 1);
            if i == start && next.is_some_and(|s| s.waiting()) {
                return self.enter(self.steps[i].id, at);
            }
            let rest = self.steps[i].id;
            self.end_step(rest, StepState::Skipped, at, None);
        }
        self.pick_up(at);
    }

    /// Be on the first step still waiting. The breaks before it are over.
    pub(super) fn pick_up(&mut self, at: Timestamp) {
        match self.steps.iter().position(|s| s.waiting() && !s.is_rest()) {
            Some(place) => {
                for i in 0..place {
                    if self.steps[i].waiting() {
                        self.steps[i].state = StepState::Skipped;
                        self.steps[i].at = Some(at);
                    }
                }
                self.enter(self.steps[place].id, at);
            }
            None => {
                for step in self.steps.iter_mut().filter(|s| s.waiting()) {
                    step.state = StepState::Skipped;
                    step.at = Some(at);
                }
                self.current = None;
                self.clock = None;
            }
        }
    }

    /// Be on `id`. A rest's clock starts, and so does that of a step with a
    /// time; a set held for a time waits to be told, as getting into it takes
    /// a moment, and a stretch gives that moment itself. To be on a set that
    /// counts is to be done warming up for it.
    pub(super) fn enter(&mut self, id: u32, at: Timestamp) {
        self.current = Some(id);
        self.clock = None;
        if let Some(step) = self.step(id)
            && step.is_working_set()
        {
            self.skip_warm_ups(step.exercise, at);
        }
        let Some(step) = self.step(id) else { return };
        let Some(seconds) = step.seconds else { return };
        if self.is_stretch(step) {
            self.start_clock(seconds, plus(at, i64::from(STRETCH_LEAD_SECONDS)));
        } else if step.kind != StepKind::Set {
            self.start_clock(seconds, at);
        }
    }

    pub(super) fn start_clock(&mut self, seconds: u32, at: Timestamp) {
        self.clock =
            Some(StepClock { started_at: at, ends_at: plus(at, i64::from(seconds)), seconds });
    }

    // ---- exercises ----------------------------------------------------------

    /// Whether the session is at a warm-up set of `exercise`, or the rest
    /// after one.
    fn warming_up(&self, exercise: Option<u32>) -> bool {
        self.current_step().is_some_and(|s| s.warmup && s.exercise == exercise)
    }

    /// Whether a set of `exercise` that counts is still to come.
    fn sets_left(&self, exercise: Option<u32>) -> bool {
        self.steps.iter().any(|s| s.exercise == exercise && s.is_working_set() && s.waiting())
    }

    /// Leave out what is still to come of an exercise's warm-up.
    fn skip_warm_ups(&mut self, exercise: Option<u32>, at: Timestamp) {
        for step in self.steps.iter_mut() {
            if step.warmup && step.waiting() && step.exercise == exercise {
                step.state = StepState::Skipped;
                step.at = Some(at);
            }
        }
    }

    /// The warm-up sets after the one at `place` that were left out with it are
    /// to come again. One skipped by itself has an Undo of its own.
    fn bring_back_warm_ups(&mut self, place: usize) {
        let exercise = self.steps[place].exercise;
        let mut back = false;
        for step in &mut self.steps[place + 1..] {
            if !step.warmup || step.exercise != exercise {
                continue;
            }
            if !step.is_rest() {
                back = step.state == StepState::Skipped && !self.order.contains(&step.id);
            }
            if back {
                step.state = StepState::Waiting;
                step.at = None;
            }
        }
    }

    /// What the sets of an exercise still to come ask for, its warm-up left
    /// out.
    fn sets_to_come(&mut self, exercise: Option<u32>) -> impl Iterator<Item = &mut Amount> {
        self.steps
            .iter_mut()
            .filter(move |s| exercise.is_some() && s.exercise == exercise && !s.warmup)
            .filter(|s| s.waiting())
            .filter_map(|s| s.amount.as_mut())
    }

    /// Whether the exercise is lighter, shorter or fewer than planned because
    /// somebody chose so. Fewer reps than asked for is not that: it is a miss.
    pub(super) fn note_eased(&mut self, exercise: Option<u32>) {
        let Some(id) = exercise else { return };
        let sets: Vec<_> = self
            .steps
            .iter()
            .filter(|s| s.exercise == Some(id) && s.is_working_set())
            .cloned()
            .collect();
        let Some(exercise) = self.exercises.iter_mut().find(|e| e.id == id) else { return };
        let planned = exercise.planned;
        let less = |now: Option<f64>, then: Option<f64>| matches!((now, then), (Some(now), Some(then)) if now < then - 0.01);
        let count = |n: Option<u32>| n.map(f64::from);
        exercise.eased = (sets.len() as u32) < planned.sets
            || sets.iter().any(|s| {
                let asked = s.amount.unwrap_or_default();
                let lifted = s.did.as_ref().and_then(|d| d.weight_kg).or(asked.weight_kg);
                less(lifted, planned.weight_kg)
                    || less(count(asked.reps), count(planned.reps))
                    || less(count(asked.seconds), count(planned.seconds))
                    || less(asked.metres, planned.metres)
            });
    }
}

/// A weight in kilograms or a distance in metres, when it is one that could be.
pub(super) fn could_be(n: Option<f64>, max: f64) -> Option<f64> {
    n.filter(|v| v.is_finite() && *v >= 0.0 && *v <= max)
}

pub(super) const MAX_KG: f64 = 2000.0;
pub(super) const MAX_METRES: f64 = 1_000_000.0;

/// What was said was done, held to numbers that could be.
fn clean(did: Did) -> Did {
    Did {
        reps: did.reps.map(|r| r.min(1000)),
        weight_kg: could_be(did.weight_kg, MAX_KG),
        seconds: did.seconds.map(|s| s.min(MAX_STEP_SECONDS)),
        metres: could_be(did.metres, MAX_METRES),
        text: super::cut(&did.text, MAX_TEXT_CHARS),
        value: did.value.filter(|v| v.is_finite()),
    }
}
