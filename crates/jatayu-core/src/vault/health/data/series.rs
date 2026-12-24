//! Samples read back a metric at a time, and readings entered by hand.

use super::*;
use crate::error::{Error, Result};
use crate::health::chunk::MANUAL_SOURCE;
use crate::health::report::{self};
use crate::health::{
    BucketSize, HEALTH_KEY_LABEL, Latest, MAX_RANGE_DAYS, ManualReading, Metric, RawSample,
    SamplePoint, SeriesPoint, SeriesQuery, SeriesResult, Stat,
};
use crate::vault::Vault;
use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp};
use std::collections::BTreeMap;

impl Vault {
    // ---- series ---------------------------------------------------------

    /// A metric over local dates `from..=to` in `tz`, added up into
    /// `bucket`-wide points under `stat` (the metric's own when `Auto`) --
    /// or, for [`BucketSize::Raw`], every sample, which is only for ranges
    /// of at most three days. Ranges are capped at 800 days. `latest` is the
    /// last sample at or before the range's end.
    pub fn health_series(&self, query: &SeriesQuery) -> Result<SeriesResult> {
        let days = range_days(query.from, query.to)?;
        let tz = zone_of(&query.tz, &self.zone())?;
        let metric = query.metric;
        let stat = report::resolve_stat(metric, query.stat);
        let raw = query.bucket == BucketSize::Raw;
        if raw && days > RAW_DAYS {
            return Err(Error::Invalid(format!(
                "every sample can be read for at most {RAW_DAYS} days; ask for a wider bucket"
            )));
        }
        let (start, end) = day_bounds(query.from, query.to, &tz);
        in_series(self, |health, key| {
            let series = series_hash(key, metric);
            let points: Vec<SeriesPoint> = if raw {
                samples_between(health, &series, start, end)?
                    .into_iter()
                    .map(|p| SeriesPoint {
                        at: p.start,
                        value: p.value,
                        min: None,
                        max: None,
                        count: 1,
                    })
                    .collect()
            } else {
                let (first, last) = report::utc_span(query.from, query.to);
                let summaries = health.series_summaries(&series, first, last)?;
                let (from, to) = (query.from, query.to);
                report::bucket_series(metric, &summaries, from, to, &tz, query.bucket, stat)
            };
            let latest = latest_sample(health, &series, end)?;
            Ok(SeriesResult { metric, unit: metric.info().unit.to_string(), stat, points, latest })
        })
    }

    /// Every sample of `metric` in `from..to`, at most 3 days of it.
    pub fn health_samples(
        &self,
        metric: Metric,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<Vec<SamplePoint>> {
        check_instants(from, to, i64::from(RAW_DAYS))?;
        in_series(self, |health, key| samples_between(health, &series_hash(key, metric), from, to))
    }

    /// One value per local day under `stat` (`tz` empty is the person's own zone),
    /// only for days with anything in them. A share (`InRange`) is 0 to 1
    /// here; trackers show it as a percentage.
    pub fn health_daily(
        &self,
        metric: Metric,
        stat: Stat,
        from: Date,
        to: Date,
        tz: &str,
    ) -> Result<BTreeMap<Date, f64>> {
        range_days(from, to)?;
        let tz = zone_of(tz, &self.zone())?;
        let (first, last) = report::utc_span(from, to);
        in_series(self, |health, key| {
            let summaries = health.series_summaries(&series_hash(key, metric), first, last)?;
            let stat = report::resolve_stat(metric, stat);
            Ok(report::daily_values(metric, &summaries, from, to, &tz, stat))
        })
    }

    /// The latest sample of each metric at or before the end of `on` (in
    /// the person's time zone), with the value a month before it for a
    /// trend arrow. Metrics with nothing stored are left out.
    pub fn health_latest(&self, metrics: &[Metric], on: Date) -> Result<Vec<Latest>> {
        let (_, end) = day_bounds(on, on, &self.zone());
        latest_before(self, metrics, end)
    }

    /// A reading typed in here: filed under the source "Jatayu"
    /// ([`MANUAL_SOURCE`]; see [`crate::health::chunk::typed_here`]). A
    /// blood pressure is typed as one reading and makes two samples, the
    /// diastolic from `second`. A value no such reading could have is
    /// refused rather than filed, since a person is there to correct it.
    pub fn add_health_reading(&self, reading: &ManualReading) -> Result<()> {
        let tz = zone_of(&reading.tz, &self.zone())?;
        let offset_min = i16::try_from(tz.to_offset(reading.at).seconds() / 60).unwrap_or(0);
        let taken = |metric: Metric, value: f64| RawSample {
            metric,
            start: reading.at,
            end: reading.at,
            value,
            unit: reading.unit.clone(),
            source: MANUAL_SOURCE.to_string(),
            offset_min,
        };
        let mut samples = vec![taken(reading.metric, reading.value)];
        match (reading.metric, reading.second) {
            (Metric::BloodPressureSystolic, Some(second)) => {
                samples.push(taken(Metric::BloodPressureDiastolic, second));
            }
            (_, Some(_)) => {
                return Err(Error::Invalid(
                    "a second value belongs only to a blood pressure".into(),
                ));
            }
            (_, None) => {}
        }
        self.file_manual_samples(samples)
    }

    /// A meditation session typed in here: an interval sample of
    /// `mindful_minutes` from `at` for `minutes`, filed under the source
    /// "Jatayu" through the same code as [`Vault::add_health_reading`].
    pub fn log_meditation(&self, at: Timestamp, minutes: f64) -> Result<()> {
        if !minutes.is_finite() || minutes <= 0.0 || minutes > 24.0 * 60.0 {
            return Err(Error::Invalid(
                "a meditation session's length must be between 0 and 1440 minutes".into(),
            ));
        }
        let tz = zone_of("", &self.zone())?;
        let offset_min = i16::try_from(tz.to_offset(at).seconds() / 60).unwrap_or(0);
        let secs = (minutes * 60.0).round() as i64;
        let end = at.checked_add(SignedDuration::from_secs(secs)).unwrap_or(at);
        let sample = RawSample {
            metric: Metric::MindfulMinutes,
            start: at,
            end,
            value: minutes,
            unit: "min".into(),
            source: MANUAL_SOURCE.to_string(),
            offset_min,
        };
        self.file_manual_samples(vec![sample])
    }

    /// File samples a person typed in by hand, through [`Intake`] and
    /// [`file_samples`] -- the one door every manual reading takes.
    fn file_manual_samples(&self, samples: Vec<RawSample>) -> Result<()> {
        self.writable()?;
        let mut intake = Intake::new(MANUAL_SOURCE);
        if !samples.iter().all(|s| intake.take(s)) {
            return Err(Error::Invalid(
                "that reading is outside what can be measured; check its unit".into(),
            ));
        }
        self.write_in(&self.gates.health, |u| {
            let key = u.subkey(HEALTH_KEY_LABEL);
            let health = u.health()?;
            let settings = health.health_settings()?;
            file_samples(health, &key, &settings, intake.by_metric, BTreeMap::new())?;
            Ok(())
        })
    }

    /// Delete `metric`'s samples starting in `from..to` (only `source`'s
    /// when given). Answers how many went. [`remove`] leaves a tombstone for
    /// each sample a device or app brought, so that the same reading arriving
    /// again (a "Previous 7 Days" push overlaps) is not filed again; a day is
    /// therefore kept while it has any, and is deleted only when it has
    /// neither samples nor tombstones. Every day kept has its summary
    /// rebuilt. A body scan's readings leave no tombstones, as samples typed
    /// in here do, since nothing will send them again.
    pub fn delete_health_samples(
        &self,
        metric: Metric,
        from: Timestamp,
        to: Timestamp,
        source: Option<&str>,
    ) -> Result<u64> {
        self.writable()?;
        check_instants(from, to, MAX_RANGE_DAYS)?;
        if to == from {
            return Ok(0);
        }
        let source = source.map(str::trim);
        self.write_in(&self.gates.health, |u| {
            let key = u.subkey(HEALTH_KEY_LABEL);
            let health = u.health()?;
            let settings = health.health_settings()?;
            rewrite_days(health, &key, &settings, metric, from, to, |held| {
                remove_samples(held, from, to, source)
            })
        })
    }
}
