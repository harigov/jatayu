//! Readiness: today's HRV, resting heart rate, sleep, wrist temperature and
//! breathing rate against the person's own last thirty days.
//!
//! This is a rough reading of their own numbers, not a medical measure. A
//! part is left out when the thirty days before do not hold at least seven
//! days of it; the parts present are weighted together, and there is no
//! score at all unless HRV or resting heart rate is one of them beside at
//! least one other part.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

/// One day's five measures for the night ending on that date.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ReadinessDay {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hrv_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resting_hr: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sleep_score: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrist_temp_c: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub respiratory_rate: Option<f64>,
}

/// What readiness sees: the day itself, and the thirty days before it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ReadinessInputs {
    #[serde(default)]
    pub day: ReadinessDay,
    #[serde(default)]
    pub baseline: Vec<ReadinessDay>,
}

/// One part of readiness: the value, the mean it was compared with, and its
/// score from 0 to 100.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ReadinessPart {
    pub key: String,
    pub label: String,
    pub value: f64,
    pub baseline: f64,
    pub unit: String,
    pub score: u8,
}

/// One day's readiness.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Readiness {
    pub date: Date,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<u8>,
    #[serde(default)]
    pub parts: Vec<ReadinessPart>,
}

/// The fewest baseline days a part needs.
pub const MIN_BASELINE_DAYS: usize = 7;

struct Spec {
    key: &'static str,
    label: &'static str,
    unit: &'static str,
    weight: f64,
    floor: f64,
    value: fn(&ReadinessDay) -> Option<f64>,
    score: fn(f64, f64) -> f64,
}

fn hrv_score(z: f64, _floor: f64) -> f64 {
    50.0 + 15.0 * z
}

fn resting_score(z: f64, _floor: f64) -> f64 {
    50.0 - 15.0 * z
}

fn sleep_score(value: f64, _floor: f64) -> f64 {
    value
}

fn deviation_score(z: f64, _floor: f64) -> f64 {
    100.0 - 25.0 * z.abs()
}

const SPECS: [Spec; 5] = [
    Spec {
        key: "hrv",
        label: "HRV",
        unit: "ms",
        weight: 0.35,
        floor: 5.0,
        value: |d| d.hrv_ms,
        score: hrv_score,
    },
    Spec {
        key: "resting_hr",
        label: "Resting heart rate",
        unit: "bpm",
        weight: 0.2,
        floor: 1.5,
        value: |d| d.resting_hr,
        score: resting_score,
    },
    Spec {
        key: "sleep",
        label: "Sleep",
        unit: "score",
        weight: 0.3,
        floor: 1.0,
        value: |d| d.sleep_score,
        score: sleep_score,
    },
    Spec {
        key: "wrist_temperature",
        label: "Wrist temperature",
        unit: "°C",
        weight: 0.075,
        floor: 0.15,
        value: |d| d.wrist_temp_c,
        score: deviation_score,
    },
    Spec {
        key: "respiratory_rate",
        label: "Breathing rate",
        unit: "/min",
        weight: 0.075,
        floor: 0.5,
        value: |d| d.respiratory_rate,
        score: deviation_score,
    },
];

fn mean_and_sd(values: &[f64]) -> Option<(f64, f64)> {
    if values.is_empty() {
        return None;
    }
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let variance = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / values.len() as f64;
    Some((mean, variance.sqrt()))
}

/// Readiness for `date` from the day's measures and the thirty days before.
pub fn readiness(date: Date, inputs: &ReadinessInputs) -> Readiness {
    let mut parts = Vec::new();
    let mut weight_sum = 0.0;
    let mut score_sum = 0.0;
    let mut has_hr_or_rhr = false;
    for spec in &SPECS {
        let Some(value) = (spec.value)(&inputs.day) else { continue };
        let baseline: Vec<f64> = inputs
            .baseline
            .iter()
            .filter_map(|d| (spec.value)(d))
            .filter(|v| v.is_finite())
            .collect();
        if baseline.len() < MIN_BASELINE_DAYS {
            continue;
        }
        let Some((mean, sd)) = mean_and_sd(&baseline) else { continue };
        let z = if spec.key == "sleep" { 0.0 } else { (value - mean) / sd.max(spec.floor) };
        let raw_score =
            if spec.key == "sleep" { value.clamp(0.0, 100.0) } else { (spec.score)(z, spec.floor) };
        let part_score = raw_score.clamp(0.0, 100.0).round() as u8;
        let scored = f64::from(part_score);
        parts.push(ReadinessPart {
            key: spec.key.to_string(),
            label: spec.label.to_string(),
            value,
            baseline: mean,
            unit: spec.unit.to_string(),
            score: part_score,
        });
        weight_sum += spec.weight;
        score_sum += spec.weight * scored;
        if matches!(spec.key, "hrv" | "resting_hr") {
            has_hr_or_rhr = true;
        }
    }
    let score = (has_hr_or_rhr && parts.len() >= 2 && weight_sum > 0.0)
        .then(|| (score_sum / weight_sum).clamp(0.0, 100.0).round() as u8);
    Readiness { date, score, parts }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(hrv: f64, rhr: f64, sleep: f64, temp: f64, resp: f64) -> ReadinessDay {
        ReadinessDay {
            hrv_ms: Some(hrv),
            resting_hr: Some(rhr),
            sleep_score: Some(sleep),
            wrist_temp_c: Some(temp),
            respiratory_rate: Some(resp),
        }
    }

    fn baseline() -> Vec<ReadinessDay> {
        (0..30)
            .map(|i| {
                let offset = (i % 5) as f64 - 2.0;
                day(
                    60.0 + offset,
                    58.0 - offset * 0.5,
                    75.0 + offset,
                    36.5 + offset * 0.05,
                    14.5 + offset * 0.1,
                )
            })
            .collect()
    }

    #[test]
    fn a_day_like_its_baseline_scores_around_fifty_and_weights_renormalise() {
        let base = baseline();
        let inputs = ReadinessInputs { day: day(60.0, 58.0, 80.0, 36.5, 14.5), baseline: base };
        let r = readiness(Date::constant(2026, 9, 8), &inputs);
        assert_eq!(r.date, Date::constant(2026, 9, 8));
        assert_eq!(r.parts.len(), 5);
        let hrv = r.parts.iter().find(|p| p.key == "hrv").unwrap();
        assert_eq!(hrv.score, 50);
        assert!((hrv.baseline - 60.0).abs() < 0.5, "{hrv:?}");
        let sleep = r.parts.iter().find(|p| p.key == "sleep").unwrap();
        assert_eq!(sleep.score, 80);
        assert!(r.score.unwrap() > 50);
    }

    #[test]
    fn a_part_with_fewer_than_seven_baseline_days_is_left_out() {
        let mut base = baseline();
        base.truncate(6);
        let inputs = ReadinessInputs { day: day(60.0, 58.0, 80.0, 36.5, 14.5), baseline: base };
        let r = readiness(Date::constant(2026, 9, 8), &inputs);
        assert!(r.parts.is_empty());
        assert_eq!(r.score, None);
    }

    #[test]
    fn there_is_no_score_without_hrv_or_resting_heart_rate_and_another_part() {
        let base = baseline();
        let no_hr = ReadinessInputs {
            day: ReadinessDay {
                hrv_ms: None,
                resting_hr: None,
                sleep_score: Some(80.0),
                wrist_temp_c: Some(36.5),
                respiratory_rate: Some(14.5),
            },
            baseline: base.clone(),
        };
        assert_eq!(readiness(Date::constant(2026, 9, 8), &no_hr).score, None);
        let alone = ReadinessInputs {
            day: ReadinessDay { hrv_ms: Some(65.0), ..Default::default() },
            baseline: base.clone(),
        };
        let r = readiness(Date::constant(2026, 9, 8), &alone);
        assert_eq!(r.parts.len(), 1);
        assert_eq!(r.score, None);
        let with_sleep = ReadinessInputs {
            day: ReadinessDay { hrv_ms: Some(65.0), sleep_score: Some(80.0), ..Default::default() },
            baseline: base,
        };
        let r = readiness(Date::constant(2026, 9, 8), &with_sleep);
        assert_eq!(r.parts.len(), 2);
        assert!(r.score.is_some());
    }

    #[test]
    fn high_hrv_helps_and_high_resting_heart_rate_hurts() {
        let base = baseline();
        let good =
            ReadinessInputs { day: day(80.0, 50.0, 80.0, 36.5, 14.5), baseline: base.clone() };
        let bad = ReadinessInputs { day: day(45.0, 68.0, 80.0, 36.5, 14.5), baseline: base };
        let good = readiness(Date::constant(2026, 9, 8), &good);
        let bad = readiness(Date::constant(2026, 9, 8), &bad);
        assert!(good.score.unwrap() > bad.score.unwrap());
        let good_hrv = good.parts.iter().find(|p| p.key == "hrv").unwrap().score;
        let bad_hrv = bad.parts.iter().find(|p| p.key == "hrv").unwrap().score;
        assert!(good_hrv > 50 && bad_hrv < 50);
        let good_rhr = good.parts.iter().find(|p| p.key == "resting_hr").unwrap().score;
        let bad_rhr = bad.parts.iter().find(|p| p.key == "resting_hr").unwrap().score;
        assert!(good_rhr > 50 && bad_rhr < 50);
    }

    #[test]
    fn a_flat_baseline_uses_the_floor_instead_of_dividing_by_zero() {
        let base = vec![day(60.0, 58.0, 75.0, 36.5, 14.5); 10];
        let inputs = ReadinessInputs { day: day(65.0, 58.0, 75.0, 36.5, 14.5), baseline: base };
        let r = readiness(Date::constant(2026, 9, 8), &inputs);
        let hrv = r.parts.iter().find(|p| p.key == "hrv").unwrap();
        assert_eq!(hrv.score, 65, "z = 5 / floor 5 = 1, so 50 + 15");
    }
}
