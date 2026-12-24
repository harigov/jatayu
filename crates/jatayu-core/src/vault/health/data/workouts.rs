//! Workouts and what is worked out from them.

use super::*;
use crate::error::Result;
use crate::health::{
    HEALTH_KEY_LABEL, MAX_RANGE_DAYS, Metric, RoutePoint, TrainingSummary, Workout, WorkoutDetail,
    WorkoutZones, training,
};
use crate::id::WorkoutId;
use crate::record::RecordKind;
use crate::vault::Vault;
use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp};

impl Vault {
    /// Every metric with anything stored: its first and last day and how
    /// many days, in catalogue order. For the export and the Vitals list.
    pub fn health_extents(&self) -> Result<Vec<(Metric, Date, Date, u64)>> {
        in_series(self, |health, key| {
            let held = health.series_extents()?;
            // The store knows series by hash only; hashing every metric is
            // how a hash is turned back into one.
            Ok(Metric::ALL
                .iter()
                .filter_map(|&metric| {
                    let series = series_hash(key, metric);
                    held.iter()
                        .find(|e| e.series == series)
                        .map(|e| (metric, e.first, e.last, e.days))
                })
                .collect())
        })
    }

    // ---- reports --------------------------------------------------------

    /// Every workout a person has not deleted, for training records and
    /// load that look back further than one list call.
    pub fn all_workouts(&self) -> Result<Vec<Workout>> {
        let from = Timestamp::from_second(-2_000_000_000).unwrap_or(Timestamp::MIN);
        let to = Timestamp::from_second(4_000_000_000).unwrap_or(Timestamp::MAX);
        self.with_health(|h| h.workouts(from, to).map(shown))
    }

    /// Training volume, freshness, records, load and the sessions with
    /// exercises over local dates `from..=to`.
    pub fn training_summary(&self, from: Date, to: Date) -> Result<TrainingSummary> {
        range_days(from, to)?;
        let zone = zone_of("", &self.zone())?;
        let (start, end) = day_bounds(from, to, &zone);
        let end_inclusive = end.checked_sub(SignedDuration::from_micros(1)).unwrap_or(end);
        let settings = self.health_settings()?;
        let all = self.all_workouts()?;
        let volume =
            training::muscle_volume_with_own(&all, start, end_inclusive, &settings.exercises);
        let now = Timestamp::now();
        let today = now.to_zoned(zone.clone()).date();
        let freshness = training::muscle_freshness_with_own(&all, now, &settings.exercises);
        let mut records = training::records(&all);
        records.truncate(10);
        let age = settings.profile.age_on(today);
        let resting_hr = self
            .health_latest(&[Metric::RestingHeartRate], today)?
            .into_iter()
            .next()
            .map(|l| l.value);
        let load = training::training_load(&all, today, age, resting_hr);
        let mut sessions: Vec<Workout> = all
            .iter()
            .filter(|w| !w.exercises.is_empty() && w.start >= start && w.start < end)
            .cloned()
            .collect();
        sessions.sort_by_key(|s| std::cmp::Reverse(s.start));
        Ok(TrainingSummary { volume, freshness, records, load, sessions })
    }

    /// Each day's training load over local dates `from..=to`, oldest first.
    pub(super) fn daily_training_load(&self, from: Date, to: Date) -> Result<Vec<(Date, f64)>> {
        let zone = zone_of("", &self.zone())?;
        // A day either side: a workout's day is its own local date.
        let (start, end) = day_bounds(minus_days(from, 1), to.tomorrow().unwrap_or(to), &zone);
        let workouts = self.with_health(|h| h.workouts(start, end).map(shown))?;
        let settings = self.health_settings()?;
        let age = settings.profile.age_on(to);
        let resting_hr = self
            .health_latest(&[Metric::RestingHeartRate], to)?
            .into_iter()
            .next()
            .map(|l| l.value);
        Ok(training::daily_loads(&workouts, from, to, age, resting_hr))
    }

    /// The heart-rate zones of one workout, in minutes, and the maximum
    /// heart rate they were measured against.
    pub fn workout_zones(&self, id: WorkoutId) -> Result<WorkoutZones> {
        let detail = self.workout_detail(id)?;
        let zone = zone_of("", &self.zone())?;
        let now = Timestamp::now();
        let today = now.to_zoned(zone).date();
        let settings = self.health_settings()?;
        let age = settings.profile.age_on(today);
        let max_hr = match age {
            Some(age) => training::max_heart_rate(Some(age), &[], today),
            None => {
                let all = self.all_workouts()?;
                training::max_heart_rate(None, &all, today)
            }
        };
        let minutes = training::hr_zones(
            &detail.heart_rate,
            detail.workout.start,
            detail.workout.end,
            max_hr,
        );
        Ok(WorkoutZones { max_hr, minutes })
    }

    // ---- workouts -------------------------------------------------------

    /// The workouts overlapping `from..to`, in start order, without any a
    /// person deleted.
    pub fn list_workouts(&self, from: Timestamp, to: Timestamp) -> Result<Vec<Workout>> {
        check_instants(from, to, MAX_RANGE_DAYS)?;
        self.with_health(|h| h.workouts(from, to).map(shown))
    }

    /// A workout with the heart rate sampled while it lasted and its route.
    /// A route that cannot be read -- its blob swept, or damaged -- leaves
    /// the map empty rather than failing the screen.
    pub fn workout_detail(&self, id: WorkoutId) -> Result<WorkoutDetail> {
        self.read(|u| {
            let key = u.subkey(HEALTH_KEY_LABEL);
            let health = u.health()?;
            let workout = health.get_workout(id)?;
            let series = series_hash(&key, Metric::HeartRate);
            let heart_rate = samples_between(health, &series, workout.start, workout.end)?;
            let route = workout
                .route
                .and_then(|blob| u.store.get_blob(blob).ok())
                .and_then(|bytes| serde_json::from_slice::<Vec<RoutePoint>>(&bytes).ok())
                .unwrap_or_default();
            Ok(WorkoutDetail { workout, heart_rate, route })
        })
    }

    /// Delete a workout. One a source brought is only hidden: its row stays,
    /// so that the same workout arriving again still matches by key and is not
    /// brought back (the watch never says it was deleted). One typed in here
    /// goes for real.
    ///
    /// Only the one that goes for real is kept in Recently deleted; a hidden
    /// one is already a row that stays.
    pub fn delete_workout(&self, id: WorkoutId) -> Result<()> {
        self.writable()?;
        if let Ok(held) = self.with_health(|h| h.get_workout(id))
            && held.source_id.is_none()
            && held.external_id.is_empty()
        {
            let title = if held.name.trim().is_empty() {
                crate::vault::trash::untitled(crate::trash::TrashKind::Workout)
            } else {
                held.name.clone()
            };
            self.keep_deleted(
                id.to_string(),
                title,
                Some(held.start.to_string()),
                crate::trash::Trashed::Workout(crate::trash::health::TrashedWorkout {
                    workout: held,
                }),
            )?;
        }
        let now = Timestamp::now();
        self.write_in(&self.gates.health, |u| {
            let health = u.health()?;
            let held = health.get_workout(id)?;
            if held.source_id.is_none() && held.external_id.is_empty() {
                return health.delete_workout(id);
            }
            if held.hidden {
                return Ok(());
            }
            health.put_workouts(&[Workout { hidden: true, updated_at: now, ..held }])
        })?;
        self.wrote(RecordKind::Workout, id);
        Ok(())
    }

    /// Put a deleted workout back, as it was, under its own id.
    pub(in crate::vault) fn restore_workout(
        &self,
        kept: crate::trash::health::TrashedWorkout,
    ) -> Result<()> {
        self.writable()?;
        self.write_in(&self.gates.health, |u| {
            u.health()?.put_workouts(std::slice::from_ref(&kept.workout))
        })?;
        self.wrote(RecordKind::Workout, kept.workout.id);
        Ok(())
    }
}
