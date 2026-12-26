//! The reports drawn from what is held, and the reading they share.

use super::*;
use crate::crypto::SecretKey;
use crate::error::{Error, Result};
use crate::health::chunk::{points, ranker, utc_day};
use crate::health::report::{self, ACTIVITY_METRICS};
use crate::health::{
    ActivityDay, BucketSize, Condition, ConditionStatus, DayTimeline, EntryKind, GlucoseReport,
    HEALTH_KEY_LABEL, HealthDashboard, HealthDay, HealthSettings, HealthSource, Insight,
    InsightInputs, Instrument, LabDue, LabResult, Latest, LatestCheckin, MAX_RANGE_DAYS,
    MAX_SAMPLE_SECS, Medication, Metric, MindSummary, MindfulDay, MoodDay, Nutrients,
    NutritionCoverage, NutritionDay, Readiness, ReadinessDay, ReadinessInputs, SamplePoint,
    SeriesSummary, SleepNight, Stat, TrendPoint, TrendReference, TrendSeries, Workout, glucose,
    insights, mind, readiness, sleep, templates,
};
use crate::store::health::HealthStore;
use crate::store::purpose::PurposeWindow;
use crate::store::trackers::TrackerDay;
use crate::tracker::{Tracker, TrackerSource};
use crate::vault::Vault;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use std::collections::{BTreeMap, HashMap, HashSet};

impl Vault {
    pub fn health_activity(&self, from: Date, to: Date, tz: &str) -> Result<Vec<ActivityDay>> {
        range_days(from, to)?;
        activity_between(self, from, to, &zone_of(tz, &self.zone())?)
    }

    /// Nights ending on local dates `from..=to`, each with its score.
    pub fn health_sleep(&self, from: Date, to: Date, tz: &str) -> Result<Vec<SleepNight>> {
        range_days(from, to)?;
        let settings = self.health_settings()?;
        sleep_between(self, from, to, &zone_of(tz, &self.zone())?, &settings)
    }

    /// Readiness for one local day: the night's HRV, resting heart rate,
    /// sleep score, wrist temperature and breathing rate against the thirty
    /// days before. A part with fewer than seven baseline days is left out.
    pub fn health_readiness(&self, date: Date, tz: &str) -> Result<Readiness> {
        let zone = zone_of(tz, &self.zone())?;
        let from = minus_days(date, 30);
        let nights: BTreeMap<Date, SleepNight> =
            self.health_sleep(from, date, tz)?.into_iter().map(|n| (n.date, n)).collect();
        let resting = self.health_daily(Metric::RestingHeartRate, Stat::Mean, from, date, tz)?;
        let mut days: Vec<ReadinessDay> = Vec::new();
        let mut day = from;
        loop {
            let mut entry =
                ReadinessDay { resting_hr: resting.get(&day).copied(), ..Default::default() };
            if let Some(night) = nights.get(&day) {
                entry.hrv_ms = night.hrv_ms;
                entry.respiratory_rate = night.respiratory_rate;
                entry.sleep_score = night.score;
                if let (Some(start), Some(end)) = (night.sleep_start, night.sleep_end) {
                    let temps = samples_in(self, Metric::WristTemperature, start, end)?;
                    entry.wrist_temp_c = mean_of(temps.iter().map(|p| p.value));
                }
            } else {
                // No sleep: HRV is read over 00:00 to 08:00 local.
                let start = day_start(day, &zone);
                let end = zone.to_timestamp(day.at(8, 0, 0, 0)).ok();
                if let (Some(start), Some(end)) = (start, end) {
                    let hrv = samples_in(self, Metric::HeartRateVariability, start, end)?;
                    entry.hrv_ms = mean_of(hrv.iter().map(|p| p.value));
                }
            }
            days.push(entry);
            if day >= date {
                break;
            }
            match day.tomorrow() {
                Ok(next) => day = next,
                Err(_) => break,
            }
        }
        let today = days.pop().unwrap_or_default();
        let baseline = days;
        Ok(readiness::readiness(date, &ReadinessInputs { day: today, baseline }))
    }

    /// The Mind page's summary over local dates `from..=to`: mindful minutes
    /// and sessions by day, the current streak, mood by day, the latest
    /// check-in of each instrument and which check-ins are due now.
    pub fn mind_summary(&self, from: Date, to: Date) -> Result<MindSummary> {
        range_days(from, to)?;
        let zone = zone_of("", &self.zone())?;
        let settings = self.health_settings()?;
        let now = Timestamp::now();
        let today = now.to_zoned(zone.clone()).date();
        let mindful_daily = self.health_daily(Metric::MindfulMinutes, Stat::Sum, from, to, "")?;
        // Sessions in the range: one per mindful_minutes sample starting on a
        // local day in it.
        let (start, end) = day_bounds(from, to, &zone);
        let (first, last) = report::utc_span(from, to);
        let series_keys = in_series(self, |health, key| {
            Ok((health.series_days(&series_hash(key, Metric::MindfulMinutes), first, last)?,))
        })?;
        let mut sessions_by_day: BTreeMap<Date, u32> = BTreeMap::new();
        for day in &series_keys.0 {
            for sample in &day.samples {
                let Ok(at) = Timestamp::from_second(sample.start) else { continue };
                if at < start || at >= end {
                    continue;
                }
                let local = at.to_zoned(zone.clone()).date();
                *sessions_by_day.entry(local).or_default() += 1;
            }
        }
        let mindful_by_day: Vec<MindfulDay> = mindful_daily
            .iter()
            .map(|(&date, &minutes)| MindfulDay {
                date,
                // Added up from shares of quarter hours, which leaves 12
                // minutes a hair over 12.
                minutes: (minutes * 100.0).round() / 100.0,
                sessions: sessions_by_day.get(&date).copied().unwrap_or(0),
            })
            .collect();
        let sessions = sessions_by_day.values().sum();
        // The streak can start before `from`, so look back a year from today.
        let streak_from = minus_days(today, 366);
        let recent =
            self.health_daily(Metric::MindfulMinutes, Stat::Sum, streak_from, today, "")?;
        let has = |day: Date| recent.get(&day).is_some_and(|m| *m > 0.0);
        let mut streak = 0u32;
        let mut cursor = if has(today) {
            Some(today)
        } else if let Ok(yesterday) = today.yesterday()
            && has(yesterday)
        {
            Some(yesterday)
        } else {
            None
        };
        while let Some(day) = cursor {
            if has(day) {
                streak += 1;
                cursor = day.yesterday().ok();
            } else {
                cursor = None;
            }
        }
        let entries = self.list_health_entries(Timestamp::MIN, Timestamp::MAX)?;
        let mut mood_sums: BTreeMap<Date, (f64, u32)> = BTreeMap::new();
        let mut latest: BTreeMap<Instrument, LatestCheckin> = BTreeMap::new();
        for entry in &entries {
            match &entry.kind {
                EntryKind::Mood { valence, .. } => {
                    let date = entry.at.to_zoned(zone.clone()).date();
                    if date >= from && date <= to {
                        let slot = mood_sums.entry(date).or_insert((0.0, 0));
                        slot.0 += f64::from(*valence);
                        slot.1 += 1;
                    }
                }
                EntryKind::Checkin { instrument, answers, .. } => {
                    let score = instrument.score(answers);
                    let row = LatestCheckin {
                        id: entry.id,
                        at: entry.at,
                        instrument: *instrument,
                        score,
                        band: instrument.band(score).to_string(),
                        needs_support: instrument.needs_support(answers),
                    };
                    match latest.get(instrument) {
                        Some(existing) if existing.at >= entry.at => {}
                        _ => {
                            latest.insert(*instrument, row);
                        }
                    }
                }
                EntryKind::Pain { .. } | EntryKind::Injury { .. } => {}
            }
        }
        let mood_by_day: Vec<MoodDay> = mood_sums
            .into_iter()
            .map(|(date, (sum, count))| MoodDay { date, mean: sum / f64::from(count), count })
            .collect();
        let latest_checkins: Vec<LatestCheckin> =
            Instrument::ALL.iter().filter_map(|i| latest.get(i).cloned()).collect();
        let due: Vec<Instrument> = if settings.mind.checkins {
            Instrument::ALL
                .iter()
                .copied()
                .filter(|i| {
                    let last = latest.get(i).map(|l| l.at);
                    mind::checkin_due(&settings.mind, *i, last, now)
                })
                .collect()
        } else {
            Vec::new()
        };
        Ok(MindSummary {
            from,
            to,
            mindful_by_day,
            streak,
            sessions,
            mood_by_day,
            latest_checkins,
            due,
        })
    }

    /// The comparisons over the 90 days ending on `date`: drinking days,
    /// late caffeine, workout days, and the mood after a better night's
    /// sleep, each against the other days. Nothing is said unless both groups
    /// have at least seven days and differ by at least five percent.
    pub fn health_insights(&self, date: Date, tz: &str) -> Result<Vec<Insight>> {
        let zone = zone_of(tz, &self.zone())?;
        let from = minus_days(date, 89);
        let inputs = self.insight_inputs(from, date, tz, &zone)?;
        Ok(insights::insights(&inputs))
    }

    fn insight_inputs(
        &self,
        from: Date,
        to: Date,
        tz: &str,
        zone: &TimeZone,
    ) -> Result<InsightInputs> {
        let mut inputs = InsightInputs::default();
        // Meals and workouts one day before the range, so the next night of
        // its first day is classified too.
        let meals_from = minus_days(from, 1);
        let (start, end) = day_bounds(meals_from, to, zone);
        for meal in self.list_meals(start, end)? {
            let at = meal.at.to_zoned(zone.clone());
            let day = at.date();
            let total = crate::health::nutrition::meal_total(&meal);
            if let Some(grams) = total.extra.get("alcohol_g").copied().filter(|g| g.is_finite())
                && grams > 0.0
            {
                *inputs.alcohol_g.entry(day).or_default() += grams;
            }
            let caffeine = total.extra.get("caffeine_mg").copied().unwrap_or(0.0);
            if at.hour() >= i8::try_from(insights::LATE_CAFFEINE_HOUR).unwrap_or(14)
                && caffeine.is_finite()
                && caffeine >= insights::LATE_CAFFEINE_MG
            {
                inputs.late_caffeine.insert(day);
            }
        }
        for workout in self.all_workouts()? {
            let day = workout.start.to_zoned(zone.clone()).date();
            if day >= from && day <= to {
                inputs.workout_days.insert(day);
            }
        }
        for night in self.health_sleep(from, to, tz)? {
            if let Some(score) = night.score.filter(|s| s.is_finite()) {
                inputs.sleep_score.insert(night.date, score);
            }
            if let Some(hrv) = night.hrv_ms.filter(|h| h.is_finite()) {
                inputs.hrv_ms.insert(night.date, hrv);
            }
        }
        for day in self.mind_summary(from, to)?.mood_by_day {
            inputs.mood.insert(day.date, day.mean);
        }
        Ok(inputs)
    }

    /// Everything the dashboard draws in one read: readiness, training, mind,
    /// today's food and the range's vitamin coverage, medicines due, trends
    /// and the comparisons. `days` is 7, 30 or 90.
    pub fn health_dashboard(&self, date: Date, days: u32, tz: &str) -> Result<HealthDashboard> {
        if !matches!(days, 7 | 30 | 90) {
            return Err(Error::Invalid("days is 7, 30 or 90".into()));
        }
        // Refuse a zone it can't read before reading anything.
        zone_of(tz, &self.zone())?;
        let from = minus_days(date, i64::from(days) - 1);
        let readiness = self.health_readiness(date, tz)?;
        let training = self.training_summary(from, date)?;
        let mind = self.mind_summary(from, date)?;
        let days_food = self.health_nutrition(from, date, tz)?;
        let nutrition = days_food
            .iter()
            .find(|day| day.date == date)
            .cloned()
            .unwrap_or_else(|| empty_nutrition(date));
        let nutrition_coverage = NutritionCoverage {
            // One still without its foods is no day of eating to average over.
            days_with_meals: days_food.iter().filter(|d| d.items > 0).count() as u32,
            items: days_food.iter().map(|d| d.items).sum(),
            items_with_micros: days_food.iter().map(|d| d.items_with_micros).sum(),
        };
        let doses_due = or_nothing(self.doses_due(date, tz))?;
        let trends = self.dashboard_trends(from, date, tz, &mind)?;
        let insights = self.health_insights(date, tz)?;
        Ok(HealthDashboard {
            date,
            days,
            readiness,
            training,
            mind,
            nutrition,
            nutrition_coverage,
            doses_due,
            trends,
            insights,
        })
    }

    fn dashboard_trends(
        &self,
        from: Date,
        date: Date,
        tz: &str,
        mind: &MindSummary,
    ) -> Result<Vec<TrendSeries>> {
        let mut trends = Vec::new();
        let daily =
            |metric: Metric, stat: Stat, start: Date, end: Date| -> Result<BTreeMap<Date, f64>> {
                self.health_daily(metric, stat, start, end, tz)
            };

        // A trailing mean reads the days before the window too, so the first
        // day's baseline is as long as the last day's.
        let trailing = |metric: Metric, window: i64| -> Result<Vec<TrendPoint>> {
            let values = daily(metric, Stat::Auto, minus_days(from, window - 1), date)?;
            Ok(with_trailing_mean(&values, window, from))
        };

        let points = trailing(Metric::Weight, 7)?;
        if !points.is_empty() {
            trends.push(TrendSeries {
                key: "weight".into(),
                label: "Weight".into(),
                metric: Some(Metric::Weight),
                unit: Metric::Weight.info().unit.to_string(),
                reference: Some(TrendReference::Smoothed),
                points,
            });
        }

        let points = trailing(Metric::RestingHeartRate, 30)?;
        if !points.is_empty() {
            trends.push(TrendSeries {
                key: "resting_hr".into(),
                label: "Resting heart rate".into(),
                metric: Some(Metric::RestingHeartRate),
                unit: Metric::RestingHeartRate.info().unit.to_string(),
                reference: Some(TrendReference::Baseline),
                points,
            });
        }

        let points = trailing(Metric::HeartRateVariability, 30)?;
        if !points.is_empty() {
            trends.push(TrendSeries {
                key: "hrv".into(),
                label: "HRV".into(),
                metric: Some(Metric::HeartRateVariability),
                unit: Metric::HeartRateVariability.info().unit.to_string(),
                reference: Some(TrendReference::Baseline),
                points,
            });
        }

        let nights = self.health_sleep(from, date, tz)?;
        let scores: Vec<TrendPoint> = nights
            .into_iter()
            .filter_map(|night| {
                night.score.filter(|s| s.is_finite()).map(|score| TrendPoint {
                    date: night.date,
                    value: score,
                    reference: None,
                })
            })
            .collect();
        if !scores.is_empty() {
            trends.push(TrendSeries {
                key: "sleep_score".into(),
                label: "Sleep score".into(),
                metric: None,
                unit: "score".into(),
                reference: None,
                points: scores,
            });
        }

        // The summary's load is the 56 days to today; the chart is the
        // window, which can be longer or further back.
        let load: Vec<TrendPoint> = self
            .daily_training_load(from, date)?
            .into_iter()
            .map(|(day, value)| TrendPoint { date: day, value, reference: None })
            .collect();
        if load.iter().any(|p| p.value > 0.0) {
            trends.push(TrendSeries {
                key: "training_load".into(),
                label: "Training load".into(),
                metric: None,
                unit: "points".into(),
                reference: None,
                points: load,
            });
        }

        let year_from = minus_days(date, 364);
        let vo2 = daily(Metric::Vo2Max, Stat::Auto, year_from, date)?;
        if !vo2.is_empty() {
            trends.push(TrendSeries {
                key: "vo2_max".into(),
                label: "VO2 max".into(),
                metric: Some(Metric::Vo2Max),
                unit: Metric::Vo2Max.info().unit.to_string(),
                reference: None,
                points: plain_points(&vo2),
            });
        }

        let glucose =
            daily(Metric::BloodGlucose, Stat::InRange { low: 70, high: 180 }, from, date)?;
        if !glucose.is_empty() {
            let points: Vec<TrendPoint> = glucose
                .iter()
                .map(|(day, share)| TrendPoint {
                    date: *day,
                    value: (share * 100.0).clamp(0.0, 100.0),
                    reference: None,
                })
                .collect();
            trends.push(TrendSeries {
                key: "glucose_in_range".into(),
                label: "Glucose time in range".into(),
                metric: None,
                unit: "%".into(),
                reference: None,
                points,
            });
        }

        let mood: Vec<TrendPoint> = mind
            .mood_by_day
            .iter()
            .map(|day| TrendPoint { date: day.date, value: day.mean, reference: None })
            .collect();
        if !mood.is_empty() {
            trends.push(TrendSeries {
                key: "mood".into(),
                label: "Mood".into(),
                metric: None,
                unit: "valence".into(),
                reference: None,
                points: mood,
            });
        }

        let mindful = daily(Metric::MindfulMinutes, Stat::Sum, from, date)?;
        if !mindful.is_empty() {
            trends.push(TrendSeries {
                key: "mindful_minutes".into(),
                label: "Mindful minutes".into(),
                metric: Some(Metric::MindfulMinutes),
                unit: Metric::MindfulMinutes.info().unit.to_string(),
                reference: None,
                points: plain_points(&mindful),
            });
        }
        Ok(trends)
    }

    pub fn health_glucose(&self, from: Date, to: Date, tz: &str) -> Result<GlucoseReport> {
        range_days(from, to)?;
        glucose_between(self, from, to, &zone_of(tz, &self.zone())?)
    }

    /// Everything one day's overlay draws: glucose against meals, doses,
    /// insulin, workouts and sleep. Insulin is basal and bolus together, in
    /// time order.
    pub fn health_day_timeline(&self, date: Date, tz: &str) -> Result<DayTimeline> {
        let tz = zone_of(tz, &self.zone())?;
        let settings = self.health_settings()?;
        let (start, end) = day_bounds(date, date, &tz);
        let (first, last) = report::utc_span(date, date);
        let rank = ranker(&settings, Metric::SleepStage);
        in_series(self, |health, key| {
            let between =
                |metric: Metric| samples_between(health, &series_hash(key, metric), start, end);
            let glucose = between(Metric::BloodGlucose)?;
            let mut insulin = between(Metric::InsulinBasal)?;
            insulin.extend(between(Metric::InsulinBolus)?);
            insulin.sort_by_key(|p| p.start);
            let heart = series_hash(key, Metric::HeartRate);
            let summaries = health.series_summaries(&heart, first, last)?;
            let heart_rate = report::bucket_series(
                Metric::HeartRate,
                &summaries,
                date,
                date,
                &tz,
                BucketSize::QuarterHour,
                Stat::Mean,
            );
            // Last night's stages begin the evening before.
            let stages = health.series_days(
                &series_hash(key, Metric::SleepStage),
                report::utc_span(minus_days(date, 1), date).0,
                last,
            )?;
            let sleep = sleep::segments(&stages, &*rank)
                .into_iter()
                .filter(|s| s.end > start && s.start < end)
                .collect();
            Ok(DayTimeline {
                date,
                glucose,
                heart_rate,
                meals: health.meals(start, end)?,
                doses: super::care::shown(health.doses(start, end, None)?),
                insulin,
                workouts: shown(health.workouts(start, end)?),
                sleep,
            })
        })
    }

    /// The Today screen. A care method that answers `Unsupported` (a
    /// backend without medications, say) leaves its part empty rather than
    /// failing the whole screen.
    ///
    /// A source is stale when it is a connection that sends by itself
    /// ([`HealthSource::arrives_unasked`]: this app's own
    /// phone build reading Apple Health or Health Connect, or a connector
    /// fetching on a timer) that is not
    /// paused, has been heard from, and has not been for `stale_hours`; 0
    /// never warns. A connection never heard from is not stale, only not set
    /// up yet, and a paused one is quiet on purpose -- as a phone's is once
    /// Health is turned off on it. Tests coming due are those of conditions
    /// not resolved, overdue or due within 30 days, each test once.
    pub fn health_today(&self, date: Date, tz: &str) -> Result<HealthDay> {
        let zone = zone_of(tz, &self.zone())?;
        let settings = self.health_settings()?;
        let (start, end) = day_bounds(date, date, &zone);

        let activity = activity_between(self, date, date, &zone)?
            .into_iter()
            .find(|d| d.date == date)
            .unwrap_or_else(|| empty_activity(date));
        let night =
            sleep_between(self, date, date, &zone, &settings)?.into_iter().find(|n| n.date == date);
        let latest = latest_before(self, TODAY_METRICS, end)?;
        let nutrition = or_nothing(self.health_nutrition(date, date, tz))?
            .into_iter()
            .find(|n| n.date == date)
            .unwrap_or_else(|| empty_nutrition(date));
        let workouts = self.with_health(|h| h.workouts(start, end).map(shown))?;
        let glucose = Some(glucose_between(self, date, date, &zone)?).filter(|g| g.readings > 0);

        let conditions = or_nothing(self.list_conditions())?;
        let labs_due = if conditions.is_empty() {
            Vec::new()
        } else {
            let labs = or_nothing(self.list_labs(None))?;
            let medications = or_nothing(self.list_medications())?;
            due_soon(&conditions, &labs, &medications, date)
        };

        let stale_sources: Vec<HealthSource> = if settings.stale_hours > 0 {
            let cutoff = Timestamp::now()
                .checked_sub(SignedDuration::from_hours(i64::from(settings.stale_hours)))
                .unwrap_or(Timestamp::MIN);
            self.health_sources()?
                .into_iter()
                .filter(|s| s.arrives_unasked() && !s.paused)
                .filter(|s| s.heard_at().is_some_and(|heard| heard < cutoff))
                .collect()
        } else {
            Vec::new()
        };

        Ok(HealthDay {
            date,
            activity,
            goals: settings.goals,
            sleep: night,
            latest,
            doses_due: or_nothing(self.doses_due(date, tz))?,
            nutrition,
            workouts,
            glucose,
            alerts: or_nothing(self.medication_alerts(date, date, tz))?,
            labs_due,
            stale_sources,
        })
    }

    // ---- trackers -------------------------------------------------------

    /// Readings for trackers with a [`TrackerSource::Health`] source: each
    /// metric's day under the tracker's stat, an `InRange` share as a
    /// percentage.
    ///
    /// Counted in this computer's time zone, as every derived reading is,
    /// and only over the last 800 days up to today: a tracker may ask about
    /// a window open at both ends, and there is nothing before that to read.
    pub(crate) fn health_tracker_days(
        &self,
        trackers: &[&Tracker],
        window: PurposeWindow,
    ) -> Result<Vec<TrackerDay>> {
        let tz = self.zone();
        let today = Timestamp::now().to_zoned(tz.clone()).date();
        let to = window.to.min(today);
        let from = window.from.max(minus_days(to, MAX_RANGE_DAYS - 1));
        if from > to {
            return Ok(Vec::new());
        }
        let (first, last) = report::utc_span(from, to);
        in_series(self, |health, key| {
            let mut held: HashMap<Metric, Vec<SeriesSummary>> = HashMap::new();
            let mut out = Vec::new();
            for tracker in trackers {
                let TrackerSource::Health { metric, stat } = &tracker.source else { continue };
                let stat = report::resolve_stat(*metric, *stat);
                if !held.contains_key(metric) {
                    let series = series_hash(key, *metric);
                    held.insert(*metric, health.series_summaries(&series, first, last)?);
                }
                let share = matches!(stat, Stat::InRange { .. });
                let daily = report::daily_values(*metric, &held[metric], from, to, &tz, stat);
                for (date, value) in daily {
                    let value = if share { value * 100.0 } else { value };
                    if value.is_finite() {
                        out.push(TrackerDay {
                            tracker_id: tracker.id,
                            date,
                            count: 1,
                            sum: value,
                            max: value,
                            first_at: None,
                            last_at: None,
                        });
                    }
                }
            }
            Ok(out)
        })
    }
}

// ---- reading ---------------------------------------------------------------

/// Run `f` against the health store and this vault's series key under one
/// read.
pub(super) fn in_series<T>(
    vault: &Vault,
    f: impl FnOnce(&dyn HealthStore, &SecretKey) -> Result<T>,
) -> Result<T> {
    vault.read(|u| {
        let key = u.subkey(HEALTH_KEY_LABEL);
        let health = u.health()?;
        f(health, &key)
    })
}

fn plain_points(daily: &BTreeMap<Date, f64>) -> Vec<TrendPoint> {
    daily
        .iter()
        .map(|(date, value)| TrendPoint { date: *date, value: *value, reference: None })
        .collect()
}

/// Each day from `from` on with the trailing mean over `window` days ending
/// on it. `daily` holds the `window - 1` days before `from` too.
fn with_trailing_mean(daily: &BTreeMap<Date, f64>, window: i64, from: Date) -> Vec<TrendPoint> {
    daily
        .range(from..)
        .map(|(date, value)| {
            let start = minus_days(*date, window - 1);
            let values: Vec<f64> = daily.range(start..=*date).map(|(_, v)| *v).collect();
            let mean = values.iter().sum::<f64>() / values.len() as f64;
            TrendPoint { date: *date, value: *value, reference: Some(mean) }
        })
        .collect()
}

/// Activity days `from..=to` from each activity metric's day and the
/// workouts in the range.
fn activity_between(
    vault: &Vault,
    from: Date,
    to: Date,
    tz: &TimeZone,
) -> Result<Vec<ActivityDay>> {
    let (start, end) = day_bounds(from, to, tz);
    let (first, last) = report::utc_span(from, to);
    in_series(vault, |health, key| {
        let mut daily = BTreeMap::new();
        for &metric in ACTIVITY_METRICS {
            let summaries = health.series_summaries(&series_hash(key, metric), first, last)?;
            let stat = report::resolve_stat(metric, Stat::Auto);
            daily.insert(metric, report::daily_values(metric, &summaries, from, to, tz, stat));
        }
        let workouts = shown(health.workouts(start, end)?);
        Ok(report::activity_days(&daily, &workouts, from, to, tz))
    })
}

/// Nights ending on `from..=to`. Seven nights before `from` are read too,
/// so every night returned has the nights before it to be scored for
/// regularity against; the score's `recent` is those nights, not including
/// the one being scored. Only the nights returned have their heart rate,
/// HRV and breathing read, which are the large reads.
fn sleep_between(
    vault: &Vault,
    from: Date,
    to: Date,
    tz: &TimeZone,
    settings: &HealthSettings,
) -> Result<Vec<SleepNight>> {
    let early = minus_days(from, SCORE_NIGHTS as i64);
    let rank = ranker(settings, Metric::SleepStage);
    in_series(vault, |health, key| {
        // A night ending on `early` began the evening before it.
        let (first, last) = report::utc_span(minus_days(early, 1), to);
        let stages = health.series_days(&series_hash(key, Metric::SleepStage), first, last)?;
        let segments = sleep::segments(&stages, &*rank);
        let mut nights = sleep::nights(&segments, early, to, tz);
        for i in 0..nights.len() {
            let recent = &nights[i.saturating_sub(SCORE_NIGHTS)..i];
            let (value, parts) = sleep::score(&nights[i], settings.goals.sleep_hours, recent);
            if !parts.is_empty() {
                nights[i].score = Some(value);
                nights[i].score_parts = parts;
            }
        }
        nights.retain(|n| n.date >= from);
        for night in &mut nights {
            let (Some(start), Some(end)) = (night.sleep_start, night.sleep_end) else { continue };
            let read =
                |metric: Metric| samples_between(health, &series_hash(key, metric), start, end);
            let heart_rate = read(Metric::HeartRate)?;
            let hrv = read(Metric::HeartRateVariability)?;
            let breathing = read(Metric::RespiratoryRate)?;
            sleep::enrich(night, &heart_rate, &hrv, &breathing);
        }
        Ok(nights)
    })
}

fn glucose_between(vault: &Vault, from: Date, to: Date, tz: &TimeZone) -> Result<GlucoseReport> {
    let (start, end) = day_bounds(from, to, tz);
    let readings = in_series(vault, |health, key| {
        samples_between(health, &series_hash(key, Metric::BloodGlucose), start, end)
    })?;
    Ok(glucose::report(&readings, from, to, tz))
}

/// The latest sample of each metric starting before `end`, with the value a
/// month before it.
pub(super) fn latest_before(
    vault: &Vault,
    metrics: &[Metric],
    end: Timestamp,
) -> Result<Vec<Latest>> {
    in_series(vault, |health, key| {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for &metric in metrics {
            if !seen.insert(metric) {
                continue;
            }
            let series = series_hash(key, metric);
            let Some(point) = latest_sample(health, &series, end)? else { continue };
            let back = point
                .start
                .checked_sub(SignedDuration::from_hours(TREND_DAYS * 24))
                .unwrap_or(Timestamp::MIN);
            let previous = latest_sample(health, &series, back)?.map(|p| p.value);
            out.push(Latest {
                metric,
                value: point.value,
                at: point.start,
                source: point.source,
                previous,
            });
        }
        Ok(out)
    })
}

/// The latest sample of each metric filed under `source` starting in
/// `floor..end`, with that source's value a month before it. Like
/// [`latest_before`], but only one source's and bounded so a series with
/// years of another source's readings is not walked to the beginning.
pub(in crate::vault::health) fn latest_before_from(
    vault: &Vault,
    metrics: &[Metric],
    end: Timestamp,
    floor: Timestamp,
    source: &str,
) -> Result<Vec<Latest>> {
    in_series(vault, |health, key| {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for &metric in metrics {
            if !seen.insert(metric) {
                continue;
            }
            let series = series_hash(key, metric);
            let Some(point) = latest_sample_from(health, &series, end, floor, source)? else {
                continue;
            };
            let back = point
                .start
                .checked_sub(SignedDuration::from_hours(TREND_DAYS * 24))
                .unwrap_or(Timestamp::MIN);
            let previous =
                latest_sample_from(health, &series, back, floor, source)?.map(|p| p.value);
            out.push(Latest {
                metric,
                value: point.value,
                at: point.start,
                source: point.source,
                previous,
            });
        }
        Ok(out)
    })
}

/// Every sample of a series in `from..to`, looking back as far as a sample
/// may last before `from` for one that began earlier and was still going.
pub(super) fn samples_between(
    health: &dyn HealthStore,
    series: &str,
    from: Timestamp,
    to: Timestamp,
) -> Result<Vec<SamplePoint>> {
    if to <= from {
        return Ok(Vec::new());
    }
    let first = utc_day(from.as_second().saturating_sub(MAX_SAMPLE_SECS));
    let last = utc_day(to.as_second().saturating_sub(1));
    let held = health.series_days(series, first, last)?;
    Ok(report::raw_points(&held, from, to))
}

/// The last sample of a series that starts before `end`.
pub(super) fn latest_sample(
    health: &dyn HealthStore,
    series: &str,
    end: Timestamp,
) -> Result<Option<SamplePoint>> {
    let mut on = utc_day(end.as_second().saturating_sub(1));
    // The day `end` falls in can hold samples that start after it, and a day
    // can be left with only tombstones, so the answer may be earlier. Each
    // step goes back at least a day, so this ends.
    loop {
        let Some(held) = health.latest_series_day(series, on)? else { return Ok(None) };
        if let Some(found) = points(&held).into_iter().rev().find(|p| p.start < end) {
            return Ok(Some(found));
        }
        let Some(before) = held.day.map(|d| minus_days(d, 1)) else { return Ok(None) };
        on = before;
    }
}

/// The last sample of a series filed under `source` that starts in
/// `floor..end`. Stops walking back once a day before `floor` is reached, so
/// a scan source does not walk through years of another source's readings.
fn latest_sample_from(
    health: &dyn HealthStore,
    series: &str,
    end: Timestamp,
    floor: Timestamp,
    source: &str,
) -> Result<Option<SamplePoint>> {
    if end <= floor {
        return Ok(None);
    }
    let first_day = utc_day(floor.as_second());
    let mut on = utc_day(end.as_second().saturating_sub(1));
    // The day `end` falls in can hold samples that start after it, and a day
    // can be left with only tombstones, so the answer may be earlier. Each
    // step goes back at least a day, and the floor ends the walk.
    loop {
        if on < first_day {
            return Ok(None);
        }
        let Some(held) = health.latest_series_day(series, on)? else { return Ok(None) };
        if held.day.is_some_and(|day| day < first_day) {
            return Ok(None);
        }
        if let Some(found) = points(&held)
            .into_iter()
            .rev()
            .find(|p| p.start < end && p.start >= floor && same_source_name(&p.source, source))
        {
            return Ok(Some(found));
        }
        let Some(before) = held.day.map(|d| minus_days(d, 1)) else { return Ok(None) };
        on = before;
    }
}

/// A care method's answer, or nothing if this backend does not keep care
/// records: Today draws without them.
fn or_nothing<T: Default>(answer: Result<T>) -> Result<T> {
    match answer {
        Err(Error::Unsupported(_)) => Ok(T::default()),
        other => other,
    }
}

/// The workouts a person has not deleted.
pub(super) fn shown(mut workouts: Vec<Workout>) -> Vec<Workout> {
    workouts.retain(|w| !w.hidden);
    workouts
}

fn empty_activity(date: Date) -> ActivityDay {
    ActivityDay {
        date,
        active_kcal: 0.0,
        exercise_min: 0.0,
        stand_hours: 0.0,
        steps: 0.0,
        distance_m: 0.0,
        flights: 0.0,
        resting_hr: None,
        hrv_ms: None,
        workouts: 0,
    }
}

fn empty_nutrition(date: Date) -> NutritionDay {
    NutritionDay {
        date,
        logged: Nutrients::default(),
        imported: Nutrients::default(),
        meals: 0,
        unfilled: 0,
        items: 0,
        items_with_micros: 0,
        supplements: Nutrients::default(),
        supplement_doses: 0,
    }
}

/// The tests of `conditions` (those not resolved) that are overdue or due
/// by `today` plus 30 days, soonest first, each test once.
fn due_soon(
    conditions: &[Condition],
    labs: &[LabResult],
    medications: &[Medication],
    today: Date,
) -> Vec<LabDue> {
    let horizon = plus_days(today, LABS_HORIZON_DAYS);
    let mut due: Vec<LabDue> = conditions
        .iter()
        .filter(|c| c.status != ConditionStatus::Resolved)
        .flat_map(|c| templates::labs_due(&c.plan, labs, medications, today))
        .filter(|l| l.overdue || l.due.is_some_and(|d| d <= horizon))
        .collect();
    due.sort_by_key(|l| (l.due.is_none(), l.due));
    let mut seen = HashSet::new();
    due.retain(|l| seen.insert(l.schedule.code.clone()));
    due
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_care_method_that_is_unsupported_leaves_nothing_where_any_other_error_stays() {
        let none: Result<Vec<u8>> = Err(Error::Unsupported("health"));
        assert!(or_nothing(none).unwrap().is_empty());
        let broken: Result<Vec<u8>> = Err(Error::Invalid("no".into()));
        assert_eq!(or_nothing(broken).unwrap_err().code(), "invalid");
    }
}
