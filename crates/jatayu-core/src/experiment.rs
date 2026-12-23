//! The arithmetic of an experiment: daily samples, their mean and spread,
//! and how far apart the before and during windows are. Pure functions, so
//! the method is pinned by tests rather than by a model's reading.

use jiff::civil::Date;

use crate::plan::{Baseline, DateSpan, Experiment, Sample};

/// Summarise the days that have a value: how many, their mean, and their
/// sample standard deviation (dividing by n - 1). The mean needs one day and
/// the spread two.
pub fn sample(values: &[f64]) -> Sample {
    let finite: Vec<f64> = values.iter().copied().filter(|value| value.is_finite()).collect();
    let days = u32::try_from(finite.len()).unwrap_or(u32::MAX);
    if finite.is_empty() {
        return Sample { days, mean: None, sd: None };
    }
    let mean = finite.iter().sum::<f64>() / finite.len() as f64;
    let sd = if finite.len() < 2 {
        None
    } else {
        let squares: f64 = finite
            .iter()
            .map(|value| {
                let difference = value - mean;
                difference * difference
            })
            .sum();
        Some((squares / (finite.len() as f64 - 1.0)).sqrt())
    };
    Sample { days, mean: Some(mean), sd }
}

/// The change between two windows' means divided by the standard deviation
/// pooled across both. `None` when there is no change to measure, when the
/// pooled spread is zero, or when either side has fewer than two days.
pub fn effect(change: f64, before: &Sample, during: &Sample) -> Option<f64> {
    if !change.is_finite() || before.days < 2 || during.days < 2 {
        return None;
    }
    let (Some(sd_before), Some(sd_during)) = (before.sd, during.sd) else {
        return None;
    };
    let n_before = f64::from(before.days);
    let n_during = f64::from(during.days);
    let degrees = n_before + n_during - 2.0;
    if degrees <= 0.0 {
        return None;
    }
    let pooled_variance = ((n_before - 1.0) * sd_before * sd_before
        + (n_during - 1.0) * sd_during * sd_during)
        / degrees;
    let pooled_sd = pooled_variance.sqrt();
    if !pooled_sd.is_finite() || pooled_sd <= 0.0 {
        return None;
    }
    Some(change / pooled_sd)
}

/// How the during window compares with the before window: the change in
/// means, and its effect size.
pub fn compare(before: &Sample, during: &Sample) -> (Option<f64>, Option<f64>) {
    let change = match (before.mean, during.mean) {
        (Some(b), Some(d)) if before.days > 0 && during.days > 0 => Some(d - b),
        _ => None,
    };
    let effect = change.and_then(|change| effect(change, before, during));
    (change, effect)
}

/// The days the change is in force: `started ..= min(today, check_by)`. An
/// experiment still collecting has no started day yet, so its during window
/// is empty until the change begins.
pub fn during_window(experiment: &Experiment, today: Date) -> DateSpan {
    let from = match experiment.started {
        Some(started) => started,
        None => match experiment.baseline {
            Baseline::Collect { days } => experiment
                .created
                .checked_add(jiff::Span::new().days(i64::from(days)))
                .unwrap_or(experiment.created),
            Baseline::Window { .. } => experiment.created,
        },
    };
    DateSpan { from, to: today.min(experiment.check_by) }
}

/// The days the during window is compared with: a window gives its own
/// days; a collected baseline gives the days from creation to the day before
/// the change began (or the days collected so far while it is still
/// collecting).
pub fn before_window(experiment: &Experiment, today: Date) -> DateSpan {
    match experiment.baseline {
        Baseline::Window { from, to } => DateSpan { from, to },
        Baseline::Collect { days } => match experiment.started {
            Some(started) => {
                DateSpan { from: experiment.created, to: started.yesterday().unwrap_or(started) }
            }
            None => {
                let planned = experiment
                    .created
                    .checked_add(jiff::Span::new().days(i64::from(days)))
                    .unwrap_or(experiment.created);
                let to = planned.yesterday().unwrap_or(planned).min(today);
                DateSpan { from: experiment.created, to }
            }
        },
    }
}

/// Both windows of an experiment, as of `today`: before, then during.
pub fn windows(experiment: &Experiment, today: Date) -> (DateSpan, DateSpan) {
    (before_window(experiment, today), during_window(experiment, today))
}

/// How many days a span covers, inclusive; zero when it runs backwards.
pub fn days_in(span: DateSpan) -> u32 {
    if span.to < span.from {
        return 0;
    }
    let days = (span.to - span.from).get_days() + 1;
    u32::try_from(days.max(0)).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{Baseline, ExperimentStatus};

    fn day(m: i8, d: i8) -> Date {
        Date::constant(2026, m, d)
    }

    fn experiment(baseline: Baseline, started: Option<Date>) -> Experiment {
        Experiment {
            deciding: None,
            id: "x01234567".into(),
            question: "Does it help?".into(),
            measures: Vec::new(),
            exposure: None,
            baseline,
            created: day(1, 1),
            started,
            check_by: day(1, 31),
            changes: Vec::new(),
            status: if started.is_some() {
                ExperimentStatus::Running
            } else {
                ExperimentStatus::Collecting
            },
            verdict: None,
            decision: None,
        }
    }

    #[test]
    fn sample_counts_days_mean_and_sample_deviation() {
        let empty = sample(&[]);
        assert_eq!(empty, Sample { days: 0, mean: None, sd: None });

        let one = sample(&[4.0]);
        assert_eq!(one, Sample { days: 1, mean: Some(4.0), sd: None });

        let four = sample(&[1.0, 2.0, 3.0, 4.0]);
        assert_eq!(four.days, 4);
        assert!((four.mean.unwrap() - 2.5).abs() < 1e-9);
        assert!((four.sd.unwrap() - (5.0_f64 / 3.0).sqrt()).abs() < 1e-9);

        // Non-finite values are not days with a value.
        assert_eq!(sample(&[1.0, f64::NAN, 3.0]).days, 2);
    }

    #[test]
    fn compare_gives_change_and_pooled_effect() {
        let before = sample(&[1.0, 2.0, 3.0]);
        let during = sample(&[2.0, 3.0, 4.0]);
        let (change, effect) = compare(&before, &during);
        assert!((change.unwrap() - 1.0).abs() < 1e-9);
        assert!((effect.unwrap() - 1.0).abs() < 1e-9, "{effect:?}");

        // No spread means no effect size, however large the change.
        let flat_before = sample(&[2.0, 2.0, 2.0]);
        let flat_during = sample(&[5.0, 5.0, 5.0]);
        let (change, effect) = compare(&flat_before, &flat_during);
        assert!((change.unwrap() - 3.0).abs() < 1e-9);
        assert_eq!(effect, None);

        // One day on a side has a mean and a change, never an effect.
        let one_before = sample(&[2.0]);
        let one_during = sample(&[4.0]);
        let (change, effect) = compare(&one_before, &one_during);
        assert_eq!(change, Some(2.0));
        assert_eq!(effect, None);

        // Empty windows give neither.
        assert_eq!(compare(&sample(&[]), &during), (None, None));
    }

    #[test]
    fn windows_resolve_a_given_baseline_and_a_collected_one() {
        let today = day(1, 20);
        let given =
            experiment(Baseline::Window { from: day(1, 2), to: day(1, 6) }, Some(day(1, 8)));
        let (before, during) = windows(&given, today);
        assert_eq!((before.from, before.to), (day(1, 2), day(1, 6)));
        assert_eq!((during.from, during.to), (day(1, 8), day(1, 20)));

        let collecting = experiment(Baseline::Collect { days: 7 }, None);
        let (before, during) = windows(&collecting, day(1, 4));
        assert_eq!((before.from, before.to), (day(1, 1), day(1, 4)));
        assert_eq!(during.from, day(1, 8), "the planned start");
        assert_eq_days_in_zero(during);

        let collected = experiment(Baseline::Collect { days: 7 }, Some(day(1, 8)));
        let (before, during) = windows(&collected, today);
        assert_eq!((before.from, before.to), (day(1, 1), day(1, 7)));
        assert_eq!((during.from, during.to), (day(1, 8), day(1, 20)));
    }

    fn assert_eq_days_in_zero(span: DateSpan) {
        assert_eq!(days_in(span), 0, "{span:?}");
    }

    #[test]
    fn the_during_window_stops_at_check_by() {
        let checked =
            experiment(Baseline::Window { from: day(1, 1), to: day(1, 5) }, Some(day(1, 6)));
        let (_, during) = windows(&checked, day(2, 5));
        assert_eq!(during.to, day(1, 31));
        assert_eq!(days_in(during), 26);
    }
}
