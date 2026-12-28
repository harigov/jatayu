//! Warm-up sets: a few light ones on the way to the weight of the day.
//!
//! They are worked out from that weight and never the other way round: what is
//! lifted in one says nothing about the sets after it, about next time, or
//! about whether the session was done.

use serde::{Deserialize, Serialize};

use super::Amount;

/// The most warm-up sets of one exercise.
pub const MAX_WARMUP_SETS: u32 = 6;
/// The longest rest after one, in seconds. A light set takes little out of
/// anybody.
pub(super) const WARMUP_REST_SECONDS: u32 = 60;

const POUND: f64 = 0.453_592_37;
const KG_BAR: f64 = 20.0;
/// Two weights closer than this are the same one.
const SAME_KG: f64 = 0.3;

/// How an exercise is worked up to its weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Ramp {
    /// How many sets, when somebody said. None is as many as the weight asks
    /// for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sets: Option<u32>,
    /// On a bar, which is as light as it gets.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bar: bool,
    /// Lifted from the floor, where a bar with nothing on it lies too low.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub floor: bool,
    /// Rounded to plates in pounds, not kilograms.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pounds: bool,
}

impl Ramp {
    /// The usual one for an exercise: as many sets as the weight asks for with
    /// a bar in the hands, none for anything else. A curl needs none either.
    pub fn usual(
        exercise: &str,
        name: &str,
        equipment: &str,
        mechanic: &str,
        pounds: bool,
    ) -> Self {
        let bar = equipment == "barbell";
        let says = |word: &str| {
            [exercise, name].iter().any(|text| {
                text.split(|c: char| !c.is_alphanumeric()).any(|w| w.eq_ignore_ascii_case(word))
            })
        };
        Self {
            sets: (!bar || mechanic == "isolation").then_some(0),
            bar,
            floor: bar && ["deadlift", "row", "clean", "snatch"].iter().any(|w| says(w)),
            pounds,
        }
    }

    fn bar_kg(&self) -> f64 {
        if self.pounds { 45.0 * POUND } else { KG_BAR }
    }

    /// The nearest weight that can be put together.
    fn rounded(&self, kg: f64) -> f64 {
        let step = if self.pounds { 5.0 * POUND } else { 2.5 };
        (kg / step).round() * step
    }

    /// How many sets it takes to get to `weight`, when nobody said.
    fn count(&self, weight: f64) -> u32 {
        if !self.bar {
            return 0;
        }
        // The same bar whichever plates are at hand, so that switching them only
        // rounds what there is.
        let bars = weight / KG_BAR;
        let sets: u32 = match bars {
            _ if bars <= 1.15 => 0,
            _ if bars < 1.5 => 1,
            _ if bars < 2.5 => 2,
            _ if bars < 4.0 => 3,
            _ => 4,
        };
        if self.floor { sets.saturating_sub(1) } else { sets }
    }

    /// The warm-up sets before sets of `working`, lightest first.
    pub fn warm_ups(&self, working: &Amount) -> Vec<Amount> {
        let set = |reps: u32, weight_kg: Option<f64>| Amount {
            reps: Some(reps),
            weight_kg,
            ..Amount::default()
        };
        let Some(weight) = working.weight_kg.filter(|w| *w > 0.0) else {
            // Nothing to work up to, so it is only an easy set.
            let sets = self.sets.unwrap_or(0).min(MAX_WARMUP_SETS);
            return (0..sets).map(|_| set(5, working.weight_kg)).collect();
        };
        let sets = self.sets.map_or_else(|| self.count(weight), |n| n.min(MAX_WARMUP_SETS));
        if sets == 0 {
            return Vec::new();
        }
        let low = match (self.bar, self.floor) {
            (true, false) => self.bar_kg(),
            (true, true) => (weight * 0.5).max(self.bar_kg() * 1.5),
            (false, _) => weight * 0.5,
        };
        let top = (weight * 0.8).max(low);
        let mut weights: Vec<f64> = Vec::new();
        for i in 0..sets {
            let kg = if sets == 1 {
                (weight * 0.6).max(low)
            } else {
                low + (top - low) * f64::from(i) / f64::from(sets - 1)
            };
            let kg = self.rounded(kg);
            let heavier = weights.last().is_none_or(|last| kg > last + SAME_KG);
            if kg > 0.0 && heavier && kg < weight - SAME_KG {
                weights.push(kg);
            }
        }
        // Asked for by number, the ones there is no weight between for are
        // more of the lightest.
        if self.sets.is_some() {
            let lightest = weights.first().copied().unwrap_or_else(|| {
                let kg = self.rounded(low);
                if kg > 0.0 { kg.min(weight) } else { weight }
            });
            while weights.len() < sets as usize {
                weights.insert(0, lightest);
            }
        }
        weights
            .iter()
            .map(|kg| {
                let part = kg / weight;
                let reps = if *kg <= weights[0] || part <= 0.51 {
                    5
                } else if part <= 0.71 {
                    3
                } else {
                    2
                };
                set(reps, Some(*kg))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(ramp: Ramp, kg: f64) -> Vec<(f64, u32)> {
        ramp.warm_ups(&Amount { reps: Some(5), weight_kg: Some(kg), ..Amount::default() })
            .iter()
            .map(|a| (a.weight_kg.unwrap(), a.reps.unwrap()))
            .collect()
    }

    /// The same, read in pounds.
    fn pounds(which: Ramp, lb: f64) -> Vec<(f64, u32)> {
        ramp(which, lb * POUND).iter().map(|(kg, reps)| ((kg / POUND).round(), *reps)).collect()
    }

    const BAR: Ramp = Ramp { sets: None, bar: true, floor: false, pounds: false };
    const FLOOR: Ramp = Ramp { floor: true, ..BAR };
    const LB: Ramp = Ramp { pounds: true, ..BAR };

    #[test]
    fn a_bar_is_worked_up_to_in_even_steps() {
        assert_eq!(ramp(BAR, 60.0), [(20.0, 5), (35.0, 3), (47.5, 2)]);
        assert_eq!(ramp(BAR, 100.0), [(20.0, 5), (40.0, 5), (60.0, 3), (80.0, 2)]);
        assert_eq!(ramp(BAR, 40.0), [(20.0, 5), (32.5, 2)]);
        assert_eq!(ramp(BAR, 25.0), [(20.0, 5)]);
        assert_eq!(pounds(LB, 135.0), [(45.0, 5), (75.0, 3), (110.0, 2)]);
        assert_eq!(pounds(LB, 225.0), [(45.0, 5), (90.0, 5), (135.0, 3), (180.0, 2)]);
    }

    #[test]
    fn an_empty_bar_needs_no_warm_up() {
        assert!(ramp(BAR, 20.0).is_empty());
        assert!(ramp(BAR, 22.5).is_empty());
        assert!(pounds(LB, 45.0).is_empty());
    }

    #[test]
    fn a_lift_from_the_floor_starts_with_plates_on() {
        assert_eq!(ramp(FLOOR, 100.0), [(50.0, 5), (65.0, 3), (80.0, 2)]);
        assert_eq!(ramp(FLOOR, 40.0), [(30.0, 5)]);
        assert!(ramp(FLOOR, 30.0).is_empty());
    }

    #[test]
    fn as_many_as_were_asked_for_are_given() {
        let asked = |n| Ramp { sets: Some(n), ..BAR };
        assert!(ramp(asked(0), 100.0).is_empty());
        assert_eq!(ramp(asked(1), 100.0), [(60.0, 5)]);
        assert_eq!(ramp(asked(2), 100.0), [(20.0, 5), (80.0, 2)]);
        // There is nothing between a bar and a bar with a little on it.
        assert_eq!(ramp(asked(3), 25.0), [(20.0, 5), (20.0, 5), (20.0, 5)]);
        assert_eq!(ramp(asked(1), 20.0), [(20.0, 5)]);
        assert_eq!(ramp(asked(40), 100.0).len(), MAX_WARMUP_SETS as usize);
        // A dumbbell, and something with no weight planned at all.
        let held = Ramp { sets: Some(2), ..Ramp::default() };
        assert_eq!(ramp(held, 20.0), [(10.0, 5), (15.0, 2)]);
        assert_eq!(ramp(held, 1.0), [(1.0, 5), (1.0, 5)]);
        let blank = held.warm_ups(&Amount { reps: Some(8), ..Amount::default() });
        assert_eq!(blank.len(), 2);
        assert_eq!((blank[0].reps, blank[0].weight_kg), (Some(5), None));
    }

    #[test]
    fn the_usual_ramp_is_for_a_heavy_bar() {
        let usual = |id: &str, name: &str, equipment: &str, mechanic: &str| {
            Ramp::usual(id, name, equipment, mechanic, false)
        };
        let squat = usual("Barbell_Squat", "Squat", "barbell", "compound");
        assert_eq!((squat.sets, squat.bar, squat.floor), (None, true, false));
        assert!(usual("Bent_Over_Barbell_Row", "Row", "barbell", "compound").floor);
        assert!(usual("", "Sumo deadlift", "barbell", "").floor);
        // "Narrow" and "throw" have a row in them and are not one.
        assert!(!usual("", "Narrow stance squat", "barbell", "compound").floor);
        assert_eq!(usual("Barbell_Curl", "Curl", "barbell", "isolation").sets, Some(0));
        assert_eq!(usual("Dumbbell_Row", "Row", "dumbbell", "compound").sets, Some(0));
    }
}
