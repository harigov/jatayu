//! What goes on the bar today, from how the same sets went last time.
//!
//! Read off the workouts themselves each time, so there is no second record of
//! a working weight to disagree with them. Three things are told apart:
//! made it (every rep at the weight planned), missed (tried it and came up
//! short), and eased (chose less, which says nothing about next time).

use serde::{Deserialize, Serialize};

use super::PlannedSets;
use crate::health::{ExerciseLog, SetKind, Workout};

/// How far apart two weights can be and still be the same one: a pound plate
/// written down in kilograms.
const SAME_KG: f64 = 0.3;
/// How many misses in a row at one weight are worth saying.
const STUCK: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum WhyKind {
    /// More than last time, as every rep was made.
    Up,
    /// The same again, as some were missed.
    Again,
    /// The same again, and it has been missed three times in a row.
    Stuck,
    /// Nothing was planned, so it is what was last lifted.
    LastTime,
}

/// Why today's weight is what it is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Why {
    pub kind: WhyKind,
    /// The weight last time.
    pub last_kg: f64,
    /// How many reps short it was, over all its sets.
    #[serde(default)]
    pub short: u32,
}

/// Today's weight, and why, when it is not simply the one planned.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NextWeight {
    pub weight_kg: Option<f64>,
    pub why: Option<Why>,
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= SAME_KG
}

/// Whether two exercises are the one: by id, or by name when either has none.
fn same_exercise(log: &ExerciseLog, exercise: &str, name: &str) -> bool {
    if log.exercise.is_empty() || exercise.is_empty() {
        log.name.trim().eq_ignore_ascii_case(name.trim())
    } else {
        log.exercise == exercise
    }
}

/// How many reps short of its plan a log came, over all its sets. `None` for
/// one with no plan to hold it to, or that was made lighter by choice.
fn short_of_plan(log: &ExerciseLog) -> Option<(f64, u32)> {
    let plan = log.plan.as_ref().filter(|p| !p.eased)?;
    let (weight, reps) = (plan.weight_kg?, plan.reps?);
    let mut made: Vec<u32> = log
        .sets
        .iter()
        .filter(|s| s.kind != SetKind::Warmup)
        .filter(|s| s.weight_kg.is_some_and(|w| w > weight - SAME_KG))
        .map(|s| s.reps.unwrap_or(0).min(reps))
        .collect();
    made.sort_unstable_by(|a, b| b.cmp(a));
    made.truncate(plan.sets as usize);
    let asked = plan.sets * reps;
    Some((weight, asked.saturating_sub(made.iter().sum())))
}

/// The weight for `planned`, given every workout so far (`workouts`, in any
/// order) and how much goes on after a day when it was all made (`step_kg`;
/// `None` never adds any).
///
/// Only the same sets and reps are compared: a light day of threes says nothing
/// about the fives. A planned weight that is not last time's was put there by
/// somebody -- a week with less in it, a new cycle -- and stands, except that
/// it never goes up over a miss.
pub fn next_weight(
    exercise: &str,
    name: &str,
    planned: &PlannedSets,
    step_kg: Option<f64>,
    workouts: &[Workout],
) -> NextWeight {
    let as_planned = NextWeight { weight_kg: planned.weight_kg, why: None };
    let mut newest: Vec<&Workout> = workouts.iter().filter(|w| !w.hidden).collect();
    newest.sort_by_key(|w| std::cmp::Reverse((w.start, w.id)));
    let Some(weight) = planned.weight_kg else {
        // Nothing planned: the last weight that was worked with, if it is an
        // exercise that takes one.
        let mut logs =
            newest.iter().flat_map(|w| &w.exercises).filter(|l| same_exercise(l, exercise, name));
        let last = logs.find_map(|l| {
            l.sets.iter().rev().filter(|s| s.kind != SetKind::Warmup).find_map(|s| s.weight_kg)
        });
        return NextWeight {
            weight_kg: last,
            why: last.map(|last_kg| Why { kind: WhyKind::LastTime, last_kg, short: 0 }),
        };
    };

    // Once a workout: a heavy five by five and a light one are told apart by
    // which was nearer to what is planned.
    let mut past = newest.iter().filter_map(|w| {
        w.exercises
            .iter()
            .filter(|l| same_exercise(l, exercise, name))
            .filter(|l| {
                l.plan.as_ref().is_some_and(|p| p.reps == planned.reps && p.sets == planned.sets)
            })
            .filter_map(short_of_plan)
            .min_by(|(a, _), (b, _)| (a - weight).abs().total_cmp(&(b - weight).abs()))
    });
    let Some((last, short)) = past.next() else { return as_planned };
    if short == 0 {
        return match step_kg.filter(|s| *s > 0.0) {
            Some(step) if same(weight, last) => NextWeight {
                weight_kg: Some(last + step),
                why: Some(Why { kind: WhyKind::Up, last_kg: last, short: 0 }),
            },
            _ => as_planned,
        };
    }
    if weight < last - SAME_KG {
        return as_planned;
    }
    let misses = 1 + past.take_while(|(w, short)| same(*w, last) && *short > 0).count() as u32;
    NextWeight {
        weight_kg: Some(last),
        why: Some(Why {
            kind: if misses >= STUCK { WhyKind::Stuck } else { WhyKind::Again },
            last_kg: last,
            short,
        }),
    }
}
