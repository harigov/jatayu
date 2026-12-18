//! Comparisons over the last while: what tended to be different after a
//! night with drinks, a late coffee, a workout, or a better night's sleep.
//!
//! Each rule compares two groups of days that have the outcome being looked
//! at (a night's HRV or sleep score, or a day's mood), and says something
//! only when both groups have at least [`MIN_DAYS`] days and the means differ
//! by at least [`MIN_DIFFERENCE_PERCENT`]. A sentence says "tended to" and
//! gives both counts; it never says one thing caused another.
//!
//! A day's sleep score belongs to the night filed under the next local date:
//! [`super::sleep::nights`] files a night under the date it ended on, so the
//! night after a day `d` is the one whose `SleepNight::date` is `d + 1`.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Two US drinks: the amount of alcohol in a day that counts as a drinking
/// day for the comparisons here.
pub const ALCOHOL_GRAMS: f64 = 28.0;
/// A meal this much caffeine (one coffee) or more, logged after 14:00.
pub const LATE_CAFFEINE_MG: f64 = 50.0;
/// The local hour meals are checked against for late caffeine.
pub const LATE_CAFFEINE_HOUR: u8 = 14;
/// How many days each side of a comparison needs before it is reported.
pub const MIN_DAYS: usize = 7;
/// The smallest relative difference (as a percentage) that is reported.
pub const MIN_DIFFERENCE_PERCENT: f64 = 5.0;
/// The sleep score that splits well-slept from other nights for the mood
/// comparison.
pub const GOOD_SLEEP_SCORE: f64 = 70.0;

/// The plain inputs to [`insights`]: per-day figures already gathered from
/// the vault, keyed by local date.
///
/// `alcohol_g`, `late_caffeine` and `workout_days` describe a day; the night
/// after it is looked up in `sleep_score` and `hrv_ms` under the next date.
/// `mood` is a day's mean valence and is paired with the night that ended
/// that morning (`sleep_score` under the same date).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InsightInputs {
    pub alcohol_g: BTreeMap<Date, f64>,
    pub late_caffeine: BTreeSet<Date>,
    pub workout_days: BTreeSet<Date>,
    pub sleep_score: BTreeMap<Date, f64>,
    pub hrv_ms: BTreeMap<Date, f64>,
    pub mood: BTreeMap<Date, f64>,
}

/// One comparison worth saying: what was compared, the sentence to show,
/// and the two counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Insight {
    /// Which comparison this is: `alcohol_hrv`, `alcohol_sleep`,
    /// `caffeine_sleep`, `workout_sleep` or `sleep_mood`.
    pub key: String,
    /// A sentence with "tended to" and both counts; never a claim of cause.
    pub text: String,
    pub with_days: u32,
    pub other_days: u32,
    /// The difference in percent: negative when the first group was lower.
    pub difference_percent: f64,
}

/// Every comparison the inputs support, in a fixed order.
pub fn insights(input: &InsightInputs) -> Vec<Insight> {
    let mut out = Vec::new();

    let next_day = |night: &Date| night.yesterday().ok();

    // The rules are written out one by one so their wording is exact and
    // each can be tested with a small built dataset.
    if let Some(found) = rule(
        "alcohol_hrv",
        &input.hrv_ms,
        |night| next_day(night).is_some_and(|d| alcohol_on(input, d)),
        |pct, word, with, other| {
            format!(
                "Your HRV tended to be {pct}% {word} after the {with} nights you had 2+ drinks \
                 than after the other {other}."
            )
        },
    ) {
        out.push(found);
    }
    if let Some(found) = rule(
        "alcohol_sleep",
        &input.sleep_score,
        |night| next_day(night).is_some_and(|d| alcohol_on(input, d)),
        |pct, word, with, other| {
            format!(
                "Your sleep score tended to be {pct}% {word} after the {with} nights you had 2+ \
                 drinks than after the other {other}."
            )
        },
    ) {
        out.push(found);
    }
    if let Some(found) = rule(
        "caffeine_sleep",
        &input.sleep_score,
        |night| next_day(night).is_some_and(|d| input.late_caffeine.contains(&d)),
        |pct, word, with, other| {
            format!(
                "Your sleep score tended to be {pct}% {word} after the {with} days you had \
                 caffeine after 2 pm than after the other {other}."
            )
        },
    ) {
        out.push(found);
    }
    if let Some(found) = rule(
        "workout_sleep",
        &input.sleep_score,
        |night| next_day(night).is_some_and(|d| input.workout_days.contains(&d)),
        |pct, word, with, other| {
            format!(
                "Your sleep score tended to be {pct}% {word} after the {with} workout days than \
                 after the other {other} rest days."
            )
        },
    ) {
        out.push(found);
    }
    if let Some(found) = mood_after_sleep(input) {
        out.push(found);
    }
    out
}

/// Mood on days after a good night against the others. Mood is a mean on a
/// scale from -3 to 3 whose middle is zero, so a percentage of it means
/// nothing; the difference is said in points, and must be at least
/// [`MIN_DIFFERENCE_PERCENT`] of the scale's six-point span.
fn mood_after_sleep(input: &InsightInputs) -> Option<Insight> {
    let mut good = Vec::new();
    let mut other = Vec::new();
    for (day, mood) in &input.mood {
        let Some(score) = input.sleep_score.get(day) else { continue };
        if !mood.is_finite() || !score.is_finite() {
            continue;
        }
        if *score >= GOOD_SLEEP_SCORE { good.push(*mood) } else { other.push(*mood) }
    }
    if good.len() < MIN_DAYS || other.len() < MIN_DAYS {
        return None;
    }
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let points = mean(&good) - mean(&other);
    let of_scale = points / MOOD_SPAN * 100.0;
    if of_scale.abs() < MIN_DIFFERENCE_PERCENT - 1e-9 {
        return None;
    }
    let with_days = u32::try_from(good.len()).unwrap_or(u32::MAX);
    let other_days = u32::try_from(other.len()).unwrap_or(u32::MAX);
    let word = if points >= 0.0 { "higher" } else { "lower" };
    let amount = (points.abs() * 10.0).round() / 10.0;
    let unit = if (amount - 1.0).abs() < 1e-9 { "point" } else { "points" };
    Some(Insight {
        key: "sleep_mood".to_string(),
        text: format!(
            "Your mood tended to be {amount:.1} {unit} {word} (on a scale of -3 to 3) after the \
             {with_days} nights you slept well (score 70 or more) than after the other \
             {other_days}."
        ),
        with_days,
        other_days,
        difference_percent: (of_scale * 10.0).round() / 10.0,
    })
}

/// The mood scale's span, -3 to 3.
const MOOD_SPAN: f64 = 6.0;

fn alcohol_on(input: &InsightInputs, day: Date) -> bool {
    input.alcohol_g.get(&day).copied().unwrap_or(0.0) >= ALCOHOL_GRAMS
}

fn rule(
    key: &str,
    outcomes: &BTreeMap<Date, f64>,
    first: impl Fn(&Date) -> bool,
    sentence: impl FnOnce(i64, &str, u32, u32) -> String,
) -> Option<Insight> {
    let mut a = Vec::new();
    let mut b = Vec::new();
    for (date, value) in outcomes {
        if !value.is_finite() {
            continue;
        }
        if first(date) {
            a.push(*value);
        } else {
            b.push(*value);
        }
    }
    finish(key, &a, &b, sentence)
}

fn finish(
    key: &str,
    a: &[f64],
    b: &[f64],
    sentence: impl FnOnce(i64, &str, u32, u32) -> String,
) -> Option<Insight> {
    let diff = relative_percent(a, b)?;
    let with_days = u32::try_from(a.len()).unwrap_or(u32::MAX);
    let other_days = u32::try_from(b.len()).unwrap_or(u32::MAX);
    let word = if diff >= 0.0 { "higher" } else { "lower" };
    let pct = diff.abs().round() as i64;
    Some(Insight {
        key: key.to_string(),
        text: sentence(pct, word, with_days, other_days),
        with_days,
        other_days,
        difference_percent: (diff * 10.0).round() / 10.0,
    })
}

/// The relative difference between the groups' means, as a signed
/// percentage of the comparison group's mean. `None` when either group is
/// too small, the comparison mean is zero, or the difference is below the
/// threshold.
fn relative_percent(first: &[f64], other: &[f64]) -> Option<f64> {
    if first.len() < MIN_DAYS || other.len() < MIN_DAYS {
        return None;
    }
    let a = first.iter().sum::<f64>() / first.len() as f64;
    let b = other.iter().sum::<f64>() / other.len() as f64;
    if !a.is_finite() || !b.is_finite() || b.abs() < 1e-12 {
        return None;
    }
    let diff = (a - b) / b.abs() * 100.0;
    (diff.abs() >= MIN_DIFFERENCE_PERCENT - 1e-9).then_some(diff)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::Span;
    use jiff::civil::date;

    fn day(offset: i64) -> Date {
        date(2026, 1, 2).checked_add(Span::new().days(offset)).unwrap()
    }

    fn hrv_case(with_n: usize, other_n: usize, with_val: f64, other_val: f64) -> InsightInputs {
        let mut input = InsightInputs::default();
        for i in 0..with_n {
            let night = day(i as i64);
            input.alcohol_g.insert(night.yesterday().unwrap(), 30.0);
            input.hrv_ms.insert(night, with_val);
        }
        for i in 0..other_n {
            let night = day((with_n + i) as i64);
            input.hrv_ms.insert(night, other_val);
        }
        input
    }

    fn sleep_case(with_n: usize, other_n: usize, with_val: f64, other_val: f64) -> InsightInputs {
        let mut input = InsightInputs::default();
        for i in 0..with_n {
            let night = day(i as i64);
            input.alcohol_g.insert(night.yesterday().unwrap(), 30.0);
            input.sleep_score.insert(night, with_val);
        }
        for i in 0..other_n {
            input.sleep_score.insert(day((with_n + i) as i64), other_val);
        }
        input
    }

    fn caffeine_case(
        with_n: usize,
        other_n: usize,
        with_val: f64,
        other_val: f64,
    ) -> InsightInputs {
        let mut input = InsightInputs::default();
        for i in 0..with_n {
            let night = day(i as i64);
            input.late_caffeine.insert(night.yesterday().unwrap());
            input.sleep_score.insert(night, with_val);
        }
        for i in 0..other_n {
            input.sleep_score.insert(day((with_n + i) as i64), other_val);
        }
        input
    }

    fn workout_case(with_n: usize, other_n: usize, with_val: f64, other_val: f64) -> InsightInputs {
        let mut input = InsightInputs::default();
        for i in 0..with_n {
            let night = day(i as i64);
            input.workout_days.insert(night.yesterday().unwrap());
            input.sleep_score.insert(night, with_val);
        }
        for i in 0..other_n {
            input.sleep_score.insert(day((with_n + i) as i64), other_val);
        }
        input
    }

    fn mood_case(with_n: usize, other_n: usize, with_val: f64, other_val: f64) -> InsightInputs {
        let mut input = InsightInputs::default();
        for i in 0..with_n {
            let d = day(i as i64);
            input.sleep_score.insert(d, 80.0);
            input.mood.insert(d, with_val);
        }
        for i in 0..other_n {
            let d = day((with_n + i) as i64);
            input.sleep_score.insert(d, 50.0);
            input.mood.insert(d, other_val);
        }
        input
    }

    #[test]
    fn each_rule_words_itself_with_tended_to_counts_and_no_cause_words() {
        let cases: Vec<(InsightInputs, &str, &str)> = vec![
            (
                hrv_case(7, 8, 80.0, 100.0),
                "alcohol_hrv",
                "Your HRV tended to be 20% lower after the 7 nights you had 2+ drinks than after the other 8.",
            ),
            (
                sleep_case(7, 8, 80.0, 100.0),
                "alcohol_sleep",
                "Your sleep score tended to be 20% lower after the 7 nights you had 2+ drinks than after the other 8.",
            ),
            (
                caffeine_case(7, 8, 90.0, 100.0),
                "caffeine_sleep",
                "Your sleep score tended to be 10% lower after the 7 days you had caffeine after 2 pm than after the other 8.",
            ),
            (
                workout_case(7, 8, 110.0, 100.0),
                "workout_sleep",
                "Your sleep score tended to be 10% higher after the 7 workout days than after the other 8 rest days.",
            ),
            (
                mood_case(7, 8, 2.0, 1.0),
                "sleep_mood",
                "Your mood tended to be 1.0 point higher (on a scale of -3 to 3) after the 7 nights you slept well (score 70 or more) than after the other 8.",
            ),
        ];
        for (input, key, expected) in cases {
            let found = insights(&input);
            assert_eq!(found.len(), 1, "{key}: {found:?}");
            assert_eq!(found[0].key, key);
            assert_eq!(found[0].text, expected);
            assert_eq!(found[0].with_days, 7);
            assert_eq!(found[0].other_days, 8);
            let lower = found[0].text.to_lowercase();
            for cause in ["because", "caused", "due to"] {
                assert!(!lower.contains(cause), "{key} claims a cause: {}", found[0].text);
            }
        }
    }

    #[test]
    fn each_rule_needs_seven_days_in_each_group() {
        for input in [
            hrv_case(6, 8, 80.0, 100.0),
            hrv_case(7, 6, 80.0, 100.0),
            sleep_case(6, 8, 80.0, 100.0),
            sleep_case(7, 6, 80.0, 100.0),
            caffeine_case(6, 8, 80.0, 100.0),
            caffeine_case(7, 6, 80.0, 100.0),
            workout_case(6, 8, 80.0, 100.0),
            workout_case(7, 6, 80.0, 100.0),
            mood_case(6, 8, 2.0, 1.0),
            mood_case(7, 6, 2.0, 1.0),
        ] {
            assert!(insights(&input).is_empty(), "{input:?}");
        }
    }

    #[test]
    fn each_rule_needs_at_least_a_five_percent_difference() {
        for input in [
            hrv_case(7, 7, 104.9, 100.0),
            sleep_case(7, 7, 104.9, 100.0),
            caffeine_case(7, 7, 104.9, 100.0),
            workout_case(7, 7, 104.9, 100.0),
            mood_case(7, 7, 1.29, 1.0),
        ] {
            assert!(insights(&input).is_empty(), "{input:?}");
        }
        for (input, key) in [
            (hrv_case(7, 7, 105.0, 100.0), "alcohol_hrv"),
            (sleep_case(7, 7, 105.0, 100.0), "alcohol_sleep"),
            (caffeine_case(7, 7, 105.0, 100.0), "caffeine_sleep"),
            (workout_case(7, 7, 105.0, 100.0), "workout_sleep"),
        ] {
            let found = insights(&input);
            assert_eq!(found.len(), 1, "{key}: {found:?}");
            assert_eq!(found[0].key, key);
            assert!(found[0].text.contains("tended to be 5%"));
            assert_eq!(found[0].difference_percent, 5.0);
        }
        // Mood is in points, 5% of its six-point scale being 0.3.
        let found = insights(&mood_case(7, 7, 1.3, 1.0));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].key, "sleep_mood");
        assert!(found[0].text.contains("tended to be 0.3 points higher"), "{}", found[0].text);
        assert_eq!(found[0].difference_percent, 5.0);
    }

    #[test]
    fn alcohol_is_counted_at_twenty_eight_grams_and_other_days_are_zero() {
        let mut input = InsightInputs::default();
        for i in 0..7 {
            let night = day(i);
            input.alcohol_g.insert(night.yesterday().unwrap(), 28.0);
            input.hrv_ms.insert(night, 80.0);
        }
        for i in 0..7 {
            let night = day(7 + i);
            input.alcohol_g.insert(night.yesterday().unwrap(), 27.9);
            input.hrv_ms.insert(night, 100.0);
        }
        let found = insights(&input);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].key, "alcohol_hrv");
        assert_eq!(found[0].with_days, 7);
        assert_eq!(found[0].other_days, 7);
    }
}
