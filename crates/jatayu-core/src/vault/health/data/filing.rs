//! Filing samples and workouts that arrive into what is already held.

use super::*;
use crate::crypto::SecretKey;
use crate::error::{Error, Result};
use crate::health::chunk::{Incoming, by_day, merge, ranker, remove, summarize, utc_day, withdraw};
use crate::health::{
    Activity, ExerciseLog, HealthIngestReport, HealthProfile, HealthSettings, MAX_SAMPLE_SECS,
    Metric, RawSample, RawWorkout, RoutePoint, RoutineItem, SCAN_SOURCE, SamplePoint, SeriesDay,
    TrainingRoutine, WorkSet, Workout, units,
};
use crate::id::{BlobId, HealthSourceId, WorkoutId};
use crate::store::JournalStore;
use crate::store::health::{HealthStore, SeriesRow};
use crate::vault::Vault;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use std::collections::{BTreeMap, BTreeSet, HashMap};

// ---- filing samples ---------------------------------------------------------

/// Samples on their way in: made canonical, checked, grouped by metric, with
/// a tally of what was refused, who sent them, and when.
pub(super) struct Intake {
    /// The name a sample with none is filed under: the connection's own.
    fallback: String,
    pub(super) by_metric: BTreeMap<Metric, Vec<Incoming>>,
    pub(super) devices: BTreeSet<String>,
    pub(super) rejected: u64,
    pub(super) first: Option<Timestamp>,
    pub(super) last: Option<Timestamp>,
}

impl Intake {
    pub(super) fn new(fallback: &str) -> Self {
        Self {
            fallback: capped(fallback, MAX_NAME),
            by_metric: BTreeMap::new(),
            devices: BTreeSet::new(),
            rejected: 0,
            first: None,
            last: None,
        }
    }

    /// Take one sample, or count it rejected. True when taken.
    pub(super) fn take(&mut self, raw: &RawSample) -> bool {
        let Some(sample) = self.as_filed(raw) else {
            self.rejected += 1;
            return false;
        };
        self.note(raw.start);
        self.note(raw.end);
        self.devices.insert(sample.source.clone());
        self.by_metric.entry(raw.metric).or_default().push(sample);
        true
    }

    /// `raw` as it would be filed -- canonical, under the name of the app or
    /// device that sent it or else the connection's -- without taking it or
    /// counting anything: `None` for one that would be refused. How a
    /// reading taken back is matched with the sample it was filed as.
    pub(super) fn as_filed(&self, raw: &RawSample) -> Option<Incoming> {
        let (value, secs) = canonical(raw)?;
        let source = match capped(&raw.source, MAX_NAME) {
            name if name.is_empty() => self.fallback.clone(),
            name => name,
        };
        Some(Incoming {
            start: raw.start.as_second(),
            secs,
            value,
            source,
            offset_min: raw.offset_min,
        })
    }

    /// Something arrived that happened at `at`.
    pub(super) fn note(&mut self, at: Timestamp) {
        self.first = Some(self.first.map_or(at, |first| first.min(at)));
        self.last = Some(self.last.map_or(at, |last| last.max(at)));
    }

    /// A device or app named something it sent besides samples.
    pub(super) fn device(&mut self, name: &str) {
        let name = capped(name, MAX_NAME);
        if !name.is_empty() {
            self.devices.insert(name);
        }
    }
}

/// A sample's value in its metric's canonical unit and its length in
/// seconds, or `None` if it is not one the vault will keep: a unit the
/// metric cannot be in, a value outside what the metric can plausibly be
/// (a sensor glitch or a unit mix-up), an end before its start, or a
/// duration past [`MAX_SAMPLE_SECS`].
fn canonical(raw: &RawSample) -> Option<(f64, u32)> {
    let info = raw.metric.info();
    let value = units::to_canonical(raw.metric, raw.value, &raw.unit)?;
    if !value.is_finite() || value < info.min || value > info.max || raw.end < raw.start {
        return None;
    }
    let secs = raw.end.as_second().checked_sub(raw.start.as_second())?;
    if secs > MAX_SAMPLE_SECS {
        return None;
    }
    Some((value, u32::try_from(secs).ok()?))
}

/// File a body scan's readings through [`Intake`] and [`file_samples`],
/// under [`SCAN_SOURCE`]. Called inside the write that saves or accepts the
/// lab results they follow, so the two land together.
pub(in crate::vault::health) fn file_scan_samples(
    health: &dyn HealthStore,
    key: &SecretKey,
    settings: &HealthSettings,
    samples: Vec<RawSample>,
) -> Result<()> {
    let mut intake = Intake::new(SCAN_SOURCE);
    for sample in &samples {
        if !intake.take(sample) {
            return Err(Error::Invalid(
                "that body scan reading is outside what can be measured".into(),
            ));
        }
    }
    file_samples(health, key, settings, intake.by_metric, BTreeMap::new())?;
    Ok(())
}

/// Remove every body-scan reading of `metric` filed under `day`, inside a
/// write that already holds the health gate, and answer how many went. A
/// reading is filed under the day it was taken where it was taken: its
/// start moved by the offset it was filed with, so the zone it is looked
/// for in now does not matter.
pub(in crate::vault::health) fn remove_scan_samples(
    health: &dyn HealthStore,
    key: &SecretKey,
    settings: &HealthSettings,
    metric: Metric,
    day: Date,
) -> Result<u64> {
    // Any zone's day lies within the UTC day before it to the one after.
    let (from, to) = day_bounds(minus_days(day, 1), day.tomorrow().unwrap_or(day), &TimeZone::UTC);
    rewrite_days(health, key, settings, metric, from, to, |held| remove_scan_day(held, day))
}

/// Let `take` remove what it will from each of `metric`'s days in
/// `from..to`, and rebuild the summary of every day it took from, deleting
/// a day left with neither samples nor tombstones. Answers how many samples
/// went.
pub(super) fn rewrite_days(
    health: &dyn HealthStore,
    key: &SecretKey,
    settings: &HealthSettings,
    metric: Metric,
    from: Timestamp,
    to: Timestamp,
    mut take: impl FnMut(&mut SeriesDay) -> u64,
) -> Result<u64> {
    if to <= from {
        return Ok(0);
    }
    let rank = ranker(settings, metric);
    let series = series_hash(key, metric);
    let first = utc_day(from.as_second());
    let last = utc_day(to.as_second() - 1);
    let mut rows = Vec::new();
    let mut emptied = Vec::new();
    let mut removed = 0u64;
    for mut held in health.series_days(&series, first, last)? {
        let Some(day) = held.day else { continue };
        let gone = take(&mut held);
        if gone == 0 {
            continue;
        }
        removed += gone;
        // A day with no samples left but tombstones keeps its row: the
        // tombstones are what stop the next push bringing them back.
        if held.samples.is_empty() && held.tombstones.is_empty() {
            emptied.push(day);
        } else {
            let summary = summarize(&held, metric, &*rank);
            rows.push(SeriesRow { series: series.clone(), day, data: held, summary });
        }
    }
    if !rows.is_empty() {
        health.put_series(&rows)?;
    }
    for day in emptied {
        health.delete_series(&series, day, day)?;
    }
    Ok(removed)
}

/// Remove samples starting in `from..to` (only `source`'s when given),
/// leaving no tombstone for a body scan's readings. Scan readings are filed
/// here from a document and are never pushed again by a device, so a value
/// corrected and then corrected back must be able to be filed again; without
/// this a tombstone would bury it. Everything else goes through [`remove`],
/// which leaves none for samples typed in here and one for a device's.
pub(super) fn remove_samples(
    day: &mut SeriesDay,
    from: Timestamp,
    to: Timestamp,
    source: Option<&str>,
) -> u64 {
    let range = from.as_second()..to.as_second();
    let mut removed = 0u64;
    if source.is_none_or(|name| same_source_name(name, SCAN_SOURCE)) {
        let before = day.samples.len();
        let sources = &day.sources;
        day.samples.retain(|s| {
            let in_range = range.contains(&s.start);
            let is_scan = sources
                .get(usize::from(s.source))
                .is_some_and(|held| same_source_name(held, SCAN_SOURCE));
            !(in_range && is_scan)
        });
        removed += (before - day.samples.len()) as u64;
    }
    removed + remove(day, from.as_second(), to.as_second(), source)
}

/// Remove the body-scan samples filed under `day`, leaving no tombstone
/// (see [`remove_samples`]).
fn remove_scan_day(held: &mut SeriesDay, day: Date) -> u64 {
    let before = held.samples.len();
    let sources = &held.sources;
    held.samples.retain(|s| {
        let local = utc_day(s.start + i64::from(s.offset_min) * 60);
        let is_scan = sources
            .get(usize::from(s.source))
            .is_some_and(|name| same_source_name(name, SCAN_SOURCE));
        !(is_scan && local == day)
    });
    (before - held.samples.len()) as u64
}

/// Whether two source names are the same source: the same name, without
/// regard to case or surrounding space.
pub(super) fn same_source_name(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// What [`file_samples`] did, in samples.
pub(super) struct Filed {
    pub(super) added: u64,
    /// Already held: the same reading, from whichever source.
    pub(super) duplicate: u64,
    /// Taken back and gone.
    pub(super) withdrawn: u64,
}

/// Take `withdrawn` out of their series days and merge `incoming` into
/// theirs -- each day loaded once, or new -- rebuild the summary of every
/// day that changed, and write those days in one batch or not at all. A day
/// left with neither samples nor tombstones is deleted instead, as
/// [`Vault::delete_health_samples`] deletes one. A day that changed nothing
/// is not rewritten, so a repeated import costs reads only.
///
/// What is taken back goes first: a record changed on the phone whose old
/// and new readings share some -- a heart-rate series with one sample put
/// right -- sends the shared ones both ways, and they are withdrawn, then
/// filed again, rather than lost.
pub(super) fn file_samples(
    health: &dyn HealthStore,
    key: &SecretKey,
    settings: &HealthSettings,
    incoming: BTreeMap<Metric, Vec<Incoming>>,
    withdrawn: BTreeMap<Metric, Vec<Incoming>>,
) -> Result<Filed> {
    let mut rows = Vec::new();
    let mut emptied = Vec::new();
    let mut filed = Filed { added: 0, duplicate: 0, withdrawn: 0 };
    for (metric, (incoming, withdrawn)) in paired(incoming, withdrawn) {
        let series = series_hash(key, metric);
        let rank = ranker(settings, metric);
        for (day, (incoming, withdrawn)) in paired(by_day(incoming), by_day(withdrawn)) {
            let mut held =
                health.series_days(&series, day, day)?.into_iter().next().unwrap_or_default();
            held.metric = Some(metric);
            held.day = Some(day);
            let gone = withdraw(&mut held, &withdrawn);
            let outcome = merge(&mut held, &incoming);
            filed.withdrawn += gone;
            filed.added += outcome.added;
            filed.duplicate += outcome.duplicate;
            // Written when anything was taken out or added, and when neither
            // was but a held instant was given its interval: the summary's
            // quarter hours are spread by it.
            if gone == 0 && outcome.added == 0 && !outcome.lengthened {
                continue;
            }
            if held.samples.is_empty() && held.tombstones.is_empty() {
                emptied.push((series.clone(), day));
            } else {
                let summary = summarize(&held, metric, &*rank);
                rows.push(SeriesRow { series: series.clone(), day, data: held, summary });
            }
        }
    }
    if !rows.is_empty() {
        health.put_series(&rows)?;
    }
    for (series, day) in emptied {
        health.delete_series(&series, day, day)?;
    }
    Ok(filed)
}

/// Two maps over the same keys as one, each key with what each map had
/// under it (nothing, where one had nothing): the samples to file and to
/// take back, by metric or by day.
fn paired<K: Ord>(
    first: BTreeMap<K, Vec<Incoming>>,
    second: BTreeMap<K, Vec<Incoming>>,
) -> BTreeMap<K, (Vec<Incoming>, Vec<Incoming>)> {
    let mut out: BTreeMap<K, (Vec<Incoming>, Vec<Incoming>)> = BTreeMap::new();
    for (key, samples) in first {
        out.entry(key).or_default().0 = samples;
    }
    for (key, samples) in second {
        out.entry(key).or_default().1 = samples;
    }
    out
}

// ---- filing workouts --------------------------------------------------------

/// What an ingest holds while it files workouts: the stores, the key, who
/// sent them and when.
pub(super) struct Filing<'a> {
    pub(super) store: &'a dyn JournalStore,
    pub(super) health: &'a dyn HealthStore,
    pub(super) key: &'a SecretKey,
    pub(super) source: HealthSourceId,
    pub(super) now: Timestamp,
}

/// What filing a batch's workouts wrote.
pub(super) struct FiledWorkouts {
    /// Every workout written or taken away.
    pub touched: Vec<WorkoutId>,
    /// The logged workouts that went onto a source's record of the same hour,
    /// and which.
    pub moved: HashMap<WorkoutId, WorkoutId>,
}

impl Filing<'_> {
    /// Upsert workouts by key. A workout already held has the source's
    /// fields rewritten (and is counted updated only if one changed); a new
    /// one gets a fresh id; one a person deleted (`hidden`) is left as it is.
    /// The heart rate a workout carries is ignored -- see
    /// [`Vault::ingest_health`] -- and its times and source join the
    /// intake's tally. A workout whose end is before its start is counted in
    /// `skipped`. A route is sealed into the blob store only for a workout
    /// that has none yet, so a re-push never rewrites a blob.
    pub(super) fn workouts(
        &self,
        workouts: Vec<RawWorkout>,
        intake: &mut Intake,
        tally: &mut HealthIngestReport,
    ) -> Result<FiledWorkouts> {
        let mut rows: Vec<Workout> = Vec::new();
        // Where in `rows` each key is, for a workout sent twice in one batch.
        let mut at: HashMap<String, usize> = HashMap::new();
        for raw in workouts {
            if raw.end < raw.start {
                let what = "a workout that ends before it starts".to_string();
                *tally.skipped.entry(what).or_default() += 1;
                continue;
            }
            intake.note(raw.start);
            intake.note(raw.end);
            intake.device(&raw.source);
            let dedupe = workout_key(self.key, raw.activity, raw.start, raw.end);
            if let Some(&i) = at.get(&dedupe) {
                let route = self.route_if(rows[i].route.is_none(), &raw.route)?;
                source_fields(&mut rows[i], &raw, route, self.source);
                continue;
            }
            // Not known by its times, but known by the id its source gave it:
            // the same workout edited where it was recorded -- a session
            // finished later than first written, its kind corrected. Updated in
            // place under its new times, rather than filed as a second one
            // beside it.
            let held = match self.health.workout_by_key(&dedupe)? {
                Some(held) => Some(held),
                None => match self.same_external(&raw)? {
                    Some(held) => Some(held),
                    None => self.before_it_was_told_apart(&raw)?,
                },
            };
            match held {
                // Deleted by a person: the row stays so that this key still
                // matches, and the source does not bring it back.
                Some(held) if held.hidden => {}
                Some(held) if held.key != dedupe => {
                    let route = self.route_if(held.route.is_none(), &raw.route)?;
                    let mut moved = held.clone();
                    moved.activity = raw.activity;
                    moved.start = raw.start;
                    moved.end = raw.end;
                    moved.key = dedupe.clone();
                    source_fields(&mut moved, &raw, route, self.source);
                    moved.updated_at = self.now;
                    at.insert(dedupe, rows.len());
                    rows.push(moved);
                    tally.workouts_updated += 1;
                }
                Some(held) => {
                    let route = self.route_if(held.route.is_none(), &raw.route)?;
                    let mut changed = held.clone();
                    source_fields(&mut changed, &raw, route, self.source);
                    if changed != held {
                        changed.updated_at = self.now;
                        at.insert(dedupe, rows.len());
                        rows.push(changed);
                        tally.workouts_updated += 1;
                    }
                }
                None => {
                    let route = self.route(&raw.route)?;
                    let mut fresh = Workout {
                        id: WorkoutId::new(),
                        activity: raw.activity,
                        name: capped(&raw.name, MAX_NAME),
                        start: raw.start,
                        end: raw.end,
                        offset_min: 0,
                        active_energy_kcal: None,
                        total_energy_kcal: None,
                        distance_m: None,
                        elevation_up_m: None,
                        avg_hr: None,
                        max_hr: None,
                        effort: None,
                        indoor: None,
                        source: String::new(),
                        source_id: Some(self.source),
                        external_id: String::new(),
                        route: None,
                        note: String::new(),
                        exercises: Vec::new(),
                        key: dedupe.clone(),
                        hidden: false,
                        created_at: self.now,
                        updated_at: self.now,
                    };
                    source_fields(&mut fresh, &raw, route, self.source);
                    at.insert(dedupe, rows.len());
                    rows.push(fresh);
                    tally.workouts_added += 1;
                }
            }
        }
        // A session logged here that is the same workout as one from a source
        // is moved onto it, and the logged row goes.
        let mut moved: HashMap<WorkoutId, WorkoutId> = HashMap::new();
        for row in &mut rows {
            if row.source_id.is_none() {
                continue;
            }
            let nearby = self.health.workouts(
                row.start.checked_sub(SignedDuration::from_secs(1)).unwrap_or(row.start),
                row.end.checked_add(SignedDuration::from_secs(1)).unwrap_or(row.end),
            )?;
            for candidate in nearby {
                if candidate.source_id.is_some()
                    || !candidate.external_id.is_empty()
                    || candidate.hidden
                    || moved.contains_key(&candidate.id)
                    || !same_workout(row, &candidate)
                {
                    continue;
                }
                moved.insert(candidate.id, row.id);
                take_in(row, candidate);
                row.updated_at = self.now;
            }
        }
        for id in moved.keys() {
            self.health.delete_workout(*id)?;
        }
        if !rows.is_empty() {
            self.health.put_workouts(&rows)?;
        }
        // The logged rows that went are written too: a window showing one
        // drops it.
        let touched = rows.iter().map(|w| w.id).chain(moved.keys().copied()).collect();
        Ok(FiledWorkouts { touched, moved })
    }

    /// The workout this source filed before under the same external id, when
    /// `raw` carries one: looked for among the source's workouts from two days
    /// either side, which is as far as an edit moves one. A row a person
    /// deleted counts too, so an edit does not bring it back.
    fn same_external(&self, raw: &RawWorkout) -> Result<Option<Workout>> {
        let external = capped(&raw.external_id, MAX_NAME);
        if external.is_empty() {
            return Ok(None);
        }
        let reach = SignedDuration::from_hours(48);
        let (Ok(from), Ok(to)) = (raw.start.checked_sub(reach), raw.end.checked_add(reach)) else {
            return Ok(None);
        };
        Ok(self
            .health
            .workouts(from, to)?
            .into_iter()
            .find(|w| w.source_id == Some(self.source) && w.external_id == external))
    }

    /// Stretching brought by an export before it was an [`Activity`] of its
    /// own, filed as [`Activity::Other`] under Apple's name for it. Its key has
    /// the activity in it, so it is looked for under the old one.
    fn before_it_was_told_apart(&self, raw: &RawWorkout) -> Result<Option<Workout>> {
        if raw.activity != Activity::Flexibility {
            return Ok(None);
        }
        let old = workout_key(self.key, Activity::Other, raw.start, raw.end);
        let held = self.health.workout_by_key(&old)?;
        Ok(held.filter(|w| w.source_id == Some(self.source) && w.name == "Flexibility"))
    }

    /// [`Filing::route`], but only when `wanted`: a workout that already has
    /// its route is not sealed again.
    fn route_if(&self, wanted: bool, route: &[RoutePoint]) -> Result<Option<BlobId>> {
        if wanted { self.route(route) } else { Ok(None) }
    }

    /// A route's points sealed as one blob, as JSON; `None` for a route
    /// with no usable point. A point off the globe is dropped, since the
    /// route is read back as numbers and a non-finite one would not be.
    fn route(&self, route: &[RoutePoint]) -> Result<Option<BlobId>> {
        let points: Vec<RoutePoint> = route
            .iter()
            .filter(|p| {
                p.lat.is_finite()
                    && p.lon.is_finite()
                    && (-90.0..=90.0).contains(&p.lat)
                    && (-180.0..=180.0).contains(&p.lon)
            })
            .map(|p| RoutePoint { alt: p.alt.filter(|a| a.is_finite()), ..*p })
            .collect();
        if points.is_empty() {
            return Ok(None);
        }
        self.store.put_blob(&serde_json::to_vec(&points)?).map(Some)
    }
}

/// Take from `raw` what a source measured. A figure the source did not send
/// this time is kept as it was, so a push without a route does not unmake
/// the route an export brought; a negative or non-finite one is not a
/// measurement. The name, note and activity are the person's and untouched.
fn source_fields(
    workout: &mut Workout,
    raw: &RawWorkout,
    route: Option<BlobId>,
    source: HealthSourceId,
) {
    let measured =
        |new: Option<f64>, held: Option<f64>| new.filter(|v| v.is_finite() && *v >= 0.0).or(held);
    workout.active_energy_kcal = measured(raw.active_energy_kcal, workout.active_energy_kcal);
    workout.total_energy_kcal = measured(raw.total_energy_kcal, workout.total_energy_kcal);
    workout.distance_m = measured(raw.distance_m, workout.distance_m);
    workout.elevation_up_m = measured(raw.elevation_up_m, workout.elevation_up_m);
    workout.avg_hr = measured(raw.avg_hr, workout.avg_hr);
    workout.max_hr = measured(raw.max_hr, workout.max_hr);
    workout.effort = measured(raw.effort, workout.effort);
    workout.indoor = raw.indoor.or(workout.indoor);
    if raw.offset_min != 0 {
        workout.offset_min = raw.offset_min;
    }
    let name = capped(&raw.source, MAX_NAME);
    if !name.is_empty() {
        workout.source = name;
    }
    let external = capped(&raw.external_id, MAX_NAME);
    if !external.is_empty() {
        workout.external_id = external;
    }
    workout.source_id = Some(source);
    workout.route = route.or(workout.route);
}

// ---- validation -------------------------------------------------------------

/// Fill only the profile fields that are still empty from `incoming`,
/// answering the names of the fields filled. A field the person already set
/// is never overwritten.
pub(super) fn fill_profile(held: &mut HealthProfile, incoming: &HealthProfile) -> Vec<String> {
    let mut filled = Vec::new();
    if held.sex.is_none() && incoming.sex.is_some() {
        held.sex = incoming.sex;
        filled.push("sex".to_string());
    }
    if held.birth_date.is_none() && incoming.birth_date.is_some() {
        held.birth_date = incoming.birth_date;
        filled.push("birthDate".to_string());
    }
    if held.height_cm.is_none() && incoming.height_cm.is_some() {
        held.height_cm = incoming.height_cm;
        filled.push("heightCm".to_string());
    }
    if held.skin_tone.is_none() && incoming.skin_tone.is_some() {
        held.skin_tone = incoming.skin_tone;
        filled.push("skinTone".to_string());
    }
    filled
}

/// One exercise's sets as they will be stored: ids and names bounded, every
/// number finite and not negative, and an RPE between 1 and 10.
pub(super) fn clean_exercises(exercises: &[ExerciseLog]) -> Result<Vec<ExerciseLog>> {
    if exercises.len() > MAX_EXERCISES {
        return Err(Error::Invalid(format!("a workout can log at most {MAX_EXERCISES} exercises")));
    }
    let mut cleaned = Vec::with_capacity(exercises.len());
    for exercise in exercises {
        let id = exercise.exercise.trim();
        if id.is_empty() {
            return Err(Error::Invalid("an exercise log needs an exercise".into()));
        }
        if exercise.sets.len() > MAX_SETS {
            return Err(Error::Invalid(format!("one exercise can log at most {MAX_SETS} sets")));
        }
        let mut sets = Vec::with_capacity(exercise.sets.len());
        for set in &exercise.sets {
            let non_negative = |what: &str, value: Option<f64>| -> Result<Option<f64>> {
                match value {
                    Some(v) if !(v.is_finite() && v >= 0.0) => {
                        Err(Error::Invalid(format!("a set’s {what} can’t be negative")))
                    }
                    other => Ok(other),
                }
            };
            let weight_kg = non_negative("weight", set.weight_kg)?;
            let seconds = non_negative("time", set.seconds)?;
            let metres = non_negative("distance", set.metres)?;
            if let Some(rpe) = set.rpe
                && !(rpe.is_finite() && (1.0..=10.0).contains(&rpe))
            {
                return Err(Error::Invalid("an RPE is between 1 and 10".into()));
            }
            sets.push(WorkSet { weight_kg, seconds, metres, ..set.clone() });
        }
        cleaned.push(ExerciseLog {
            exercise: id.to_string(),
            name: person_text("an exercise’s name", &exercise.name, MAX_NAME)?,
            sets,
            note: person_text("a note", &exercise.note, MAX_NOTE)?,
            plan: exercise.plan,
        });
    }
    Ok(cleaned)
}

/// One routine checked before it is stored.
pub(super) fn cleaning_routine(routine: &TrainingRoutine) -> Result<TrainingRoutine> {
    if routine.items.len() > MAX_ROUTINE_ITEMS {
        return Err(Error::Invalid(format!(
            "a routine can hold at most {MAX_ROUTINE_ITEMS} exercises"
        )));
    }
    let mut items = Vec::with_capacity(routine.items.len());
    for item in &routine.items {
        let exercise = item.exercise.trim();
        if exercise.is_empty() {
            return Err(Error::Invalid("a routine item needs an exercise".into()));
        }
        let weight_kg = match item.weight_kg {
            Some(v) if !(v.is_finite() && v >= 0.0) => {
                return Err(Error::Invalid("a routine’s weight can’t be negative".into()));
            }
            other => other,
        };
        let seconds = match item.seconds {
            Some(v) if !(v.is_finite() && v >= 0.0) => {
                return Err(Error::Invalid("a routine’s time can’t be negative".into()));
            }
            other => other,
        };
        items.push(RoutineItem {
            exercise: exercise.to_string(),
            name: person_text("an exercise’s name", &item.name, MAX_NAME)?,
            sets: item.sets,
            reps: item.reps,
            weight_kg,
            seconds,
            rest_seconds: item.rest_seconds.map(|s| s.min(crate::sitting::MAX_STEP_SECONDS)),
            step_kg: item.step_kg.filter(|v| v.is_finite() && *v >= 0.0),
            warmup_sets: item.warmup_sets.map(|n| n.min(crate::sitting::MAX_WARMUP_SETS)),
        });
    }
    Ok(TrainingRoutine {
        id: routine.id.trim().to_string(),
        name: name_text("a routine’s name", &routine.name)?,
        items,
    })
}

/// `from`'s exercises moved onto `into`: an exercise already there takes
/// only the sets it does not already hold, so saving the same logged session
/// twice -- a window that has not yet seen the merge -- adds nothing twice.
/// Sets are counted, not just matched: three equal sets of ten arriving
/// where one is held add two, so repeated sets are never collapsed.
fn merge_exercises(into: &mut Vec<ExerciseLog>, from: Vec<ExerciseLog>) {
    for log in from {
        // Planned twice in one workout, heavy and then light, it is two logs.
        let same_plan = |held: &ExerciseLog| match (&held.plan, &log.plan) {
            (Some(a), Some(b)) => (a.sets, a.reps, a.weight_kg) == (b.sets, b.reps, b.weight_kg),
            _ => true,
        };
        match into.iter_mut().find(|held| held.exercise == log.exercise && same_plan(held)) {
            Some(held) => {
                let before = held.sets.clone();
                let mut arriving: Vec<&WorkSet> = Vec::new();
                for set in &log.sets {
                    let seen = arriving.iter().filter(|s| **s == set).count();
                    let held_already = before.iter().filter(|s| *s == set).count();
                    if seen >= held_already {
                        held.sets.push(set.clone());
                    }
                    arriving.push(set);
                }
                if held.note.is_empty() {
                    held.note = log.note;
                }
                held.plan = held.plan.or(log.plan);
            }
            None => into.push(log),
        }
    }
}

/// What is known only of `logged`, onto the source's record of the same
/// workout, before `logged` goes. What the source measured stands.
pub(super) fn take_in(source: &mut Workout, logged: Workout) {
    if source.name.trim().is_empty() {
        source.name = logged.name;
    }
    if source.note.trim().is_empty() {
        source.note = logged.note;
    }
    source.active_energy_kcal = source.active_energy_kcal.or(logged.active_energy_kcal);
    source.total_energy_kcal = source.total_energy_kcal.or(logged.total_energy_kcal);
    source.distance_m = source.distance_m.or(logged.distance_m);
    source.elevation_up_m = source.elevation_up_m.or(logged.elevation_up_m);
    source.avg_hr = source.avg_hr.or(logged.avg_hr);
    source.max_hr = source.max_hr.or(logged.max_hr);
    source.effort = source.effort.or(logged.effort);
    source.indoor = source.indoor.or(logged.indoor);
    merge_exercises(&mut source.exercises, logged.exercises);
}

/// Whether a workout from a source and one logged here are the one workout:
/// sets done while a watch counted strength training, or the same activity
/// covering at least half of the logged one. A stretch at the end of a watch's
/// strength workout is part of that; five minutes a phone noticed of an hour's
/// walk are not the walk.
pub(super) fn same_workout(source: &Workout, logged: &Workout) -> bool {
    if !overlaps(source.start, source.end, logged.start, logged.end) {
        return false;
    }
    let lifted = !logged.exercises.is_empty() && strength_like(source.activity);
    if lifted && strength_like(logged.activity) {
        return true;
    }
    let seconds = |from: Timestamp, to: Timestamp| (to.as_second() - from.as_second()).max(0);
    let shared = seconds(source.start.max(logged.start), source.end.min(logged.end));
    let whole = seconds(logged.start, logged.end);
    (lifted || source.activity == logged.activity) && shared * 2 >= whole
}

/// Whether an activity is one a logged strength session merges into.
fn strength_like(activity: Activity) -> bool {
    matches!(
        activity,
        Activity::StrengthTraining
            | Activity::FunctionalTraining
            | Activity::CoreTraining
            | Activity::Hiit
    )
}

/// Whether two spans of time share a moment, touching instants included.
fn overlaps(a_start: Timestamp, a_end: Timestamp, b_start: Timestamp, b_end: Timestamp) -> bool {
    if a_start == a_end {
        b_start <= a_start && a_start <= b_end
    } else if b_start == b_end {
        a_start <= b_start && b_start <= a_end
    } else {
        a_start < b_end && b_start < a_end
    }
}

/// The workout from a source that `logged` is the same one as, if there is
/// one; nearest start wins.
pub(super) fn overlapping_source(
    health: &dyn HealthStore,
    logged: &Workout,
) -> Result<Option<Workout>> {
    let (start, end) = (logged.start, logged.end);
    let from = start.checked_sub(SignedDuration::from_secs(1)).unwrap_or(start);
    let to = end.checked_add(SignedDuration::from_secs(1)).unwrap_or(end);
    let mut found: Vec<Workout> = health
        .workouts(from, to)?
        .into_iter()
        .filter(|w| {
            w.source_id.is_some() && !w.hidden && w.id != logged.id && same_workout(w, logged)
        })
        .collect();
    found.sort_by_key(|w| {
        let distance = (w.start.as_second() - start.as_second()).abs();
        (distance, w.id)
    });
    Ok(found.into_iter().next())
}

/// Samples of one metric between two instants, without the public range cap.
pub(super) fn samples_in(
    vault: &Vault,
    metric: Metric,
    from: Timestamp,
    to: Timestamp,
) -> Result<Vec<SamplePoint>> {
    in_series(vault, |health, key| samples_between(health, &series_hash(key, metric), from, to))
}

pub(in crate::vault::health) fn mean_of(values: impl Iterator<Item = f64>) -> Option<f64> {
    let values: Vec<f64> = values.filter(|v| v.is_finite()).collect();
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sample_with_an_impossible_time_is_not_kept() {
        let at = Timestamp::from_second(1_700_000_000).unwrap();
        let sample = |start: Timestamp, end: Timestamp, value: f64| RawSample {
            metric: Metric::HeartRate,
            start,
            end,
            value,
            unit: String::new(),
            source: "Watch".into(),
            offset_min: 0,
        };
        let later = at + SignedDuration::from_secs(60);
        assert!(canonical(&sample(at, later, 60.0)).is_some());
        assert!(canonical(&sample(later, at, 60.0)).is_none(), "ends before it starts");
        assert!(canonical(&sample(at, at, f64::NAN)).is_none());
        assert!(canonical(&sample(at, at, f64::INFINITY)).is_none());
        let long = at + SignedDuration::from_secs(MAX_SAMPLE_SECS + 1);
        assert!(canonical(&sample(at, long, 60.0)).is_none(), "longer than a sample may last");
    }

    #[test]
    fn an_intake_counts_what_it_refuses_and_names_a_nameless_sample_for_its_connection() {
        let at = Timestamp::from_second(1_700_000_000).unwrap();
        let mut intake = Intake::new("Phone");
        let mut raw = RawSample {
            metric: Metric::HeartRate,
            start: at,
            end: at,
            value: 61.0,
            unit: String::new(),
            source: "   ".into(),
            offset_min: -420,
        };
        assert!(intake.take(&raw));
        raw.value = f64::NAN;
        assert!(!intake.take(&raw));
        assert_eq!(intake.rejected, 1);
        assert_eq!(intake.devices.iter().collect::<Vec<_>>(), ["Phone"]);
        let held = &intake.by_metric[&Metric::HeartRate];
        assert_eq!(held.len(), 1);
        assert_eq!((held[0].source.as_str(), held[0].offset_min, held[0].secs), ("Phone", -420, 0));
        assert_eq!((intake.first, intake.last), (Some(at), Some(at)));
    }

    #[test]
    fn removing_a_scan_reading_leaves_no_tombstone() {
        let at = Timestamp::from_second(1_700_000_000).unwrap();
        let raw = RawSample {
            metric: Metric::BodyFat,
            start: at,
            end: at,
            value: 22.5,
            unit: String::new(),
            source: SCAN_SOURCE.into(),
            offset_min: 0,
        };
        let mut intake = Intake::new(SCAN_SOURCE);
        assert!(intake.take(&raw));
        let filed = intake.by_metric.remove(&Metric::BodyFat).unwrap();
        let mut day = SeriesDay {
            metric: Some(Metric::BodyFat),
            day: Some(utc_day(at.as_second())),
            ..Default::default()
        };
        assert_eq!(merge(&mut day, &filed).added, 1);
        let to = at + SignedDuration::from_secs(1);
        assert_eq!(remove_samples(&mut day, at, to, Some(SCAN_SOURCE)), 1);
        assert!(day.samples.is_empty());
        assert!(day.tombstones.is_empty(), "a scan reading is never pushed again");
        assert_eq!(merge(&mut day, &filed).added, 1, "and can be filed again");
        assert_eq!(remove_samples(&mut day, at, to, None), 1);
        assert!(day.tombstones.is_empty(), "nor when deleted with every source");
    }

    #[test]
    fn a_scan_reading_is_removed_by_the_day_it_was_taken_where_it_was_taken() {
        // 02:00 UTC on the 11th, filed five hours behind: the evening of the 10th.
        let at = Timestamp::from_second(1_768_096_800).unwrap();
        assert_eq!(utc_day(at.as_second()), Date::constant(2026, 1, 11));
        let raw = RawSample {
            metric: Metric::BodyFat,
            start: at,
            end: at,
            value: 22.5,
            unit: String::new(),
            source: SCAN_SOURCE.into(),
            offset_min: -300,
        };
        let mut intake = Intake::new(SCAN_SOURCE);
        assert!(intake.take(&raw));
        let filed = intake.by_metric.remove(&Metric::BodyFat).unwrap();
        let mut day = SeriesDay {
            metric: Some(Metric::BodyFat),
            day: Some(utc_day(at.as_second())),
            ..Default::default()
        };
        assert_eq!(merge(&mut day, &filed).added, 1);
        assert_eq!(remove_scan_day(&mut day, Date::constant(2026, 1, 11)), 0, "not its UTC day");
        assert_eq!(remove_scan_day(&mut day, Date::constant(2026, 1, 10)), 1);
        assert!(day.samples.is_empty() && day.tombstones.is_empty());
    }
}
