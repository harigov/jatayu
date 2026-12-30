//! When a card comes back: FSRS, in whole days.
//!
//! FSRS keeps two numbers about a memory. *Stability* is how many days it
//! takes for the chance of remembering to fall to nine in ten, and
//! *difficulty* is how hard the card is to make stick, from 1 to 10. From
//! those and the days since it was last asked it works out how likely the
//! card is to be remembered today, and what an answer does to both numbers.
//! A card is due when that chance reaches nine in ten, so its interval is its
//! stability.
//!
//! This is version 5 with its published default weights
//! (<https://github.com/open-spaced-repetition/fsrs4anki/wiki/The-Algorithm>).
//! The weights are not fitted to the person: that needs hundreds of answers
//! before it says more than the defaults do.
//!
//! Three grades rather than four. [`PracticeGrade::Missed`] is "again",
//! [`PracticeGrade::Partly`] "hard" and [`PracticeGrade::GotIt`] "good";
//! "easy" is one more thing to decide on every card and changes little.

use super::PracticeGrade;
use jiff::ToSpan;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

const W: [f64; 19] = [
    0.40255, 1.18385, 3.173, 15.69105, 7.1949, 0.5345, 1.4604, 0.0046, 1.54575, 0.1192, 1.01925,
    1.9395, 0.11, 0.29605, 2.2698, 0.2315, 2.9898, 0.51655, 0.6621,
];
const DECAY: f64 = -0.5;
const FACTOR: f64 = 19.0 / 81.0;

/// The longest a card is left, in days. About three years: past that, being
/// asked once more costs less than finding out it has gone.
pub const MAX_INTERVAL_DAYS: i64 = 1_095;

/// Stability never falls below this, so nothing divides by nothing.
const MIN_STABILITY: f64 = 0.1;

/// How well a card is remembered.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardMemory {
    /// Days until the chance of remembering it falls to nine in ten.
    pub stability: f64,
    /// From 1, easy to make stick, to 10.
    pub difficulty: f64,
    pub due: Date,
    pub last: Date,
}

impl CardMemory {
    /// How likely it is to be remembered on `today`, from 0 to 1.
    pub fn chance(&self, today: Date) -> f64 {
        let days = days_between(self.last, today).max(0) as f64;
        (1.0 + FACTOR * days / self.stability.max(MIN_STABILITY)).powf(DECAY)
    }

    pub fn is_due(&self, today: Date) -> bool {
        self.due <= today
    }
}

/// What an answer on `today` leaves behind. `before` is None the first time.
pub fn after(before: Option<&CardMemory>, grade: PracticeGrade, today: Date) -> CardMemory {
    let g = rating(grade);
    let (stability, difficulty) = match before {
        None => (W[(g - 1.0) as usize], first_difficulty(g)),
        Some(memory) => {
            let chance = memory.chance(today);
            let stability = if days_between(memory.last, today) <= 0 {
                same_day(memory.stability, g)
            } else if grade == PracticeGrade::Missed {
                forgotten(memory, chance)
            } else {
                remembered(memory, chance, grade)
            };
            (stability, next_difficulty(memory.difficulty, g))
        }
    };
    let stability = stability.max(MIN_STABILITY);
    // A clock set back would otherwise move the last answer into the past.
    let last = before.map_or(today, |memory| memory.last.max(today));
    CardMemory { stability, difficulty, due: due_after(last, stability), last }
}

/// A memory that a program with an interval and an ease kept, in FSRS's two
/// numbers, as Anki itself works them out: it was asked at nine in ten, so its
/// interval was its stability, and the difficulty is the one at which FSRS
/// would have lengthened it by the ease. `due` and `last` are its own.
pub fn from_ease(interval_days: f64, ease: f64, due: Date, last: Date) -> CardMemory {
    let stability = interval_days.clamp(MIN_STABILITY, 36_500.0);
    let growth = W[8].exp() * stability.powf(-W[9]) * ((W[10] * 0.1).exp() - 1.0);
    let difficulty = (11.0 - (ease.max(1.3) - 1.0) / growth).clamp(1.0, 10.0);
    CardMemory { stability, difficulty, due, last }
}

/// A memory another program that runs FSRS kept, held to what is possible.
pub fn from_fsrs(stability: f64, difficulty: f64, due: Date, last: Date) -> Option<CardMemory> {
    (stability.is_finite() && difficulty.is_finite() && stability > 0.0).then(|| CardMemory {
        stability: stability.clamp(MIN_STABILITY, 36_500.0),
        difficulty: difficulty.clamp(1.0, 10.0),
        due,
        last,
    })
}

fn rating(grade: PracticeGrade) -> f64 {
    match grade {
        PracticeGrade::Missed => 1.0,
        PracticeGrade::Partly => 2.0,
        PracticeGrade::GotIt => 3.0,
    }
}

fn days_between(from: Date, to: Date) -> i64 {
    from.until(to).map_or(0, |span| i64::from(span.get_days()))
}

fn due_after(last: Date, stability: f64) -> Date {
    let days = (stability.round() as i64).clamp(1, MAX_INTERVAL_DAYS);
    last.checked_add(days.days()).unwrap_or(Date::MAX)
}

fn first_difficulty(g: f64) -> f64 {
    (W[4] - (W[5] * (g - 1.0)).exp() + 1.0).clamp(1.0, 10.0)
}

/// A miss makes a card harder and an easy answer easier, by less the harder
/// it already is, and always drawn a little way back to where an easy card
/// starts, so one bad week is not held against it for ever.
fn next_difficulty(difficulty: f64, g: f64) -> f64 {
    let moved = difficulty - W[6] * (g - 3.0) * (10.0 - difficulty) / 9.0;
    (W[7] * first_difficulty(4.0) + (1.0 - W[7]) * moved).clamp(1.0, 10.0)
}

fn remembered(memory: &CardMemory, chance: f64, grade: PracticeGrade) -> f64 {
    let hard = if grade == PracticeGrade::Partly { W[15] } else { 1.0 };
    let growth = W[8].exp()
        * (11.0 - memory.difficulty)
        * memory.stability.powf(-W[9])
        * ((W[10] * (1.0 - chance)).exp() - 1.0)
        * hard;
    memory.stability * (1.0 + growth)
}

/// Never more than it was: forgetting something does not make it last.
fn forgotten(memory: &CardMemory, chance: f64) -> f64 {
    let left = W[11]
        * memory.difficulty.powf(-W[12])
        * ((memory.stability + 1.0).powf(W[13]) - 1.0)
        * (W[14] * (1.0 - chance)).exp();
    left.min(memory.stability)
}

fn same_day(stability: f64, g: f64) -> f64 {
    stability * (W[17] * (g - 3.0 + W[18])).exp()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const START: Date = date(2026, 12, 22);

    fn run(grades: &[PracticeGrade]) -> Vec<CardMemory> {
        let mut day = START;
        let mut memory: Option<CardMemory> = None;
        grades
            .iter()
            .map(|grade| {
                let next = after(memory.as_ref(), *grade, day);
                day = next.due;
                memory = Some(next);
                next
            })
            .collect()
    }

    #[test]
    fn a_first_answer_starts_from_the_published_weights() {
        use PracticeGrade::*;
        for (grade, stability, days) in
            [(Missed, 0.40255, 1), (Partly, 1.18385, 1), (GotIt, 3.173, 3)]
        {
            let memory = after(None, grade, START);
            assert_eq!(memory.stability, stability);
            assert_eq!(memory.due, START.checked_add(days.days()).unwrap());
        }
        assert!(
            after(None, Missed, START).difficulty > after(None, GotIt, START).difficulty,
            "a card missed the first time is a harder one"
        );
    }

    /// The definition the interval rests on: at its stability, nine in ten.
    #[test]
    fn a_card_is_due_when_the_chance_reaches_nine_in_ten() {
        let memory = CardMemory { stability: 30.0, difficulty: 5.0, due: START, last: START };
        assert_eq!(memory.chance(START), 1.0);
        let at_stability = memory.chance(START.checked_add(30.days()).unwrap());
        assert!((at_stability - 0.9).abs() < 1e-9, "{at_stability}");
        assert!(memory.chance(START.checked_add(60.days()).unwrap()) < at_stability);
    }

    #[test]
    fn right_answers_space_a_card_out_and_a_miss_brings_it_back() {
        use PracticeGrade::*;
        let good = run(&[GotIt; 6]);
        assert!(good.windows(2).all(|w| w[1].stability > w[0].stability * 1.5), "{good:?}");
        assert!(good[5].stability > 100.0, "six in a row is months: {good:?}");

        let missed = run(&[GotIt, GotIt, GotIt, GotIt, Missed]);
        assert!(missed[4].stability < missed[3].stability / 3.0, "{missed:?}");
        assert!(missed[4].difficulty > missed[3].difficulty);
    }

    #[test]
    fn partly_moves_less_than_got_it() {
        use PracticeGrade::*;
        let base = run(&[GotIt, GotIt])[1];
        let partly = after(Some(&base), Partly, base.due);
        let got_it = after(Some(&base), GotIt, base.due);
        assert!(base.stability < partly.stability && partly.stability < got_it.stability);
    }

    #[test]
    fn the_numbers_stay_in_range_whatever_the_answers() {
        use PracticeGrade::*;
        for grades in [[Missed; 40], [Partly; 40], [GotIt; 40]] {
            for memory in run(&grades) {
                assert!((1.0..=10.0).contains(&memory.difficulty), "{memory:?}");
                assert!(memory.stability >= MIN_STABILITY && memory.stability.is_finite());
                let days = days_between(memory.last, memory.due);
                assert!((1..=MAX_INTERVAL_DAYS).contains(&days), "{memory:?}");
            }
        }
    }

    #[test]
    fn a_memory_from_elsewhere_is_held_to_what_is_possible() {
        let due = START.checked_add(30.days()).unwrap();
        let usual = from_ease(30.0, 2.5, due, START);
        assert_eq!((usual.stability, usual.due), (30.0, due));
        assert!((1.0..10.0).contains(&usual.difficulty), "{usual:?}");
        // Lengthened by its ease when it is asked on the day it is due.
        let next = after(Some(&usual), PracticeGrade::GotIt, due);
        assert!((next.stability / 30.0 - 2.5).abs() < 0.1, "{next:?}");
        assert!(from_ease(30.0, 1.3, due, START).difficulty > usual.difficulty);
        assert_eq!(from_ease(0.0, 0.0, due, START).stability, MIN_STABILITY);
        assert_eq!(from_fsrs(f64::NAN, 5.0, due, START), None);
        assert_eq!(from_fsrs(1e9, 50.0, due, START).unwrap().difficulty, 10.0);
    }

    #[test]
    fn asking_twice_in_a_day_and_a_clock_set_back_are_both_survived() {
        use PracticeGrade::*;
        let first = after(None, GotIt, START);
        let again = after(Some(&first), GotIt, START);
        assert!(again.stability >= first.stability && again.due > START);
        let earlier = after(Some(&first), GotIt, START.checked_sub(5.days()).unwrap());
        assert_eq!(earlier.last, START);
        assert!(earlier.due > START);
    }
}
