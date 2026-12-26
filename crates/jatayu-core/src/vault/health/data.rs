//! Settings, sources, ingest, series, reports, workouts and keys. See the
//! module docs one level up.
//!
//! # One door in
//!
//! [`Vault::ingest_health`] is how everything a watch or a phone measured
//! arrives, whichever connector read it, and [`Vault::add_health_reading`]
//! is a person's own typing -- both file samples through the same two
//! steps: [`Intake`] makes each one canonical and refuses the implausible,
//! and [`file_samples`] merges what is left into its series days and
//! rebuilds their summaries. What a phone takes back of what it sent before
//! (`HealthBatch::retract`) goes through the same two, and comes out of the
//! same days in the same write, before anything new goes in.
//!
//! # Keys
//!
//! A series' name in the clear is a keyed hash of the metric's key, and a
//! workout's dedupe key a keyed hash of what makes it that workout, both
//! under the subkey [`HEALTH_KEY_LABEL`]. [`Vault::derive_subkey`] takes the
//! state lock, so code that already holds it -- every closure handed to
//! [`Vault::read`] or [`Vault::write`] -- derives from the session's own
//! cipher instead, as screen time does.
//!
//! # What is never logged
//!
//! Nothing here writes a value, a medication, a diagnosis or a document's
//! words to a log or into an error: a refusal says what kind of thing was
//! wrong, never what it was.

use super::{file_documents, file_source_doses};
use crate::crypto::SecretKey;
use crate::error::{Error, Result};
use crate::health::chunk::{Incoming, MANUAL_SOURCE};
use crate::health::{
    Activity, HEALTH_KEY_LABEL, HealthBatch, HealthIngestReport, MAX_BATCH_SAMPLES, MAX_RANGE_DAYS,
    Metric, Workout,
};
use crate::id::{BlobId, HealthSourceId, WorkoutId};
use crate::record::RecordKind;
use crate::vault::Vault;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};
use std::collections::BTreeMap;

mod filing;
mod reports;
mod series;
mod settings;
mod sources;
mod workouts;
use super::care;
use filing::{
    Filing, Intake, clean_exercises, cleaning_routine, file_samples, fill_profile, merge_exercises,
    overlapping_source, remove_samples, rewrite_days, same_source_name, samples_in,
};
pub(super) use filing::{file_scan_samples, mean_of, remove_scan_samples};
pub(super) use reports::latest_before_from;
use reports::{in_series, latest_before, latest_sample, samples_between, shown};
use settings::{capped, checked_settings, name_text, person_text, sealed_state};

/// The longest name a person may give a connection, and the longest a
/// device's or an app's name is kept: in characters, after trimming.
const MAX_NAME: usize = 200;
/// The longest note on a workout.
const MAX_NOTE: usize = 2000;
/// The most names a source priority list may hold.
const MAX_PRIORITY_NAMES: usize = 50;
/// The longest a source may be quiet before Today says so: thirty days.
const MAX_STALE_HOURS: u32 = 720;
/// The most device names a source's status keeps.
const MAX_DEVICES: usize = 50;
/// The longest push failure a source's status keeps.
const MAX_ERROR: usize = 500;
/// The longest food-lookup key that is taken as one. api.data.gov's are
/// forty characters.
const MAX_KEY: usize = 200;
/// The most exercises one workout may log, and sets one exercise in it.
const MAX_EXERCISES: usize = 100;
const MAX_SETS: usize = 200;
/// The most own exercises a person may keep.
const MAX_OWN_EXERCISES: usize = 100;
/// The most routines a person may keep, and items one routine may hold.
const MAX_ROUTINES: usize = 100;
const MAX_ROUTINE_ITEMS: usize = 100;
/// The longest range of raw samples one read answers.
const RAW_DAYS: i32 = 3;
/// The owner id of the food-lookup keys in `record_secrets`: the vault's.
const KEYS_OWNER_ID: &str = "vault";
/// How far ahead Today looks for a test coming due.
const LABS_HORIZON_DAYS: i64 = 30;
/// How far back a trend arrow compares a reading with.
const TREND_DAYS: i64 = 30;
/// How many nights before a range are read, so the first night in it has
/// others to be scored for regularity against.
const SCORE_NIGHTS: usize = 7;
/// What Today shows the latest reading of, when there is one.
const TODAY_METRICS: &[Metric] = &[
    Metric::Weight,
    Metric::RestingHeartRate,
    Metric::HeartRateVariability,
    Metric::BloodGlucose,
    Metric::BloodPressureSystolic,
    Metric::BloodPressureDiastolic,
    Metric::OxygenSaturation,
    Metric::RespiratoryRate,
    Metric::Vo2Max,
];

const GLUCOSE_UNITS: &[&str] = &["mg/dL", "mmol/L"];
const WEIGHT_UNITS: &[&str] = &["kg", "lb"];
const DISTANCE_UNITS: &[&str] = &["km", "mi"];
const ENERGY_UNITS: &[&str] = &["kcal", "kJ"];
const TEMPERATURE_UNITS: &[&str] = &["C", "F"];
const LENGTH_UNITS: &[&str] = &["cm", "in"];

impl Vault {
    // ---- ingest ---------------------------------------------------------

    /// The one way health data comes in, whatever connector read it.
    /// Converts units, refuses implausible values, files samples into
    /// series days (deduplicated, summaries rebuilt), upserts workouts by
    /// key, matches dose events to medications, files documents, and
    /// updates the source's status -- one gated write per batch.
    /// Refused with `Invalid("paused")` for a paused source.
    ///
    /// A sample is identified by its metric, start, duration and value, not
    /// by who sent it, so the same batch twice, or the same reading from the
    /// phone and from the export, is stored once and counted as a
    /// duplicate. A workout is identified by its activity, start and end: a
    /// second arrival rewrites only what the source measured and leaves the
    /// name, note and activity a person gave it.
    ///
    /// The heart rate a workout carries (`RawWorkout::heart_rate`) is
    /// ignored: a source sending per-minute aggregates would double-count
    /// beside the watch's own raw samples. The workout's detail reads the
    /// raw samples over its span instead.
    ///
    /// Readings the batch takes back ([`HealthBatch::retract`]: a record
    /// changed on an Android phone) are made canonical as its samples are,
    /// and each sample that is one exactly -- same metric, start, length and
    /// value, filed under the same app or device -- is removed from its day
    /// before the batch's samples are merged in, with no tombstone
    /// ([`withdraw`]). The day is loaded and written once for both, so the
    /// old reading and the one replacing it never stand side by side, and a
    /// reading taken back and sent again later is filed like any other.
    /// They come off the source's `samples_total`.
    ///
    /// What was malformed, or measured something impossible, is counted in
    /// `samples_rejected`; what was not in the catalogue is in `skipped`.
    /// Nothing disappears without being counted.
    pub fn ingest_health(
        &self,
        source: HealthSourceId,
        batch: HealthBatch,
    ) -> Result<HealthIngestReport> {
        self.writable()?;
        if batch.samples.len() + batch.retract.len() > MAX_BATCH_SAMPLES {
            return Err(Error::Invalid(format!(
                "a batch can hold at most {MAX_BATCH_SAMPLES} samples; send less at a time"
            )));
        }
        let now = Timestamp::now();
        let (tally, workouts, workout_range) = self.write_in(&self.gates.health, |u| {
            let key = u.subkey(HEALTH_KEY_LABEL);
            let health = u.health()?;
            let mut connection = health.get_source(source)?;
            if connection.paused {
                return Err(Error::Invalid("paused".into()));
            }
            let settings = self.settings_in(health)?;
            let HealthBatch {
                samples,
                workouts,
                doses,
                documents,
                retract,
                skipped,
                rejected,
                profile,
            } = batch;
            let mut tally =
                HealthIngestReport { skipped, samples_rejected: rejected, ..Default::default() };
            let mut workout_range: Option<(Timestamp, Timestamp)> = None;
            for raw in workouts.iter().filter(|w| w.end >= w.start) {
                workout_range = Some(match workout_range {
                    None => (raw.start, raw.end),
                    Some((from, to)) => (from.min(raw.start), to.max(raw.end)),
                });
            }

            let mut intake = Intake::new(&connection.name);
            let mut withdrawn: BTreeMap<Metric, Vec<Incoming>> = BTreeMap::new();
            for raw in &retract {
                if let Some(filed) = intake.as_filed(raw) {
                    withdrawn.entry(raw.metric).or_default().push(filed);
                }
            }
            for raw in &samples {
                intake.take(raw);
            }
            let filing = Filing { store: u.store.as_ref(), health, key: &key, source, now };
            let touched = filing.workouts(workouts, &mut intake, &mut tally)?;
            for dose in &doses {
                intake.note(dose.at);
                intake.device(&dose.source);
            }

            let Intake { by_metric, devices, rejected: refused, first, last, .. } = intake;
            let filed = file_samples(health, &key, &settings, by_metric, withdrawn)?;
            tally.samples_added = filed.added;
            tally.samples_duplicate = filed.duplicate;
            tally.samples_rejected += refused;
            tally.first = first;
            tally.last = last;
            if !doses.is_empty() {
                let (added, unmatched) = file_source_doses(health, &key, &self.zone(), &doses)?;
                tally.doses_added = added;
                tally.doses_unmatched = unmatched;
            }
            if !documents.is_empty() {
                tally.documents_added = file_documents(u.store.as_ref(), documents)?;
            }
            if let Some(incoming) = profile {
                let mut updated = settings.clone();
                tally.profile_filled = fill_profile(&mut updated.profile, &incoming);
                if !tally.profile_filled.is_empty() {
                    health.put_health_settings(&checked_settings(&updated)?)?;
                }
            }

            let status = &mut connection.status;
            status.last_received_at = Some(now);
            status.newest_sample_at = match (status.newest_sample_at, last) {
                (Some(held), Some(new)) => Some(held.max(new)),
                (held, new) => held.or(new),
            };
            status.samples_total =
                status.samples_total.saturating_add(filed.added).saturating_sub(filed.withdrawn);
            status.last_error.clear();
            status.needs_sign_in = false;
            for name in devices {
                if status.devices.len() >= MAX_DEVICES {
                    break;
                }
                if !status.devices.contains(&name) {
                    status.devices.push(name);
                }
            }
            health.put_source(&connection)?;
            Ok((tally, touched, workout_range))
        })?;
        for id in &workouts.touched {
            self.wrote(RecordKind::Workout, id);
        }
        for (gone, kept) in &workouts.moved {
            if let Err(error) = self.follow_merged_workout(*gone, *kept) {
                tracing::warn!(error = %error, "following a merged workout failed");
            }
        }
        self.wrote(RecordKind::HealthSource, source);
        if let Some((start, end)) = workout_range {
            let zone = self.zone();
            let from = start.to_zoned(zone.clone()).date();
            let to = end.to_zoned(zone).date().max(from);
            if let Err(error) = self.match_sessions(from, to) {
                tracing::warn!(error = %error, "matching sessions after an ingest failed");
            }
        }
        Ok(tally)
    }

    /// A workout typed in, or an edit (name, note, activity, exercises). One
    /// a source brought keeps everything the source measured -- its times,
    /// numbers, route and key -- so the next arrival of it still finds it,
    /// and takes only the name, note, activity and exercises. One typed in
    /// here may change any of its numbers; two of those cannot share an
    /// activity, start and end. A logged session overlapping a source
    /// strength-like workout is merged onto it and the logged row is
    /// deleted.
    pub fn save_workout(&self, workout: &Workout) -> Result<Workout> {
        self.writable()?;
        let name = person_text("a workout’s name", &workout.name, MAX_NAME)?;
        let note = person_text("a note", &workout.note, MAX_NOTE)?;
        let exercises = clean_exercises(&workout.exercises)?;
        if workout.end < workout.start {
            return Err(Error::Invalid("a workout can’t end before it starts".into()));
        }
        let measures = [
            workout.active_energy_kcal,
            workout.total_energy_kcal,
            workout.distance_m,
            workout.elevation_up_m,
            workout.avg_hr,
            workout.max_hr,
            workout.effort,
        ];
        if measures.into_iter().flatten().any(|v| !(v.is_finite() && v >= 0.0)) {
            return Err(Error::Invalid("a workout’s numbers can’t be negative".into()));
        }
        let now = Timestamp::now();
        // The logged row a merge removed, announced beside the one it went to.
        let mut gone: Option<WorkoutId> = None;
        let saved = self.write_in(&self.gates.health, |u| {
            let key = u.subkey(HEALTH_KEY_LABEL);
            let health = u.health()?;
            let held = match health.get_workout(workout.id) {
                Ok(held) => Some(held),
                Err(Error::NotFound { .. }) => None,
                Err(e) => return Err(e),
            };
            let own_source =
                held.as_ref().is_none_or(|h| h.source_id.is_none() && h.external_id.is_empty());
            if own_source
                && !exercises.is_empty()
                && let Some(mut source) =
                    overlapping_source(health, workout.start, workout.end, Some(workout.id))?
            {
                merge_exercises(&mut source.exercises, exercises.clone());
                // The session's own name and note, where the watch gave none.
                if source.name.trim().is_empty() {
                    source.name = name.clone();
                }
                if source.note.trim().is_empty() {
                    source.note = note.clone();
                }
                source.effort = source.effort.or(workout.effort);
                source.updated_at = now;
                health.put_workouts(std::slice::from_ref(&source))?;
                if let Some(old) = &held
                    && old.id != source.id
                {
                    health.delete_workout(old.id)?;
                    gone = Some(old.id);
                }
                return Ok(source);
            }
            let typed = |created_at: Timestamp, route: Option<BlobId>| Workout {
                id: workout.id,
                activity: workout.activity,
                name: name.clone(),
                start: workout.start,
                end: workout.end,
                offset_min: workout.offset_min,
                active_energy_kcal: workout.active_energy_kcal,
                total_energy_kcal: workout.total_energy_kcal,
                distance_m: workout.distance_m,
                elevation_up_m: workout.elevation_up_m,
                avg_hr: workout.avg_hr,
                max_hr: workout.max_hr,
                effort: workout.effort,
                indoor: workout.indoor,
                source: MANUAL_SOURCE.to_string(),
                source_id: None,
                external_id: String::new(),
                route,
                note: note.clone(),
                exercises: exercises.clone(),
                key: workout_key(&key, workout.activity, workout.start, workout.end),
                hidden: false,
                created_at,
                updated_at: now,
            };
            let saved = match held {
                Some(held) if held.source_id.is_some() => Workout {
                    activity: workout.activity,
                    name: name.clone(),
                    note: note.clone(),
                    exercises: exercises.clone(),
                    updated_at: now,
                    ..held
                },
                Some(held) => typed(held.created_at, held.route),
                None => typed(now, None),
            };
            if saved.source_id.is_none()
                && let Some(other) = health.workout_by_key(&saved.key)?
                && other.id != saved.id
            {
                return Err(Error::Invalid("a workout at those times is already recorded".into()));
            }
            health.put_workouts(std::slice::from_ref(&saved))?;
            Ok(saved)
        })?;
        self.wrote(RecordKind::Workout, saved.id);
        if let Some(gone) = gone {
            self.wrote(RecordKind::Workout, gone);
        }
        if saved.id != workout.id
            && let Err(error) = self.follow_merged_workout(workout.id, saved.id)
        {
            tracing::warn!(error = %error, "following a merged workout failed");
        }
        let zone = self.zone();
        let from = saved.start.to_zoned(zone.clone()).date();
        let to = saved.end.to_zoned(zone).date().max(from);
        if let Err(error) = self.match_sessions(from, to) {
            tracing::warn!(error = %error, "matching sessions after saving a workout failed");
        }
        Ok(saved)
    }
}

// ---- dates and zones --------------------------------------------------------

/// A time zone by IANA name; empty is `default`, the person's own zone.
/// `Error::Invalid` for a name that is not one.
fn zone_of(tz: &str, default: &TimeZone) -> Result<TimeZone> {
    let tz = tz.trim();
    if tz.is_empty() {
        return Ok(default.clone());
    }
    TimeZone::get(tz).map_err(|_| {
        Error::Invalid(format!("{tz:?} isn’t a time zone; name one like Europe/London"))
    })
}

/// How many days `from..=to` is, refusing a range that runs backwards or is
/// longer than [`MAX_RANGE_DAYS`].
fn range_days(from: Date, to: Date) -> Result<i32> {
    if from > to {
        return Err(Error::Invalid("a range’s last day can’t be before its first".into()));
    }
    let days = from.until(to).map(|s| s.get_days()).unwrap_or(i32::MAX).saturating_add(1);
    if i64::from(days) > MAX_RANGE_DAYS {
        return Err(Error::Invalid(format!("a range can cover at most {MAX_RANGE_DAYS} days")));
    }
    Ok(days)
}

/// Refuse instants that run backwards or are more than `max_days` apart.
fn check_instants(from: Timestamp, to: Timestamp, max_days: i64) -> Result<()> {
    if to < from {
        return Err(Error::Invalid("a range’s end can’t be before its start".into()));
    }
    if to.as_second().saturating_sub(from.as_second()) > max_days * 86_400 {
        return Err(Error::Invalid(format!("a range can cover at most {max_days} days")));
    }
    Ok(())
}

/// The instants `from` begins and the day after `to` begins, in `tz`.
///
/// A day begins at its first instant, which is midnight except in the few
/// zones whose clocks spring forward at midnight, where it is one o'clock.
pub(super) fn day_bounds(from: Date, to: Date, tz: &TimeZone) -> (Timestamp, Timestamp) {
    let start = day_start(from, tz).unwrap_or(Timestamp::MIN);
    let end = to.tomorrow().ok().and_then(|d| day_start(d, tz)).unwrap_or(Timestamp::MAX);
    (start, end)
}

fn day_start(date: Date, tz: &TimeZone) -> Option<Timestamp> {
    tz.to_timestamp(date.at(0, 0, 0, 0)).ok()
}

pub(super) fn minus_days(date: Date, days: i64) -> Date {
    date.checked_sub(Span::new().days(days)).unwrap_or(date)
}

fn plus_days(date: Date, days: i64) -> Date {
    date.checked_add(Span::new().days(days)).unwrap_or(date)
}

// ---- keyed hashes -----------------------------------------------------------

/// What a series is called in the clear. Never the metric's name: "this
/// vault measures glucose" is itself a diagnosis.
fn series_hash(key: &SecretKey, metric: Metric) -> String {
    key.keyed_id(metric.key())
}

/// A workout's dedupe key: what makes it that workout whoever reports it.
fn workout_key(key: &SecretKey, activity: Activity, start: Timestamp, end: Timestamp) -> String {
    // The snake_case word serde writes for the activity, as a metric's key
    // is: it is a crypto input, so it must never change for a variant.
    let word = serde_json::to_value(activity)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| "other".to_string());
    key.keyed_id(&format!("{word}|{}|{}", start.as_second(), end.as_second()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::chunk::utc_day;
    use jiff::SignedDuration;
    use std::collections::BTreeSet;

    fn key() -> SecretKey {
        SecretKey::from_bytes([9u8; 32])
    }

    #[test]
    fn a_series_hash_is_thirty_two_hex_characters_and_one_per_metric() {
        let key = key();
        let hashes: BTreeSet<String> = Metric::ALL.iter().map(|m| series_hash(&key, *m)).collect();
        assert_eq!(hashes.len(), Metric::ALL.len());
        for hash in &hashes {
            assert_eq!(hash.len(), 32);
            assert!(hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
        }
        // And it is the key's, not the metric's: another vault's differs.
        let other = SecretKey::from_bytes([1u8; 32]);
        assert_ne!(series_hash(&key, Metric::Steps), series_hash(&other, Metric::Steps));
    }

    #[test]
    fn a_workout_key_is_the_activity_and_the_times_and_nothing_else() {
        let key = key();
        let start = Timestamp::from_second(1_700_000_000).unwrap();
        let end = Timestamp::from_second(1_700_003_600).unwrap();
        let run = workout_key(&key, Activity::Running, start, end);
        assert_eq!(run, workout_key(&key, Activity::Running, start, end));
        assert_ne!(run, workout_key(&key, Activity::Walking, start, end));
        let longer = end + SignedDuration::from_secs(60);
        assert_ne!(run, workout_key(&key, Activity::Running, start, longer));
        // Sub-second noise in a source's clock is not a different workout.
        let jitter = Timestamp::from_millisecond(1_700_000_000_400).unwrap();
        assert_eq!(run, workout_key(&key, Activity::Running, jitter, end));
    }

    #[test]
    fn a_range_must_run_forward_and_stay_within_the_cap() {
        let day = Date::constant(2026, 11, 15);
        assert_eq!(range_days(day, day).unwrap(), 1);
        assert!(range_days(day, day.yesterday().unwrap()).is_err());
        let far = plus_days(day, MAX_RANGE_DAYS);
        assert!(range_days(day, far).is_err());
        let last = plus_days(day, MAX_RANGE_DAYS - 1);
        assert_eq!(range_days(day, last).unwrap(), MAX_RANGE_DAYS as i32);
    }

    #[test]
    fn a_zone_is_the_systems_when_empty_and_refused_when_not_a_name() {
        assert!(zone_of("", &TimeZone::UTC).is_ok());
        assert!(zone_of("UTC", &TimeZone::UTC).is_ok());
        assert_eq!(zone_of("Not/AZone", &TimeZone::UTC).unwrap_err().code(), "invalid");
    }

    #[test]
    fn a_day_begins_at_its_first_instant_in_the_zone() {
        let day = Date::constant(2026, 11, 15);
        let (start, end) = day_bounds(day, day, &TimeZone::UTC);
        assert_eq!(end.as_second() - start.as_second(), 86_400);
        assert_eq!(utc_day(start.as_second()), day);
    }
}
