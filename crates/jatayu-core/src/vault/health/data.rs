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
use crate::health::chunk::{
    Incoming, MANUAL_SOURCE, by_day, merge, points, ranker, remove, summarize, utc_day, withdraw,
};
use crate::health::report::{self, ACTIVITY_METRICS};
use crate::health::{
    Activity, ActivityDay, ActivityGoals, AutomationSeen, BucketSize, CONNECTOR_STATE_OWNER_KIND,
    Condition, ConditionStatus, Connector, DayTimeline, EntryKind, ExerciseLog, GlucoseReport,
    HEALTH_KEY_LABEL, HEALTH_KEYS_OWNER_KIND, HealthBatch, HealthDashboard, HealthDay,
    HealthIngestReport, HealthKeys, HealthKeysInfo, HealthProfile, HealthSettings, HealthSource,
    Insight, InsightInputs, Instrument, LabDue, LabResult, Latest, LatestCheckin,
    MAX_BATCH_SAMPLES, MAX_CONNECTOR_STATE, MAX_RANGE_DAYS, MAX_SAMPLE_SECS, ManualReading,
    Medication, Metric, MindSummary, MindfulDay, MoodDay, Nutrients, NutritionCoverage,
    NutritionDay, OwnExercise, PushHeaders, RawSample, RawWorkout, Readiness, ReadinessDay,
    ReadinessInputs, RoutePoint, RoutineItem, SCAN_SOURCE, SamplePoint, SeriesDay, SeriesPoint,
    SeriesQuery, SeriesResult, SeriesSummary, SleepNight, SourceStatus, Stat, TrainingRoutine,
    TrainingSummary, TrendPoint, TrendReference, TrendSeries, WorkSet, Workout, WorkoutDetail,
    WorkoutZones, glucose, insights, mind, readiness, sleep, templates, training, units,
};
use crate::id::{BlobId, HealthSourceId, WorkoutId};
use crate::record::RecordKind;
use crate::store::JournalStore;
use crate::store::health::{HealthStore, SeriesRow};
use crate::store::purpose::PurposeWindow;
use crate::store::trackers::TrackerDay;
use crate::tracker::{Tracker, TrackerSource};
use crate::vault::Vault;
use crate::vault::session::{Domain, pick_domain};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Span, Timestamp};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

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
/// The most automations a source's status keeps.
const MAX_AUTOMATIONS: usize = 50;
/// The longest a header Health Auto Export sent is kept. Outside text, so
/// cut rather than refused.
const MAX_HEADER: usize = 200;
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
    // ---- settings -------------------------------------------------------

    pub fn health_settings(&self) -> Result<HealthSettings> {
        self.with_health(|h| h.health_settings())
    }

    /// Checked (units are known spellings, goals and targets positive, a
    /// priority list at most 50 names of at most 200 characters, stale
    /// hours at most 720) and saved. Priority names are trimmed and blanks
    /// and repeats dropped, so the list a person sees is the one that
    /// ranks. The stored own exercises and routines are kept as they are:
    /// only their own commands change them, so a window holding stale
    /// settings cannot undo one.
    pub fn save_health_settings(&self, settings: &HealthSettings) -> Result<()> {
        self.writable()?;
        let checked = checked_settings(settings)?;
        self.write_in(&self.gates.health, |u| {
            let health = u.health()?;
            let held = health.health_settings()?;
            let next =
                HealthSettings { exercises: held.exercises, routines: held.routines, ..checked };
            health.put_health_settings(&next)
        })
    }

    /// Save one of the person's own exercises, minting an id when it is new.
    /// The stored settings are read and written in one locked write, so
    /// another window's stale save cannot undo it.
    pub fn save_own_exercise(&self, exercise: &OwnExercise) -> Result<OwnExercise> {
        self.writable()?;
        let mut cleaned = exercise.clone();
        cleaned.id = match exercise.id.trim() {
            "" => format!("own:{}", uuid::Uuid::now_v7()),
            id => id.to_string(),
        };
        cleaned.name = name_text("an exercise's name", &exercise.name)?;
        cleaned.equipment = person_text("an exercise's equipment", &exercise.equipment, MAX_NAME)?;
        if cleaned.primary.len() + cleaned.secondary.len() > 50 {
            return Err(Error::Invalid("an exercise has too many muscles".into()));
        }
        let saved = cleaned.clone();
        self.write_in(&self.gates.health, |u| {
            let health = u.health()?;
            let mut settings = health.health_settings()?;
            match settings.exercises.iter().position(|e| e.id == saved.id) {
                Some(at) => settings.exercises[at] = saved.clone(),
                None => {
                    if settings.exercises.len() >= MAX_OWN_EXERCISES {
                        return Err(Error::Invalid("too many own exercises".into()));
                    }
                    settings.exercises.push(saved.clone());
                }
            }
            health.put_health_settings(&checked_settings(&settings)?)
        })?;
        Ok(cleaned)
    }

    /// Remove one of the person's own exercises from their settings.
    pub fn delete_own_exercise(&self, id: &str) -> Result<()> {
        self.writable()?;
        let id = id.trim();
        if id.is_empty() {
            return Err(Error::Invalid("an exercise id cannot be blank".into()));
        }
        self.write_in(&self.gates.health, |u| {
            let health = u.health()?;
            let mut settings = health.health_settings()?;
            let before = settings.exercises.len();
            settings.exercises.retain(|e| e.id != id);
            if settings.exercises.len() == before {
                return Err(Error::Invalid("no such exercise".into()));
            }
            health.put_health_settings(&checked_settings(&settings)?)
        })
    }

    /// Save one workout routine, minting an id when it is new.
    pub fn save_training_routine(&self, routine: &TrainingRoutine) -> Result<TrainingRoutine> {
        self.writable()?;
        let mut cleaned = cleaning_routine(routine)?;
        if cleaned.id.is_empty() {
            cleaned.id = format!("routine:{}", uuid::Uuid::now_v7());
        }
        let saved = cleaned.clone();
        self.write_in(&self.gates.health, |u| {
            let health = u.health()?;
            let mut settings = health.health_settings()?;
            match settings.routines.iter().position(|r| r.id == saved.id) {
                Some(at) => settings.routines[at] = saved.clone(),
                None => {
                    if settings.routines.len() >= MAX_ROUTINES {
                        return Err(Error::Invalid("too many routines".into()));
                    }
                    settings.routines.push(saved.clone());
                }
            }
            health.put_health_settings(&checked_settings(&settings)?)
        })?;
        Ok(cleaned)
    }

    /// Remove one workout routine from the person's settings.
    pub fn delete_training_routine(&self, id: &str) -> Result<()> {
        self.writable()?;
        let id = id.trim();
        if id.is_empty() {
            return Err(Error::Invalid("a routine id cannot be blank".into()));
        }
        self.write_in(&self.gates.health, |u| {
            let health = u.health()?;
            let mut settings = health.health_settings()?;
            let before = settings.routines.len();
            settings.routines.retain(|r| r.id != id);
            if settings.routines.len() == before {
                return Err(Error::Invalid("no such routine".into()));
            }
            health.put_health_settings(&checked_settings(&settings)?)
        })
    }

    // ---- sources --------------------------------------------------------

    pub fn health_sources(&self) -> Result<Vec<HealthSource>> {
        self.with_health(|h| h.list_sources())
    }

    pub fn health_source(&self, id: HealthSourceId) -> Result<HealthSource> {
        self.with_health(|h| h.get_source(id))
    }

    /// Create a source, or rename or pause one. `status` and `token_id` are
    /// never taken from the caller: the first is what arrival learned and the
    /// second is the registry token minted for the phone's push (see
    /// [`Vault::set_health_source_token`]), so a stored source keeps its own
    /// and a new one starts with none. A stored source keeps its connector
    /// and its creation time too: what a connection is does not change under
    /// a rename.
    pub fn save_health_source(&self, source: &HealthSource) -> Result<HealthSource> {
        self.writable()?;
        let name = name_text("a connection's name", &source.name)?;
        let now = Timestamp::now();
        let saved = self.write_in(&self.gates.health, |u| {
            let health = u.health()?;
            let held = health.list_sources()?.into_iter().find(|s| s.id == source.id);
            let saved = match held {
                Some(held) => HealthSource { name, paused: source.paused, updated_at: now, ..held },
                None => HealthSource {
                    id: source.id,
                    connector: source.connector.clone(),
                    name,
                    paused: source.paused,
                    status: SourceStatus::default(),
                    token_id: String::new(),
                    fetched: false,
                    created_at: now,
                    updated_at: now,
                },
            };
            health.put_source(&saved)?;
            Ok(saved)
        })?;
        self.wrote(RecordKind::HealthSource, saved.id);
        Ok(saved)
    }

    /// Record which registry token was minted for `id`'s phone push, so it
    /// can be revoked with it; an empty `token_id` clears it. Writes that one
    /// field and nothing else.
    pub fn set_health_source_token(&self, id: HealthSourceId, token_id: &str) -> Result<()> {
        self.writable()?;
        let token_id = capped(token_id, MAX_NAME);
        self.write_in(&self.gates.health, |u| {
            let health = u.health()?;
            let mut held = health.get_source(id)?;
            held.token_id = token_id;
            health.put_source(&held)
        })?;
        self.wrote(RecordKind::HealthSource, id);
        Ok(())
    }

    /// The source a phone's own health reading feeds -- Apple Health on an
    /// iPhone, Health Connect on Android -- bound to that phone: the one of
    /// `connector` whose `token_id` is `device_id`, as it is, or a new one
    /// called `name` and bound to it. Found and made in one write, so a
    /// phone that asks twice at once still gets one source.
    ///
    /// A source found paused is resumed. A phone asks only when Health is
    /// turned on there (or it has no source yet), and turning Health off on
    /// the phone pauses its source here, so that a phone that stopped
    /// sending on purpose is not reported every day as gone quiet. Turned on
    /// again, the phone means to send, whoever paused it; a phone that finds
    /// its source paused at any other time stops rather than asking.
    ///
    /// `device_id` is the phone's own registry id, which the service takes
    /// from the authenticated caller and never from what it was sent: a
    /// phone can bind only itself, so this needs none of the operator's
    /// care [`Vault::set_health_source_token`] does. One phone has one
    /// source per connector; two phones have one each, and their readings
    /// meet in the series, where the same reading is stored once.
    ///
    /// Refused with `Invalid` for any other connector -- an export or Health
    /// Auto Export source is set up from the computer -- and for an empty
    /// device id or name.
    pub fn connect_phone_health_source(
        &self,
        connector: Connector,
        name: &str,
        device_id: &str,
    ) -> Result<HealthSource> {
        self.writable()?;
        if !connector.is_phone() {
            return Err(Error::Invalid(
                "only Apple Health and Health Connect are connected from a phone".into(),
            ));
        }
        let device_id = device_id.trim();
        if device_id.is_empty() || device_id.chars().count() > MAX_NAME {
            return Err(Error::Invalid("a phone's connection needs the phone's own id".into()));
        }
        let name = name_text("a connection's name", name)?;
        let now = Timestamp::now();
        let (source, changed) = self.write_in(&self.gates.health, |u| {
            let health = u.health()?;
            let held = health
                .list_sources()?
                .into_iter()
                .find(|s| s.connector == connector && s.token_id == device_id);
            if let Some(held) = held {
                if !held.paused {
                    return Ok((held, false));
                }
                let resumed = HealthSource { paused: false, updated_at: now, ..held };
                health.put_source(&resumed)?;
                return Ok((resumed, true));
            }
            let fresh = HealthSource {
                id: HealthSourceId::new(),
                connector,
                name,
                paused: false,
                status: SourceStatus::default(),
                token_id: device_id.to_string(),
                fetched: false,
                created_at: now,
                updated_at: now,
            };
            health.put_source(&fresh)?;
            Ok((fresh, true))
        })?;
        if changed {
            self.wrote(RecordKind::HealthSource, source.id);
        }
        Ok(source)
    }

    /// Delete the connection. What it brought stays. A fetched source's
    /// sealed state goes first: if forgetting it fails, the source is still
    /// there to show it and to be deleted again, rather than a password left
    /// behind with nothing on screen that names it.
    pub fn delete_health_source(&self, id: HealthSourceId) -> Result<()> {
        self.writable()?;
        self.write_in(&self.gates.health, |u| {
            let store = u.store.as_ref();
            if let Some(secrets) = store.secrets() {
                secrets.delete_secret(CONNECTOR_STATE_OWNER_KIND, &id.to_string())?;
            }
            pick_domain(store, Domain::Health, |s| s.health())?.delete_source(id)
        })?;
        self.wrote(RecordKind::HealthSource, id);
        Ok(())
    }

    // ---- a fetched source's sealed state ---------------------------------

    /// Make a fetched source -- one a connector fetches on a timer -- called
    /// `name`, and seal `state` beside it, in one gated section: a fetched
    /// source with no state can never be fetched, and a state with no source
    /// is a password nobody can see. The service signs in before it calls
    /// this, so what is sealed is a sign-in that worked.
    pub fn create_fetched_source(
        &self,
        connector: &Connector,
        name: &str,
        state: &serde_json::Value,
    ) -> Result<HealthSource> {
        self.writable()?;
        let name = name_text("a connection's name", name)?;
        let bytes = sealed_state(state)?;
        let now = Timestamp::now();
        let source = HealthSource {
            id: HealthSourceId::new(),
            connector: connector.clone(),
            name,
            paused: false,
            status: SourceStatus::default(),
            token_id: String::new(),
            fetched: true,
            created_at: now,
            updated_at: now,
        };
        self.write_in(&self.gates.health, |u| {
            let store = u.store.as_ref();
            let secrets = pick_domain(store, Domain::Secrets, |s| s.secrets())?;
            let health = pick_domain(store, Domain::Health, |s| s.health())?;
            secrets.put_secret(CONNECTOR_STATE_OWNER_KIND, &source.id.to_string(), &bytes)?;
            if let Err(e) = health.put_source(&source) {
                // Never leave a password behind for a source that is not there.
                let _ = secrets.delete_secret(CONNECTOR_STATE_OWNER_KIND, &source.id.to_string());
                return Err(e);
            }
            Ok(())
        })?;
        self.wrote(RecordKind::HealthSource, source.id);
        Ok(source)
    }

    /// Replace a fetched source's sealed state: the person signed in again,
    /// or a fetch renewed a session. Refused for a source that is not
    /// fetched, or is not there, so a state is never sealed beside nothing.
    ///
    /// `signed_in_again` -- the person typed it, and it worked -- also clears
    /// the source's `needs_sign_in` and `last_error`, so the card stops
    /// asking before the next batch arrives. A session renewed by the
    /// fetcher leaves the status alone.
    pub fn set_connector_state(
        &self,
        id: HealthSourceId,
        state: &serde_json::Value,
        signed_in_again: bool,
    ) -> Result<()> {
        self.writable()?;
        let bytes = sealed_state(state)?;
        let changed = self.write_in(&self.gates.health, |u| {
            let store = u.store.as_ref();
            let secrets = pick_domain(store, Domain::Secrets, |s| s.secrets())?;
            let health = pick_domain(store, Domain::Health, |s| s.health())?;
            let mut held = health.get_source(id)?;
            if !held.fetched {
                return Err(Error::Invalid("that connection is not one Jatayu fetches".into()));
            }
            secrets.put_secret(CONNECTOR_STATE_OWNER_KIND, &id.to_string(), &bytes)?;
            if signed_in_again && (held.status.needs_sign_in || !held.status.last_error.is_empty())
            {
                held.status.needs_sign_in = false;
                held.status.last_error.clear();
                held.updated_at = Timestamp::now();
                health.put_source(&held)?;
                return Ok(true);
            }
            Ok(false)
        })?;
        if changed {
            self.wrote(RecordKind::HealthSource, id);
        }
        Ok(())
    }

    /// A fetched source's sealed state, whole. **The one door** to it: only
    /// for code about to hand it to the source's connector. Fails, rather
    /// than answering nothing, when there is none.
    pub fn connector_state(&self, id: HealthSourceId) -> Result<serde_json::Value> {
        let bytes =
            self.with_secrets(|s| s.get_secret(CONNECTOR_STATE_OWNER_KIND, &id.to_string()))?;
        let bytes = bytes
            .ok_or_else(|| Error::Invalid("this connection needs you to sign in again".into()))?;
        serde_json::from_slice(&bytes)
            // A fixed message: serde's own would quote the decrypted bytes.
            .map_err(|_| Error::Invalid("the stored sign-in could not be read".into()))
    }

    /// Note on a source what went wrong fetching it -- or, with an empty
    /// `error`, that nothing is wrong any more -- and whether it waits for
    /// the person to sign in again. The source is not counted as heard from:
    /// nothing arrived. Writes nothing, and announces nothing, when both are
    /// as they were, so a fetch failing the same way every few minutes is
    /// not a change every few minutes.
    pub fn note_health_source_problem(
        &self,
        id: HealthSourceId,
        error: &str,
        needs_sign_in: bool,
    ) -> Result<()> {
        self.writable()?;
        let error = capped(error, MAX_ERROR);
        let changed = self.write_in(&self.gates.health, |u| {
            let health = u.health()?;
            let mut held = health.get_source(id)?;
            if held.status.last_error == error && held.status.needs_sign_in == needs_sign_in {
                return Ok(false);
            }
            held.status.last_error = error;
            held.status.needs_sign_in = needs_sign_in;
            health.put_source(&held)?;
            Ok(true)
        })?;
        if changed {
            self.wrote(RecordKind::HealthSource, id);
        }
        Ok(())
    }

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
    /// ignored: Health Auto Export sends it as per-minute aggregates, which
    /// would be counted beside the watch's own raw samples. The workout's
    /// detail reads the raw samples over its span instead.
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
        headers: Option<&PushHeaders>,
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
            let settings = health.health_settings()?;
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
            let carried = (samples.len() + workouts.len() + doses.len() + documents.len()) as u64;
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
                let (added, unmatched) = file_source_doses(health, &key, &doses)?;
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
            if let Some(headers) = headers {
                note_automation(&mut status.automations, headers, carried, now);
            }
            health.put_source(&connection)?;
            Ok((tally, touched, workout_range))
        })?;
        for id in &workouts {
            self.wrote(RecordKind::Workout, id);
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

    /// Note on the source that a push could not be read. The source is not
    /// counted as heard from: nothing arrived.
    pub fn record_health_push_failure(&self, source: HealthSourceId, error: &str) -> Result<()> {
        self.writable()?;
        let error = capped(error, MAX_ERROR);
        self.write_in(&self.gates.health, |u| {
            let health = u.health()?;
            let mut held = health.get_source(source)?;
            held.status.last_error = error;
            health.put_source(&held)
        })?;
        self.wrote(RecordKind::HealthSource, source);
        Ok(())
    }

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
    fn daily_training_load(&self, from: Date, to: Date) -> Result<Vec<(Date, f64)>> {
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
                minutes,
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
            days_with_meals: days_food.iter().filter(|d| d.meals > 0).count() as u32,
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
    /// ([`HealthSource::arrives_unasked`]: Health Auto Export, this app's own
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
        let name = person_text("a workout's name", &workout.name, MAX_NAME)?;
        let note = person_text("a note", &workout.note, MAX_NOTE)?;
        let exercises = clean_exercises(&workout.exercises)?;
        if workout.end < workout.start {
            return Err(Error::Invalid("a workout cannot end before it starts".into()));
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
            return Err(Error::Invalid("a workout's numbers cannot be negative".into()));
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
        let zone = self.zone();
        let from = saved.start.to_zoned(zone.clone()).date();
        let to = saved.end.to_zoned(zone).date().max(from);
        if let Err(error) = self.match_sessions(from, to) {
            tracing::warn!(error = %error, "matching sessions after saving a workout failed");
        }
        Ok(saved)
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

    // ---- keys -----------------------------------------------------------

    /// Whether a food-lookup key is set, and its last four characters when
    /// it is long enough to show them safely. Never the key.
    pub fn health_keys_info(&self) -> Result<HealthKeysInfo> {
        Ok(match self.read(|u| read_keys(u.store.as_ref()))? {
            Some(keys) if !keys.fdc_key.is_empty() => {
                HealthKeysInfo { fdc_key_set: true, fdc_key_hint: hint(&keys.fdc_key) }
            }
            _ => HealthKeysInfo::default(),
        })
    }

    /// Store the vault's food-lookup key, replacing any before. A blank one
    /// is the same as none, since an empty key means the shared `DEMO_KEY`.
    pub fn save_health_keys(&self, keys: &HealthKeys) -> Result<()> {
        self.writable()?;
        let fdc_key = keys.fdc_key.trim();
        if fdc_key.is_empty() {
            return self.clear_health_keys();
        }
        if fdc_key.len() > MAX_KEY || !fdc_key.chars().all(|c| c.is_ascii_graphic()) {
            return Err(Error::Invalid("that does not look like a FoodData Central key".into()));
        }
        let bytes = serde_json::to_vec(&HealthKeys { fdc_key: fdc_key.to_string() })
            .map_err(|_| Error::Invalid("the key could not be sealed".into()))?;
        self.with_secrets(|s| s.put_secret(HEALTH_KEYS_OWNER_KIND, KEYS_OWNER_ID, &bytes))
    }

    pub fn clear_health_keys(&self) -> Result<()> {
        self.writable()?;
        self.with_secrets(|s| s.delete_secret(HEALTH_KEYS_OWNER_KIND, KEYS_OWNER_ID))
    }

    /// The keys themselves -- only for code about to call a food lookup.
    /// Never fails for want of one: with none set the key is empty, which a
    /// lookup reads as `DEMO_KEY`.
    pub fn health_keys_access(&self) -> Result<HealthKeys> {
        Ok(self.read(|u| read_keys(u.store.as_ref()))?.unwrap_or_default())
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
fn in_series<T>(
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
fn latest_before(vault: &Vault, metrics: &[Metric], end: Timestamp) -> Result<Vec<Latest>> {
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
pub(super) fn latest_before_from(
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
fn samples_between(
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
fn latest_sample(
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
fn shown(mut workouts: Vec<Workout>) -> Vec<Workout> {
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

// ---- dates and zones --------------------------------------------------------

/// A time zone by IANA name; empty is `default`, the person's own zone.
/// `Error::Invalid` for a name that is not one.
fn zone_of(tz: &str, default: &TimeZone) -> Result<TimeZone> {
    let tz = tz.trim();
    if tz.is_empty() {
        return Ok(default.clone());
    }
    TimeZone::get(tz).map_err(|_| {
        Error::Invalid(format!("{tz:?} is not a time zone; name one like Europe/London"))
    })
}

/// How many days `from..=to` is, refusing a range that runs backwards or is
/// longer than [`MAX_RANGE_DAYS`].
fn range_days(from: Date, to: Date) -> Result<i32> {
    if from > to {
        return Err(Error::Invalid("a range's last day cannot be before its first".into()));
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
        return Err(Error::Invalid("a range's end cannot be before its start".into()));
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

// ---- filing samples ---------------------------------------------------------

/// Samples on their way in: made canonical, checked, grouped by metric, with
/// a tally of what was refused, who sent them, and when.
struct Intake {
    /// The name a sample with none is filed under: the connection's own.
    fallback: String,
    by_metric: BTreeMap<Metric, Vec<Incoming>>,
    devices: BTreeSet<String>,
    rejected: u64,
    first: Option<Timestamp>,
    last: Option<Timestamp>,
}

impl Intake {
    fn new(fallback: &str) -> Self {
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
    fn take(&mut self, raw: &RawSample) -> bool {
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
    fn as_filed(&self, raw: &RawSample) -> Option<Incoming> {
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
    fn note(&mut self, at: Timestamp) {
        self.first = Some(self.first.map_or(at, |first| first.min(at)));
        self.last = Some(self.last.map_or(at, |last| last.max(at)));
    }

    /// A device or app named something it sent besides samples.
    fn device(&mut self, name: &str) {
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
pub(super) fn file_scan_samples(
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
pub(super) fn remove_scan_samples(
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
fn rewrite_days(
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
fn remove_samples(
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
fn same_source_name(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// What [`file_samples`] did, in samples.
struct Filed {
    added: u64,
    /// Already held: the same reading, from whichever source.
    duplicate: u64,
    /// Taken back and gone.
    withdrawn: u64,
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
fn file_samples(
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
struct Filing<'a> {
    store: &'a dyn JournalStore,
    health: &'a dyn HealthStore,
    key: &'a SecretKey,
    source: HealthSourceId,
    now: Timestamp,
}

impl Filing<'_> {
    /// Upsert workouts by key. A workout already held has the source's
    /// fields rewritten (and is counted updated only if one changed); a new
    /// one gets a fresh id; one a person deleted (`hidden`) is left as it is.
    /// The heart rate a workout carries is ignored -- see
    /// [`Vault::ingest_health`] -- and its times and source join the
    /// intake's tally. A workout whose end is before its start is counted in
    /// `skipped`. A route is sealed into the blob store only for a workout
    /// that has none yet, so a re-push never rewrites a blob. Answers the ids
    /// written.
    fn workouts(
        &self,
        workouts: Vec<RawWorkout>,
        intake: &mut Intake,
        tally: &mut HealthIngestReport,
    ) -> Result<Vec<WorkoutId>> {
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
                None => self.same_external(&raw)?,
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
        // A session logged here that overlaps a strength-like workout from
        // a source is moved onto it, and the logged row goes.
        let mut moved: HashSet<WorkoutId> = HashSet::new();
        for row in &mut rows {
            if row.source_id.is_none() || !strength_like(row.activity) {
                continue;
            }
            let nearby = self.health.workouts(
                row.start.checked_sub(SignedDuration::from_secs(1)).unwrap_or(row.start),
                row.end.checked_add(SignedDuration::from_secs(1)).unwrap_or(row.end),
            )?;
            for candidate in nearby {
                if candidate.source_id.is_some()
                    || !candidate.external_id.is_empty()
                    || candidate.exercises.is_empty()
                    || candidate.hidden
                    || moved.contains(&candidate.id)
                    || !overlaps(row.start, row.end, candidate.start, candidate.end)
                {
                    continue;
                }
                if row.name.trim().is_empty() {
                    row.name = candidate.name;
                }
                if row.note.trim().is_empty() {
                    row.note = candidate.note;
                }
                merge_exercises(&mut row.exercises, candidate.exercises);
                row.updated_at = self.now;
                moved.insert(candidate.id);
            }
        }
        for id in &moved {
            self.health.delete_workout(*id)?;
        }
        if !rows.is_empty() {
            self.health.put_workouts(&rows)?;
        }
        // The logged rows that went are written too: a window showing one
        // drops it.
        Ok(rows.into_iter().map(|w| w.id).chain(moved).collect())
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

/// Record that Health Auto Export's automation `headers` named just pushed
/// `carried` items. Nothing is recorded for a push that named none. The
/// list is bounded: a new automation past [`MAX_AUTOMATIONS`] replaces the
/// one heard from longest ago.
fn note_automation(
    seen: &mut Vec<AutomationSeen>,
    headers: &PushHeaders,
    carried: u64,
    now: Timestamp,
) {
    let id = capped(&headers.automation_id, MAX_HEADER);
    if id.is_empty() {
        return;
    }
    let known = seen.iter().position(|a| a.id == id);
    let at = match known {
        Some(at) => at,
        None => {
            if seen.len() >= MAX_AUTOMATIONS
                && let Some(oldest) = (0..seen.len()).min_by_key(|&i| seen[i].last_at)
            {
                seen.remove(oldest);
            }
            seen.push(AutomationSeen { id, ..Default::default() });
            seen.len() - 1
        }
    };
    let entry = &mut seen[at];
    keep(&mut entry.name, &headers.automation_name);
    keep(&mut entry.period, &headers.automation_period);
    keep(&mut entry.aggregation, &headers.automation_aggregation);
    entry.last_at = Some(now);
    entry.last_count = carried;
}

/// Replace `field` with `value`, trimmed and cut, unless it is blank: a
/// later push that omits a header does not erase what an earlier one said.
fn keep(field: &mut String, value: &str) {
    let value = capped(value, MAX_HEADER);
    if !value.is_empty() {
        *field = value;
    }
}

// ---- validation -------------------------------------------------------------

/// Fill only the profile fields that are still empty from `incoming`,
/// answering the names of the fields filled. A field the person already set
/// is never overwritten.
fn fill_profile(held: &mut HealthProfile, incoming: &HealthProfile) -> Vec<String> {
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
fn clean_exercises(exercises: &[ExerciseLog]) -> Result<Vec<ExerciseLog>> {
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
                        Err(Error::Invalid(format!("a set's {what} cannot be negative")))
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
            name: person_text("an exercise's name", &exercise.name, MAX_NAME)?,
            sets,
            note: person_text("a note", &exercise.note, MAX_NOTE)?,
        });
    }
    Ok(cleaned)
}

/// One routine checked before it is stored.
fn cleaning_routine(routine: &TrainingRoutine) -> Result<TrainingRoutine> {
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
                return Err(Error::Invalid("a routine's weight cannot be negative".into()));
            }
            other => other,
        };
        let seconds = match item.seconds {
            Some(v) if !(v.is_finite() && v >= 0.0) => {
                return Err(Error::Invalid("a routine's time cannot be negative".into()));
            }
            other => other,
        };
        items.push(RoutineItem {
            exercise: exercise.to_string(),
            name: person_text("an exercise's name", &item.name, MAX_NAME)?,
            sets: item.sets,
            reps: item.reps,
            weight_kg,
            seconds,
        });
    }
    Ok(TrainingRoutine {
        id: routine.id.trim().to_string(),
        name: name_text("a routine's name", &routine.name)?,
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
        match into.iter_mut().find(|held| held.exercise == log.exercise) {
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
            }
            None => into.push(log),
        }
    }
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

/// The source-backed strength-like workout a logged session overlaps, if
/// there is one; nearest start wins.
fn overlapping_source(
    health: &dyn HealthStore,
    start: Timestamp,
    end: Timestamp,
    ignore: Option<WorkoutId>,
) -> Result<Option<Workout>> {
    let from = start.checked_sub(SignedDuration::from_secs(1)).unwrap_or(start);
    let to = end.checked_add(SignedDuration::from_secs(1)).unwrap_or(end);
    let mut found: Vec<Workout> = health
        .workouts(from, to)?
        .into_iter()
        .filter(|w| {
            w.source_id.is_some()
                && !w.hidden
                && strength_like(w.activity)
                && Some(w.id) != ignore
                && overlaps(w.start, w.end, start, end)
        })
        .collect();
    found.sort_by_key(|w| {
        let distance = (w.start.as_second() - start.as_second()).abs();
        (distance, w.id)
    });
    Ok(found.into_iter().next())
}

/// Samples of one metric between two instants, without the public range cap.
fn samples_in(
    vault: &Vault,
    metric: Metric,
    from: Timestamp,
    to: Timestamp,
) -> Result<Vec<SamplePoint>> {
    in_series(vault, |health, key| samples_between(health, &series_hash(key, metric), from, to))
}

pub(super) fn mean_of(values: impl Iterator<Item = f64>) -> Option<f64> {
    let values: Vec<f64> = values.filter(|v| v.is_finite()).collect();
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

/// The settings as they will be stored: every part checked, priority names
/// trimmed and tidied.
fn checked_settings(settings: &HealthSettings) -> Result<HealthSettings> {
    let units = &settings.units;
    known_unit("glucose", &units.glucose, GLUCOSE_UNITS)?;
    known_unit("weight", &units.weight, WEIGHT_UNITS)?;
    known_unit("distance", &units.distance, DISTANCE_UNITS)?;
    known_unit("energy", &units.energy, ENERGY_UNITS)?;
    known_unit("temperature", &units.temperature, TEMPERATURE_UNITS)?;
    known_unit("length", &units.length, LENGTH_UNITS)?;

    let ActivityGoals { move_kcal, exercise_min, stand_hours, steps, sleep_hours } = settings.goals;
    positive("the move goal", move_kcal)?;
    positive("the exercise goal", exercise_min)?;
    positive("the stand goal", stand_hours)?;
    positive("the step goal", steps)?;
    positive("the sleep goal", sleep_hours)?;
    if stand_hours > 24.0 || sleep_hours > 24.0 {
        return Err(Error::Invalid("a day has only 24 hours".into()));
    }

    let n = &settings.nutrition;
    let targets = [
        ("the calorie target", n.kcal),
        ("the protein target", n.protein_g),
        ("the carbohydrate target", n.carbs_g),
        ("the fat target", n.fat_g),
        ("the fibre target", n.fiber_g),
        ("the sodium target", n.sodium_mg),
        ("the carbohydrate target per meal", n.carbs_per_meal_g),
        ("the low glucose threshold", settings.glucose_low),
        ("the high glucose threshold", settings.glucose_high),
    ];
    for (what, target) in targets {
        if let Some(value) = target {
            positive(what, value)?;
        }
    }
    if let (Some(low), Some(high)) = (settings.glucose_low, settings.glucose_high)
        && low >= high
    {
        return Err(Error::Invalid("the low glucose threshold must be below the high one".into()));
    }

    if settings.stale_hours > MAX_STALE_HOURS {
        return Err(Error::Invalid(format!(
            "a quiet source can be waited for at most {MAX_STALE_HOURS} hours, or 0 never to warn"
        )));
    }

    let mut checked = settings.clone();
    checked.priority = priority_names(&settings.priority)?;
    checked.priority_by_metric.clear();
    for (metric, names) in &settings.priority_by_metric {
        let names = priority_names(names)?;
        if !names.is_empty() {
            checked.priority_by_metric.insert(*metric, names);
        }
    }
    Ok(checked)
}

fn known_unit(what: &str, value: &str, known: &[&str]) -> Result<()> {
    if known.contains(&value) {
        return Ok(());
    }
    Err(Error::Invalid(format!("{what} can be shown in {}", known.join(" or "))))
}

fn positive(what: &str, value: f64) -> Result<()> {
    if value.is_finite() && value > 0.0 {
        return Ok(());
    }
    Err(Error::Invalid(format!("{what} must be a number above zero")))
}

/// A source priority list: names trimmed, blanks and repeats dropped, at
/// most [`MAX_PRIORITY_NAMES`] of at most [`MAX_NAME`] characters.
fn priority_names(names: &[String]) -> Result<Vec<String>> {
    let mut kept: Vec<String> = Vec::new();
    for name in names {
        let name = name.trim();
        if name.is_empty() || kept.iter().any(|k| k == name) {
            continue;
        }
        if name.chars().count() > MAX_NAME {
            return Err(Error::Invalid(format!(
                "a source's name can be at most {MAX_NAME} characters"
            )));
        }
        kept.push(name.to_string());
    }
    if kept.len() > MAX_PRIORITY_NAMES {
        return Err(Error::Invalid(format!("at most {MAX_PRIORITY_NAMES} sources can be ranked")));
    }
    Ok(kept)
}

/// A string a person typed, trimmed and no longer than `max` characters.
fn person_text(what: &str, text: &str, max: usize) -> Result<String> {
    let trimmed = text.trim();
    if trimmed.chars().count() > max {
        return Err(Error::Invalid(format!("{what} can be at most {max} characters")));
    }
    Ok(trimmed.to_string())
}

/// As [`person_text`] for a name: required, and at most [`MAX_NAME`].
fn name_text(what: &str, text: &str) -> Result<String> {
    let name = person_text(what, text, MAX_NAME)?;
    if name.is_empty() {
        return Err(Error::Invalid(format!("{what} cannot be blank")));
    }
    Ok(name)
}

/// Outside text, trimmed and cut to at most `max` characters rather than
/// refused: a device with a long name should not fail a push.
fn capped(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}

// ---- the food-lookup keys ----------------------------------------------------

/// The sealed food-lookup keys, or `None`, including on a backend with no
/// secret store.
fn read_keys(store: &dyn JournalStore) -> Result<Option<HealthKeys>> {
    let Some(secrets) = store.secrets() else { return Ok(None) };
    match secrets.get_secret(HEALTH_KEYS_OWNER_KIND, KEYS_OWNER_ID)? {
        Some(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            // A fixed message: serde's own would quote the decrypted bytes.
            .map_err(|_| Error::Invalid("the stored food-lookup key could not be read".into())),
        None => Ok(None),
    }
}

/// A connector's state turned into the bytes that are sealed: anything the
/// connector keeps, as long as it is not larger than any real one.
fn sealed_state(state: &serde_json::Value) -> Result<Vec<u8>> {
    let bytes = serde_json::to_vec(state)
        .map_err(|_| Error::Invalid("the sign-in could not be sealed".into()))?;
    if bytes.len() > MAX_CONNECTOR_STATE {
        return Err(Error::Invalid("that connection keeps more than Jatayu will seal".into()));
    }
    Ok(bytes)
}

/// The last four characters of a key, for telling keys apart -- or nothing
/// for one so short that four characters would be much of it.
fn hint(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 8 {
        return String::new();
    }
    chars[chars.len() - 4..].iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn settings_with_a_wrong_unit_or_a_goal_of_nothing_are_refused() {
        assert!(checked_settings(&HealthSettings::default()).is_ok());

        let mut bad = HealthSettings::default();
        bad.units.weight = "stone".into();
        assert_eq!(checked_settings(&bad).unwrap_err().code(), "invalid");

        let mut bad = HealthSettings::default();
        bad.goals.steps = 0.0;
        assert!(checked_settings(&bad).is_err());
        bad.goals.steps = f64::NAN;
        assert!(checked_settings(&bad).is_err());

        let bad = HealthSettings { stale_hours: MAX_STALE_HOURS + 1, ..Default::default() };
        assert!(checked_settings(&bad).is_err());

        let bad = HealthSettings {
            glucose_low: Some(180.0),
            glucose_high: Some(70.0),
            ..Default::default()
        };
        assert!(checked_settings(&bad).is_err(), "a low above the high");
    }

    #[test]
    fn a_priority_list_is_trimmed_deduplicated_and_bounded() {
        let names = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            priority_names(&names(&["  Apple Watch ", "", "iPhone", "Apple Watch"])).unwrap(),
            ["Apple Watch", "iPhone"]
        );
        let many: Vec<String> = (0..=MAX_PRIORITY_NAMES).map(|i| format!("device {i}")).collect();
        assert!(priority_names(&many).is_err());
        assert!(priority_names(&["x".repeat(MAX_NAME + 1)]).is_err());
    }

    #[test]
    fn only_a_long_enough_key_shows_its_last_four_characters() {
        assert_eq!(hint("abcd1234"), "");
        assert_eq!(hint("abcdefgh12345678"), "5678");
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

    #[test]
    fn a_care_method_that_is_unsupported_leaves_nothing_where_any_other_error_stays() {
        let none: Result<Vec<u8>> = Err(Error::Unsupported("health"));
        assert!(or_nothing(none).unwrap().is_empty());
        let broken: Result<Vec<u8>> = Err(Error::Invalid("no".into()));
        assert_eq!(or_nothing(broken).unwrap_err().code(), "invalid");
    }

    #[test]
    fn an_automation_is_recorded_by_id_and_a_missing_header_keeps_what_was_known() {
        let now = Timestamp::from_second(1_700_000_000).unwrap();
        let mut seen = Vec::new();
        let mut headers = PushHeaders {
            automation_id: " abc ".into(),
            automation_name: "Hourly".into(),
            automation_period: "Since Last Sync".into(),
            automation_aggregation: String::new(),
            session_id: String::new(),
        };
        note_automation(&mut seen, &headers, 12, now);
        headers.automation_name = String::new();
        note_automation(&mut seen, &headers, 3, now);
        assert_eq!(seen.len(), 1);
        let only = &seen[0];
        assert_eq!(
            (only.id.as_str(), only.name.as_str(), only.period.as_str(), only.last_count),
            ("abc", "Hourly", "Since Last Sync", 3)
        );
        headers.automation_id = String::new();
        note_automation(&mut seen, &headers, 1, now);
        assert_eq!(seen.len(), 1, "a push that names no automation records none");
    }

    #[test]
    fn an_automation_list_never_grows_past_its_bound() {
        let mut seen = Vec::new();
        for i in 0..(MAX_AUTOMATIONS + 5) {
            let headers = PushHeaders { automation_id: format!("a{i}"), ..Default::default() };
            let at = Timestamp::from_second(1_700_000_000 + i as i64).unwrap();
            note_automation(&mut seen, &headers, 1, at);
        }
        assert_eq!(seen.len(), MAX_AUTOMATIONS);
        let newest = format!("a{}", MAX_AUTOMATIONS + 4);
        assert!(seen.iter().any(|a| a.id == newest), "the newest is kept");
        assert!(!seen.iter().any(|a| a.id == "a0"), "the longest quiet went");
    }
}
