//! Health: every command the Health app, the phone app and the import are
//! reached through. See `docs/plans/health.md` and the command table in its
//! "Contract" section.
//!
//! Thin, as Money's and Screen time's are: the vault checks and files; this
//! decides only what the edge can decide cheaply -- sizes, ranges -- and
//! which scope reaches what. `record_phone_health` is the command under
//! [`Scope::HealthIngest`](crate::ctx::Scope::HealthIngest); setting or
//! clearing the food-lookup keys need `all`; everything else,
//! `connect_phone_health` included, wants
//! [`Scope::Health`](crate::ctx::Scope::Health).
//!
//! # Two scopes that do not imply each other
//!
//! A `healthIngest` token is write-only and cannot read a report, a
//! medication or the list of sources. The other way round, a client allowed
//! to read somebody's health has no business posing as their phone, so
//! `health` does not reach `record_phone_health`.
//!
//! # How a phone sends
//!
//! This app's own phone build reads HealthKit or Health Connect itself and
//! sends what it read with `record_phone_health`, over the connection it
//! paired with. It binds its source to itself with `connect_phone_health`,
//! which only a paired device that is not an MCP client may call and which
//! binds the caller's own device id, never one it was sent: a phone can bind
//! nothing but itself.
//!
//! # A phone is told `locked`, not something vaguer
//!
//! A push wants an unlocked vault and says so with the `locked` code before
//! the vault is asked anything: samples are sealed like everything else, so
//! a locked vault could not take them, and a phone that hears `locked` knows
//! its next read from the cursor it has not moved brings the same data
//! again.
//!
//! # What the edge refuses
//!
//! A range longer than [`MAX_RANGE_DAYS`], a few days of raw samples past
//! three, more than [`MAX_METRICS`] metrics at once, a time zone past
//! [`MAX_TZ`] characters, a search past [`MAX_QUERY`], a barcode that is not
//! eight to fourteen digits, a phone's batch past [`MAX_PHONE_BATCH`]: sizes
//! no screen or phone of this application sends, so anything past them is
//! somebody else's client, and is told so before the vault reads it.
//!
//! # Nothing answers a credential
//!
//! `health_keys` says whether the food-lookup key is set and its last four
//! characters. No command, under any scope, answers the key; the commands
//! that call a food database read it inside the service.
//!
//! # What a workout answers without
//!
//! A workout's `external_id` -- the source's own id for it -- is sealed and
//! blanked in everything a command answers, as Money blanks a transaction's
//! provider id: nothing on screen draws it and a client has no use for it.
//!
//! # Cascades
//!
//! A command declares the one kind it writes. A few write beside it -- a dose
//! comes off a medication's supply, deleting a medication deletes its doses,
//! a template creates trackers -- and those are announced too, from what the
//! vault says it touched, so a window showing the medication or the Overview
//! does not go on drawing the old one.

use crate::command;
use crate::ctx::{Caller, Ctx, Scope};
use crate::error::{CommandError, CommandResult, codes};
use crate::events::{Kind, Op};
use crate::health::connectors;
use crate::health::{body, brief, extract, food, import, label, meal};
use crate::service::{Service, blocking};
use jatayu_core::Vault;
use jatayu_core::error::Error;
use jatayu_core::health::connect::phone::{self, PhoneHealthBatch};
use jatayu_core::health::metric::{self, MetricEntry};
use jatayu_core::health::micros::{self, MicroInfo};
use jatayu_core::health::reference::{self, FoodMatch};
use jatayu_core::health::training::{self, ExerciseInfo};
use jatayu_core::health::{
    ActivityDay, Adherence, Allergy, BodyCheckin, BodyComposition, BodyEstimate, CheckinPhoto,
    Condition, ConditionReport, Connector, ConnectorInfo, ConnectorWay, DayTimeline, DocKind, Dose,
    DueDose, ExerciseSession, Food, FoodHit, GlucoseReport, HealthBatch, HealthConnect,
    HealthDashboard, HealthDay, HealthDocument, HealthEntry, HealthIngestReport, HealthKeys,
    HealthKeysInfo, HealthSettings, HealthSource, ImportStatus, LabResult, LabTrend, Latest,
    MAX_BATCH_SAMPLES, MAX_RANGE_DAYS, ManualReading, Meal, MealEstimate, MealItem, MealResponse,
    Medication, Metric, MindSummary, NutritionDay, OwnExercise, Readiness, RuleAlert, SamplePoint,
    SeriesQuery, SeriesResult, SleepNight, SourceStatus, SupplementLabel, TemplateChoice,
    TemplateInfo, TemplateKey, TrainingRoutine, TrainingSummary, VisitBrief, Workout,
    WorkoutDetail, WorkoutZones,
};
use jatayu_core::id::{
    AllergyId, BodyCheckinId, ConditionId, DoseId, FileId, FoodId, HealthDocumentId, HealthEntryId,
    HealthSourceId, LabResultId, MealId, MedicationId, WorkoutId,
};
use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp};
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::Arc;

use super::Nothing;

/// Longest `choice` taken by `connect_health_source`: a connector's own id
/// for one of the things a sign-in found.
const MAX_CHOICE: usize = 200;

/// Longest time zone name taken. The longest IANA name is about thirty
/// characters.
pub const MAX_TZ: usize = 64;

/// Longest search text, filter or lab key taken. Nobody types more into a
/// food search; a lab key is a LOINC code or a short name.
pub const MAX_QUERY: usize = 200;

/// Most metrics one `health_latest` names. The catalogue is forty-odd, and a
/// screen asks for the dozen on its tiles.
pub const MAX_METRICS: usize = 50;

/// Most days of raw samples one `health_samples` answers. A heart rate day
/// is tens of thousands of points; beyond a few the screen wants buckets.
pub const MAX_SAMPLE_DAYS: i64 = 3;

/// Most pages one document is made of. A scanned file is a handful; a
/// hundred is a book.
pub const MAX_FILES: usize = 100;

/// Most lab results accepted from one document in one go.
pub const MAX_LABS: usize = 500;

/// Longest document title taken.
pub const MAX_TITLE: usize = 300;

/// Longest text read out of a document that is taken to be extracted from.
/// A PDF's text layer is kilobytes; two million characters is a textbook.
pub const MAX_DOCUMENT_TEXT: usize = 2_000_000;

/// Longest key taken for a food database.
pub const MAX_KEY: usize = 200;

/// Longest file path taken. The platforms' own limit is about this.
pub const MAX_PATH: usize = 4096;

/// Most records, workouts and retracted readings, together, one
/// `record_phone_health` takes. The phone reads about five thousand at a time,
/// and the shell splits whatever one read holds -- a heart-rate series can
/// hold far more -- into calls of at most twenty thousand, so this is room,
/// and still a body well inside what the command route reads.
pub const MAX_PHONE_BATCH: usize = 50_000;

/// Longest name a phone gives its own connection, in characters: a phone's
/// model ("Pixel 9 Pro XL") or what its owner calls it.
pub const MAX_PHONE_NAME: usize = 100;

/// What `record_phone_health` says, with `invalid`, to a phone whose source
/// is paused: written for the person holding the phone, who may never have
/// opened Health on the computer, rather than the vault's bare "paused".
pub const PAUSED_PHONE_SOURCE: &str = "This phone's Health source is paused on the computer";

// ---- arguments -------------------------------------------------------------

/// A command whose only argument is the id of what it acts on.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ref<T> {
    pub id: T,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSettings {
    pub settings: HealthSettings,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExerciseLibraryQuery {
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub muscle: Option<training::Muscle>,
    #[serde(default)]
    pub common_only: bool,
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrainingRange {
    pub from: Date,
    pub to: Date,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExerciseHistoryQuery {
    pub exercise: String,
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReadinessQuery {
    pub date: Date,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveOwnExercise {
    pub exercise: OwnExercise,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveTrainingRoutine {
    pub routine: TrainingRoutine,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSource {
    pub source: HealthSource,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectPhone {
    /// `appleHealth` or `healthConnect`.
    pub connector: Connector,
    /// What the source is called until somebody renames it ("iPhone").
    pub name: String,
}

/// What `connect_health_source` takes. No `Debug`: `fields` holds a
/// password.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectHealthSource {
    /// A fetched connector's id.
    pub connector: Connector,
    /// What the person typed, by the keys the connector's sign-in form
    /// declares.
    pub fields: std::collections::BTreeMap<String, String>,
    /// What the person picked from an earlier answer's `choices`.
    #[serde(default)]
    pub choice: Option<String>,
    /// Sign in again for this source rather than connecting a new one.
    #[serde(default)]
    pub source_id: Option<HealthSourceId>,
    /// The new source's name; empty or absent is what the connector
    /// suggests.
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportHealthFile {
    /// An imported connector's id.
    pub connector: Connector,
    /// The file's whole text.
    pub content: String,
    /// The IANA zone the file's times were written in; empty is the
    /// person's own.
    #[serde(default)]
    pub tz: String,
    /// A source of this connector to file under; `None` finds the one there
    /// is, or makes one.
    #[serde(default)]
    pub source_id: Option<HealthSourceId>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhonePush {
    pub source_id: HealthSourceId,
    /// What the phone read, in its own platform's terms: see
    /// `jatayu_core::health::connect::phone`.
    pub batch: PhoneHealthBatch,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportApple {
    pub path: String,
    #[serde(default)]
    pub source_id: Option<HealthSourceId>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportAppleFile {
    /// An `export.zip` in the files catalog.
    pub file: FileId,
    #[serde(default)]
    pub source_id: Option<HealthSourceId>,
    /// Put the file in the Files trash once the import has ended, however it
    /// ended: for an export uploaded only to be read.
    #[serde(default)]
    pub trash_after: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FdcKeys {
    pub fdc_key: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    pub date: Date,
    /// An IANA zone; empty is the system's.
    pub tz: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardQuery {
    pub date: Date,
    pub days: u32,
    /// An IANA zone; empty is the system's.
    #[serde(default)]
    pub tz: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Between {
    pub from: Date,
    pub to: Date,
    /// An IANA zone; empty is the system's.
    pub tz: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Instants {
    pub from: Timestamp,
    pub to: Timestamp,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Series {
    pub query: SeriesQuery,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Samples {
    pub metric: Metric,
    pub from: Timestamp,
    pub to: Timestamp,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LatestOf {
    pub metrics: Vec<Metric>,
    pub on: Date,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reading {
    pub reading: ManualReading,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteSamples {
    pub metric: Metric,
    pub from: Timestamp,
    pub to: Timestamp,
    /// Only this device's or app's samples. `None` is every source's.
    #[serde(default)]
    pub source: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveWorkout {
    pub workout: Workout,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveMedication {
    pub medication: Medication,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DoseRange {
    pub from: Timestamp,
    pub to: Timestamp,
    #[serde(default)]
    pub medication_id: Option<MedicationId>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveDose {
    pub dose: Dose,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdherenceOf {
    #[serde(default)]
    pub medication_id: Option<MedicationId>,
    pub from: Date,
    pub to: Date,
    pub tz: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveAllergy {
    pub allergy: Allergy,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveCondition {
    pub condition: Condition,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteCondition {
    pub id: ConditionId,
    /// Also delete the trackers its care plan created.
    pub remove_trackers: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyTemplate {
    pub template: TemplateKey,
    pub choice: TemplateChoice,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConditionAt {
    pub id: ConditionId,
    pub date: Date,
    pub tz: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Labs {
    /// One test's results, by LOINC code or `name:<name>`. `None` is all.
    #[serde(default)]
    pub key: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveLab {
    pub lab: LabResult,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddDocument {
    pub title: String,
    pub kind: DocKind,
    #[serde(default)]
    pub date: Option<Date>,
    /// Files already in the files catalog; the interface adds them through
    /// Files first, sealed, as Health's.
    pub files: Vec<FileId>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveDocument {
    pub document: HealthDocument,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteDocument {
    pub id: HealthDocumentId,
    /// Also delete the results accepted from it.
    pub delete_labs: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractDocument {
    pub id: HealthDocumentId,
    /// The PDF's text layer, when the interface could read one.
    #[serde(default)]
    pub text: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcceptLabs {
    pub id: HealthDocumentId,
    pub labs: Vec<LabResult>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Query {
    pub query: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FoodReferenceQuery {
    pub query: String,
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Barcode {
    pub code: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveFood {
    pub food: Food,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveMeal {
    pub meal: Meal,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveHealthEntry {
    pub entry: HealthEntry,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckinsQuery {
    #[serde(default)]
    pub from: Option<Timestamp>,
    #[serde(default)]
    pub to: Option<Timestamp>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EstimateBodyCheckin {
    pub photos: Vec<CheckinPhoto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveBodyCheckin {
    pub checkin: BodyCheckin,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntriesQuery {
    #[serde(default)]
    pub from: Option<Timestamp>,
    #[serde(default)]
    pub to: Option<Timestamp>,
    #[serde(default)]
    pub kinds: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MindRange {
    pub from: Date,
    pub to: Date,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meditation {
    pub minutes: f64,
    #[serde(default)]
    pub at: Option<Timestamp>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EstimateMeal {
    /// What was eaten, in the person's words.
    #[serde(default)]
    pub words: String,
    /// A photo of it, in the files catalog.
    #[serde(default)]
    pub photo: Option<FileId>,
    /// What they say is wrong with `items`.
    #[serde(default)]
    pub change: String,
    /// The list as it stands, when there is one.
    #[serde(default)]
    pub items: Vec<MealItem>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Photo {
    /// A picture in the files catalog.
    pub photo: FileId,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Brief {
    #[serde(default)]
    pub condition_id: Option<ConditionId>,
    pub since: Date,
    pub tz: String,
}

// ---- the catalogue and the settings ----------------------------------------

/// Every metric Health keeps, with its unit and what kind it is. Needs no
/// vault: it is the code's own catalogue.
async fn health_catalog(
    _svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<Vec<MetricEntry>> {
    Ok(metric::catalog())
}

async fn health_settings(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<HealthSettings> {
    svc.on_vault(|vault| vault.health_settings()).await
}

/// Every vitamin, mineral and other nutrient the app knows, with its daily
/// figure under each yardstick and its upper limit.
async fn nutrient_catalog(
    _svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<Vec<MicroInfo>> {
    Ok(micros::catalog())
}

/// Search the built-in FNDDS reference table by name.
async fn search_food_references(
    _svc: Arc<Service>,
    _ctx: Ctx,
    args: FoodReferenceQuery,
) -> CommandResult<Vec<FoodMatch>> {
    let query = query_text(&args.query)?;
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let limit = args.limit.unwrap_or(8).clamp(1, 20) as usize;
    Ok(reference::search(&query, limit))
}

async fn save_health_settings(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SaveSettings,
) -> CommandResult<()> {
    svc.on_vault(move |vault| vault.save_health_settings(&args.settings)).await
}

// ---- exercise library and training -----------------------------------------

async fn exercise_library(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ExerciseLibraryQuery,
) -> CommandResult<Vec<ExerciseInfo>> {
    let query = query_text(args.query.as_deref().unwrap_or(""))?;
    let limit = usize::try_from(args.limit.unwrap_or(50).clamp(1, 200)).unwrap_or(50);
    svc.on_vault(move |vault| {
        let settings = vault.health_settings()?;
        Ok(training::search_with_own(
            &query,
            args.muscle,
            args.common_only,
            limit,
            &settings.exercises,
        ))
    })
    .await
}

async fn training_summary(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: TrainingRange,
) -> CommandResult<TrainingSummary> {
    dates(args.from, args.to)?;
    svc.on_vault(move |vault| vault.training_summary(args.from, args.to)).await
}

async fn exercise_history(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ExerciseHistoryQuery,
) -> CommandResult<Vec<ExerciseSession>> {
    let query = query_text(&args.exercise)?;
    if query.is_empty() {
        return Err(CommandError::new(codes::INVALID, "name an exercise"));
    }
    let limit = usize::try_from(args.limit.unwrap_or(10).clamp(1, 50)).unwrap_or(10);
    svc.on_vault(move |vault| {
        let settings = vault.health_settings()?;
        let key = if training::exercise(&query).is_some() {
            query.clone()
        } else if let Some(own) =
            settings.exercises.iter().find(|e| e.id == query || e.name.eq_ignore_ascii_case(&query))
        {
            own.id.clone()
        } else if let Some(best) = training::best_exercise(&query) {
            best.id
        } else {
            query.clone()
        };
        let workouts = vault.all_workouts()?;
        let found = training::exercise_history(&workouts, &key, limit);
        Ok(match training::once_filed_as(&query, &key).filter(|_| found.is_empty()) {
            Some(before) => training::exercise_history(&workouts, &before, limit),
            None => found,
        })
    })
    .await
}

async fn health_readiness(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ReadinessQuery,
) -> CommandResult<Readiness> {
    svc.on_vault(move |vault| vault.health_readiness(args.date, "")).await
}

/// The body's composition as of the end of `date`: scans, readings and
/// check-ins put together, with ranges and the targets that follow.
async fn health_composition(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ReadinessQuery,
) -> CommandResult<BodyComposition> {
    svc.on_vault(move |vault| vault.body_composition(args.date)).await
}

async fn workout_zones(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Ref<WorkoutId>,
) -> CommandResult<WorkoutZones> {
    svc.on_vault(move |vault| vault.workout_zones(args.id)).await
}

async fn save_own_exercise(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SaveOwnExercise,
) -> CommandResult<OwnExercise> {
    svc.on_vault(move |vault| vault.save_own_exercise(&args.exercise)).await
}

async fn delete_own_exercise(svc: Arc<Service>, _ctx: Ctx, args: Ref<String>) -> CommandResult<()> {
    svc.on_vault(move |vault| vault.delete_own_exercise(&args.id)).await
}

async fn save_training_routine(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SaveTrainingRoutine,
) -> CommandResult<TrainingRoutine> {
    svc.on_vault(move |vault| vault.save_training_routine(&args.routine)).await
}

async fn delete_training_routine(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Ref<String>,
) -> CommandResult<()> {
    svc.on_vault(move |vault| vault.delete_training_routine(&args.id)).await
}

// ---- sources ---------------------------------------------------------------

async fn list_health_sources(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<Vec<HealthSource>> {
    svc.on_vault_listing(|vault| vault.health_sources()).await
}

/// Create a source, or rename or pause one. A new source must be of a
/// connector the registry knows and that is not fetched: a fetched source is
/// nothing without its sealed sign-in, which only `connect_health_source`
/// makes.
async fn save_health_source(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SaveSource,
) -> CommandResult<HealthSource> {
    svc.on_vault(move |vault| {
        let exists = vault.health_sources()?.iter().any(|s| s.id == args.source.id);
        if !exists {
            match connectors::registry().get(&args.source.connector).map(|e| e.info.way) {
                None => return Err(Error::Invalid("Jatayu has no connection of that kind".into())),
                Some(ConnectorWay::Fetched) => {
                    return Err(Error::Invalid(
                        "that connection is made by signing in to it".into(),
                    ));
                }
                Some(_) => {}
            }
        }
        vault.save_health_source(&args.source)
    })
    .await
}

/// Delete the connection. What it brought stays.
async fn delete_health_source(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Ref<HealthSourceId>,
) -> CommandResult<()> {
    svc.on_vault(move |vault| vault.delete_health_source(args.id)).await
}

// ---- the phone app's own health ---------------------------------------------

/// Is `caller` the token this source was set up with? A phone's source is
/// bound to that phone's own device token by `connect_phone_health`, and the
/// same device may send to that source only: one phone's token cannot write
/// into another source's. A paired desktop is held to the same. The owner's
/// own process -- this window, the CLI socket -- is not a token and may write
/// anywhere, as it may do anything else.
fn bound(vault: &Vault, source: HealthSourceId, caller: &Caller) -> CommandResult<()> {
    let (Caller::Device(token) | Caller::Desktop(token)) = caller else { return Ok(()) };
    let held = vault.health_source(source)?;
    if held.token_id.is_empty() || held.token_id != *token {
        return Err(CommandError::new(
            codes::FORBIDDEN,
            "this token was not issued for this source; set the phone up again in Settings",
        ));
    }
    Ok(())
}

/// The source this app's own phone build sends its health data to, bound
/// to that phone: the one of `connector` it bound before, or a new one. One
/// found paused is resumed: the phone asks when Health is turned on there,
/// and turning it off there is what paused it, if the person did not
/// (`Vault::connect_phone_health_source`).
///
/// Only from a paired device, and not one minted for an MCP client: what is
/// bound is the caller's own device id, taken from the token it came with,
/// so a phone can bind a source to nothing but itself. That is why this
/// needs no operator check: there is no choice of token to make. This
/// computer's own window and socket have no phone to
/// bind; an MCP client is not a phone. A device paired as a desk is let in
/// too: a phone can be paired with a desk's code (the pairing screen does not
/// ask what is being paired), and was then told "only the phone app" from
/// the phone app. A computer paired as a desk or an ordinary remote client,
/// and a browser on web access, reach here as paired devices too -- the
/// service cannot tell them from a phone -- and what any of them could bind
/// is a source only that one device may send to (`bound`), which nothing on
/// it fills, so nothing is opened.
///
/// A phone that keeps this vault itself has no pairing and so no token: its
/// own window is the phone (`crate::phonecal::phone_of`). Only where the host
/// says it is a phone; a computer's window is refused as ever.
async fn connect_phone_health(
    svc: Arc<Service>,
    ctx: Ctx,
    args: ConnectPhone,
) -> CommandResult<HealthSource> {
    let Some(device) = crate::phonecal::phone_of(&ctx) else {
        return Err(CommandError::new(
            codes::FORBIDDEN,
            "only the phone app connects a phone’s health data, and only from the phone itself",
        ));
    };
    let ConnectPhone { connector, name } = args;
    if !connector.is_phone() {
        return Err(CommandError::new(
            codes::INVALID,
            "a phone connects Apple Health (appleHealth) or Health Connect (healthConnect)",
        ));
    }
    let name = name.trim().to_string();
    if name.is_empty() || name.chars().count() > MAX_PHONE_NAME {
        return Err(CommandError::new(
            codes::INVALID,
            format!("a phone’s connection needs a name of 1 to {MAX_PHONE_NAME} characters"),
        ));
    }
    let vault = svc.require_unlocked()?;
    blocking(move || Ok(vault.connect_phone_health_source(connector, &name, &device)?)).await
}

/// Take one read of the phone's health data from this app's own phone
/// build: mapped from HealthKit's or Health Connect's terms
/// (`phone::parse`), then filed as every connector's data is.
///
/// From the phone the source is bound to, checked by [`bound`]; and only into
/// a phone's own source, so a batch read the phone's way is never filed under
/// an export or another source a person set up for something else. The
/// mapping never fails -- what it cannot place is counted in the report --
/// so, unlike a push, there is no unreadable body to note on the source.
///
/// A paused source is refused with `invalid` and [`PAUSED_PHONE_SOURCE`],
/// a sentence the phone can show as it is, before anything is parsed: the
/// phone checks its source before it reads, and this is for one that was
/// paused in between. Its read is not committed, so nothing is lost; it is
/// sent again once the source is resumed.
async fn record_phone_health(
    svc: Arc<Service>,
    ctx: Ctx,
    args: PhonePush,
) -> CommandResult<HealthIngestReport> {
    if args.batch.len() > MAX_PHONE_BATCH {
        return Err(CommandError::new(
            codes::TOO_LARGE,
            format!(
                "at most {MAX_PHONE_BATCH} records, workouts and readings taken back at a time; \
                 send the rest in another"
            ),
        ));
    }
    let vault = svc.require_unlocked()?;
    let PhonePush { source_id, batch } = args;
    blocking(move || {
        bound(&vault, source_id, &ctx.caller)?;
        let held = vault.health_source(source_id)?;
        if !held.connector.is_phone() {
            return Err(CommandError::new(
                codes::INVALID,
                "that source is not a phone’s own connection to Apple Health or Health Connect",
            ));
        }
        let paused = || CommandError::new(codes::INVALID, PAUSED_PHONE_SOURCE);
        if held.paused {
            return Err(paused());
        }
        match vault.ingest_health(source_id, phone::parse(&batch)) {
            Ok(report) => Ok(report),
            // Paused on the computer between the look above and the write.
            Err(Error::Invalid(why)) if why == "paused" => Err(paused()),
            Err(e) => Err(e.into()),
        }
    })
    .await
}

// ---- connectors --------------------------------------------------------------

/// Every connector this application knows, described: what the interface
/// draws the sources, the sign-in forms and the import sections from.
async fn health_connectors(
    _svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<Vec<ConnectorInfo>> {
    Ok(connectors::registry().infos())
}

/// Sign in with a fetched connector and connect a source, or sign an
/// existing one in again -- see [`connectors::fetcher::connect`]. The edge
/// checks the form against the connector's; nothing is stored unless the
/// sign-in works.
///
/// Needs `all`, as the food-lookup key does: this stores a password for an
/// account somewhere else, which a client allowed only to read and write
/// health data has no business planting.
async fn connect_health_source(
    svc: Arc<Service>,
    ctx: Ctx,
    args: ConnectHealthSource,
) -> CommandResult<HealthConnect> {
    let ConnectHealthSource { connector, fields, choice, source_id, name } = args;
    let registry = connectors::registry();
    let Some((info, _)) = registry.fetcher(&connector) else {
        return Err(CommandError::new(
            codes::INVALID,
            "that is not a connection Jatayu signs in to and fetches",
        ));
    };
    let form = connectors::check_form(info, fields)?;
    let choice = choice.map(|c| c.trim().to_string()).filter(|c| !c.is_empty());
    if choice.as_ref().is_some_and(|c| c.chars().count() > MAX_CHOICE) {
        return Err(CommandError::new(codes::INVALID, "that is not one of the choices"));
    }
    let name = query_text(name.as_deref().unwrap_or(""))?;
    let vault = svc.require_unlocked()?;
    let connect = connectors::fetcher::Connect { connector, form, choice, source_id, name };
    let answer = connectors::fetcher::connect(&svc, vault, registry, connect).await?;
    also(&svc, &ctx, Kind::HealthSample, Op::Updated);
    Ok(answer)
}

/// Fetch one fetched source now: "Sync now".
async fn sync_health_source(
    svc: Arc<Service>,
    ctx: Ctx,
    args: Ref<HealthSourceId>,
) -> CommandResult<HealthIngestReport> {
    let vault = svc.require_unlocked()?;
    let report =
        connectors::fetcher::sync_now(&svc, vault, connectors::registry(), args.id).await?;
    also(&svc, &ctx, Kind::HealthSource, Op::Updated);
    Ok(report)
}

/// Read a file with an imported connector (LibreView's CSV, say) and file
/// what it holds under a source of that connector -- the one named, or the
/// one there is, or a new one. The whole file arrives in the command, as a
/// bank's export does in Money: it is small enough, and so every window,
/// here or remote, imports the same way.
///
/// A reading already here is recognised and counted as a duplicate, so the
/// same file twice is harmless.
async fn import_health_file(
    svc: Arc<Service>,
    ctx: Ctx,
    args: ImportHealthFile,
) -> CommandResult<HealthIngestReport> {
    let Some((info, importer)) = connectors::registry().importer(&args.connector) else {
        return Err(CommandError::new(codes::INVALID, "that is not a kind of file Jatayu imports"));
    };
    let info = info.clone();
    let max_bytes = info.import.as_ref().map_or(0, |f| f.max_bytes);
    if args.content.len() as u64 > max_bytes {
        return Err(CommandError::new(
            codes::TOO_LARGE,
            format!(
                "that file is larger than {} MB; export a shorter range of dates",
                max_bytes / (1024 * 1024)
            ),
        ));
    }
    time_zone(&args.tz)?;
    let vault = svc.require_unlocked()?;
    let ImportHealthFile { content, tz, source_id, .. } = args;
    let now = svc.now();
    let zone = blocking({
        let vault = vault.clone();
        move || match tz.trim() {
            "" => Ok(vault.zone()),
            name => jiff::tz::TimeZone::get(name).map_err(|_| {
                CommandError::new(codes::INVALID, format!("{name:?} is not a time zone"))
            }),
        }
    })
    .await?;
    // The source reads the file, guarded; what it answers is checked
    // against what it declared before anything is filed.
    let batch = connectors::read_guarded(&info, importer, content, zone).await?;
    let batch = connectors::intake(&info, batch)?;
    let report = blocking(move || {
        let source = import_source(&vault, &info, source_id, now)?;
        let HealthBatch { samples, skipped, rejected, .. } = batch;
        let mut report = HealthIngestReport {
            skipped,
            samples_rejected: rejected,
            ..HealthIngestReport::default()
        };
        // One batch, unless the file is years long.
        let mut samples = samples.into_iter().peekable();
        while samples.peek().is_some() {
            let part = HealthBatch {
                samples: samples.by_ref().take(MAX_BATCH_SAMPLES).collect(),
                ..HealthBatch::default()
            };
            report.absorb(vault.ingest_health(source, part)?);
        }
        Ok(report)
    })
    .await?;
    also(&svc, &ctx, Kind::HealthSource, Op::Updated);
    Ok(report)
}

/// The source an import of `info`'s connector is filed under: `wanted`,
/// which must be one of that connector's; else the first there is; else a
/// new one called by the connector's name.
fn import_source(
    vault: &Vault,
    info: &ConnectorInfo,
    wanted: Option<HealthSourceId>,
    now: Timestamp,
) -> CommandResult<HealthSourceId> {
    if let Some(id) = wanted {
        let found = vault.health_source(id)?;
        if found.connector != info.id {
            return Err(CommandError::new(
                codes::INVALID,
                format!("a {} is filed under a {} source", info.name, info.name),
            ));
        }
        return Ok(id);
    }
    let sources = vault.health_sources()?;
    if let Some(found) = sources.iter().find(|s| s.connector == info.id) {
        return Ok(found.id);
    }
    let source = HealthSource {
        id: HealthSourceId::new(),
        connector: info.id.clone(),
        name: info.name.clone(),
        paused: false,
        status: SourceStatus::default(),
        token_id: String::new(),
        fetched: false,
        created_at: now,
        updated_at: now,
    };
    Ok(vault.save_health_source(&source)?.id)
}

// ---- the export import -----------------------------------------------------

/// Start importing an Apple Health `export.zip`. Answers at once, with the
/// import running; `apple_import_status` is how it is followed.
///
/// Only from this computer: the path is read here, so a paired device's
/// would name a file on some other machine, or -- worse -- on this one.
async fn import_apple_health(
    svc: Arc<Service>,
    ctx: Ctx,
    args: ImportApple,
) -> CommandResult<ImportStatus> {
    if !matches!(ctx.caller, Caller::Local | Caller::Window(_) | Caller::Socket) {
        return Err(CommandError::new(
            codes::FORBIDDEN,
            "an Apple Health export is read from a file on this computer, so it can only be \
             started from here",
        ));
    }
    let ImportApple { path, source_id } = args;
    let path = path.trim();
    if path.is_empty() || path.len() > MAX_PATH {
        return Err(CommandError::new(codes::INVALID, "that is not a file"));
    }
    let path = PathBuf::from(path);
    let vault = svc.require_unlocked()?;
    blocking(move || import::start(&svc, vault, path, source_id, None)).await
}

/// Start importing an Apple Health `export.zip` that is in the files
/// catalog: one a sync tool brought into the folder from the phone, or one
/// uploaded through Files from a window on another machine -- in pieces,
/// so an export of a gigabyte crosses no webview whole. Answers at once, as
/// `import_apple_health` does.
///
/// Any caller holding Health and Files may: the file is the vault's, read
/// where it is, and nothing of it is answered. A sealed one is read from a
/// decrypted copy in the folder's private place, deleted the moment the
/// import ends.
async fn import_apple_health_file(
    svc: Arc<Service>,
    ctx: Ctx,
    args: ImportAppleFile,
) -> CommandResult<ImportStatus> {
    ctx.require(Scope::Files)?;
    let ImportAppleFile { file, source_id, trash_after } = args;
    let vault = svc.require_unlocked()?;
    blocking(move || {
        let entry = vault.file(file)?;
        if entry.status.is_trashed() {
            return Err(CommandError::new(
                codes::INVALID,
                "that file is in Recently deleted. Restore it in Files first",
            ));
        }
        if !entry.name.to_ascii_lowercase().ends_with(".zip") {
            return Err(CommandError::new(
                codes::INVALID,
                "an Apple Health export is a .zip file (export.zip)",
            ));
        }
        // Asked before a sealed export is decrypted, which can be gigabytes
        // of somebody's health written out in the clear only to be refused.
        if import::status(&svc.state.health_import).state == "running" {
            return Err(CommandError::new(
                codes::BUSY,
                "an Apple Health import is already running",
            ));
        }
        let path = vault.open_file_copy(file)?;
        let decrypted = entry.is_sealed().then(|| path.clone());
        let forget = |copy: &Option<PathBuf>| {
            let Some(copy) = copy else { return };
            match std::fs::remove_file(copy) {
                Ok(()) => {}
                // Locking the vault deletes every decrypted copy there is
                // (`Vault::lock`), and an import can outlast the lock.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => tracing::warn!(error = %e, "could not delete an export's decrypted copy"),
            }
            // The folder the copy was made in, one per file, is empty now. Not
            // the shared one above it; and not an error if it is not empty.
            if let Some(dir) = copy.parent() {
                let _ = std::fs::remove_dir(dir);
            }
        };
        let finished: import::Finished = {
            let decrypted = decrypted.clone();
            Box::new(move |vault: &Vault, _done: bool| {
                forget(&decrypted);
                // However it ended: an export uploaded only to be read is
                // done with once it has been, and the trash still gives it
                // back to try again.
                if trash_after && let Err(e) = vault.trash_files(&[file]) {
                    tracing::warn!(
                        code = e.code(),
                        "could not move an imported export to the trash"
                    );
                }
            })
        };
        // Refused after all -- a source that takes no export, a thread that
        // would not start -- the decrypted copy goes at once.
        import::start(&svc, vault, path, source_id, Some(finished))
            .inspect_err(|_| forget(&decrypted))
    })
    .await
}

async fn apple_import_status(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<ImportStatus> {
    Ok(import::status(&svc.state.health_import))
}

/// Stop the running import at its next batch. Answers whether one was
/// running.
async fn cancel_apple_import(svc: Arc<Service>, _ctx: Ctx, _args: Nothing) -> CommandResult<bool> {
    Ok(import::cancel(&svc.state.health_import))
}

// ---- the food-lookup key ---------------------------------------------------

async fn health_keys(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<HealthKeysInfo> {
    svc.on_vault(|vault| vault.health_keys_info()).await
}

/// Store the FoodData Central key. Never answers it.
async fn save_health_keys(svc: Arc<Service>, _ctx: Ctx, args: FdcKeys) -> CommandResult<()> {
    let key = args.fdc_key.trim().to_string();
    if key.is_empty() || key.chars().count() > MAX_KEY {
        return Err(CommandError::new(codes::INVALID, "that is not a FoodData Central key"));
    }
    svc.on_vault(move |vault| vault.save_health_keys(&HealthKeys { fdc_key: key })).await
}

async fn clear_health_keys(svc: Arc<Service>, _ctx: Ctx, _args: Nothing) -> CommandResult<()> {
    svc.on_vault(|vault| vault.clear_health_keys()).await
}

// ---- samples and reports ---------------------------------------------------

async fn health_today(svc: Arc<Service>, _ctx: Ctx, args: Day) -> CommandResult<HealthDay> {
    time_zone(&args.tz)?;
    svc.on_vault(move |vault| vault.health_today(args.date, &args.tz).map(scrub_day)).await
}

async fn health_dashboard(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: DashboardQuery,
) -> CommandResult<HealthDashboard> {
    let tz = args.tz.unwrap_or_default();
    time_zone(&tz)?;
    if !matches!(args.days, 7 | 30 | 90) {
        return Err(CommandError::new(codes::INVALID, "days is 7, 30 or 90"));
    }
    svc.on_vault(move |vault| vault.health_dashboard(args.date, args.days, &tz)).await
}

async fn health_series(svc: Arc<Service>, _ctx: Ctx, args: Series) -> CommandResult<SeriesResult> {
    let query = args.query;
    time_zone(&query.tz)?;
    dates(query.from, query.to)?;
    svc.on_vault(move |vault| vault.health_series(&query)).await
}

async fn health_samples(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Samples,
) -> CommandResult<Vec<SamplePoint>> {
    let Samples { metric, from, to } = args;
    instants(from, to, MAX_SAMPLE_DAYS)?;
    svc.on_vault(move |vault| vault.health_samples(metric, from, to)).await
}

async fn health_latest(svc: Arc<Service>, _ctx: Ctx, args: LatestOf) -> CommandResult<Vec<Latest>> {
    if args.metrics.len() > MAX_METRICS {
        return Err(CommandError::new(
            codes::INVALID,
            format!("at most {MAX_METRICS} metrics at once"),
        ));
    }
    svc.on_vault(move |vault| vault.health_latest(&args.metrics, args.on)).await
}

/// A reading typed in here -- a weight, a fingerstick, a blood pressure.
async fn add_health_reading(svc: Arc<Service>, _ctx: Ctx, args: Reading) -> CommandResult<()> {
    time_zone(&args.reading.tz)?;
    svc.on_vault(move |vault| vault.add_health_reading(&args.reading)).await
}

/// Delete one metric's samples in a range, and only one source's if asked.
/// Answers how many went.
async fn delete_health_samples(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: DeleteSamples,
) -> CommandResult<u64> {
    let DeleteSamples { metric, from, to, source } = args;
    if from > to {
        return Err(CommandError::new(codes::INVALID, "the start comes after the end"));
    }
    if let Some(source) = &source {
        query_text(source)?;
    }
    svc.on_vault(move |vault| vault.delete_health_samples(metric, from, to, source.as_deref()))
        .await
}

async fn health_activity(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Between,
) -> CommandResult<Vec<ActivityDay>> {
    between(&args)?;
    svc.on_vault(move |vault| vault.health_activity(args.from, args.to, &args.tz)).await
}

async fn health_sleep(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Between,
) -> CommandResult<Vec<SleepNight>> {
    between(&args)?;
    svc.on_vault(move |vault| vault.health_sleep(args.from, args.to, &args.tz)).await
}

async fn health_glucose(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Between,
) -> CommandResult<GlucoseReport> {
    between(&args)?;
    svc.on_vault(move |vault| vault.health_glucose(args.from, args.to, &args.tz)).await
}

async fn health_nutrition(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Between,
) -> CommandResult<Vec<NutritionDay>> {
    between(&args)?;
    svc.on_vault(move |vault| vault.health_nutrition(args.from, args.to, &args.tz)).await
}

async fn health_day_timeline(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Day,
) -> CommandResult<DayTimeline> {
    time_zone(&args.tz)?;
    svc.on_vault(move |vault| vault.health_day_timeline(args.date, &args.tz).map(scrub_timeline))
        .await
}

// ---- workouts --------------------------------------------------------------

async fn list_workouts(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Instants,
) -> CommandResult<Vec<Workout>> {
    instants(args.from, args.to, MAX_RANGE_DAYS)?;
    svc.on_vault_listing(move |vault| {
        Ok(vault.list_workouts(args.from, args.to)?.into_iter().map(scrub_workout).collect())
    })
    .await
}

async fn get_workout(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Ref<WorkoutId>,
) -> CommandResult<WorkoutDetail> {
    svc.on_vault(move |vault| {
        let mut detail = vault.workout_detail(args.id)?;
        detail.workout = scrub_workout(detail.workout);
        Ok(detail)
    })
    .await
}

async fn save_workout(svc: Arc<Service>, _ctx: Ctx, args: SaveWorkout) -> CommandResult<Workout> {
    svc.on_vault(move |vault| vault.save_workout(&args.workout).map(scrub_workout)).await
}

async fn delete_workout(svc: Arc<Service>, _ctx: Ctx, args: Ref<WorkoutId>) -> CommandResult<()> {
    svc.on_vault(move |vault| vault.delete_workout(args.id)).await
}

// ---- medications and doses -------------------------------------------------

async fn list_medications(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<Vec<Medication>> {
    svc.on_vault_listing(|vault| vault.list_medications()).await
}

async fn save_medication(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SaveMedication,
) -> CommandResult<Medication> {
    svc.on_vault(move |vault| vault.save_medication(&args.medication)).await
}

/// Delete a medication and every dose logged against it.
async fn delete_medication(
    svc: Arc<Service>,
    ctx: Ctx,
    args: Ref<MedicationId>,
) -> CommandResult<()> {
    svc.on_vault(move |vault| vault.delete_medication(args.id)).await?;
    also(&svc, &ctx, Kind::Dose, Op::Deleted);
    Ok(())
}

async fn list_doses(svc: Arc<Service>, _ctx: Ctx, args: DoseRange) -> CommandResult<Vec<Dose>> {
    instants(args.from, args.to, MAX_RANGE_DAYS)?;
    svc.on_vault_listing(move |vault| vault.list_doses(args.from, args.to, args.medication_id))
        .await
}

/// Log a dose taken or skipped. A taken one comes off the medication's
/// supply, which is announced as the medication changing.
async fn log_dose(svc: Arc<Service>, ctx: Ctx, args: SaveDose) -> CommandResult<Dose> {
    let dose = svc.on_vault(move |vault| vault.log_dose(&args.dose)).await?;
    also(&svc, &ctx, Kind::Medication, Op::Updated);
    Ok(dose)
}

async fn delete_dose(svc: Arc<Service>, _ctx: Ctx, args: Ref<DoseId>) -> CommandResult<()> {
    svc.on_vault(move |vault| vault.delete_dose(args.id)).await
}

async fn doses_due(svc: Arc<Service>, _ctx: Ctx, args: Day) -> CommandResult<Vec<DueDose>> {
    time_zone(&args.tz)?;
    svc.on_vault(move |vault| vault.doses_due(args.date, &args.tz)).await
}

async fn medication_alerts(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Between,
) -> CommandResult<Vec<RuleAlert>> {
    between(&args)?;
    svc.on_vault(move |vault| vault.medication_alerts(args.from, args.to, &args.tz)).await
}

async fn medication_adherence(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: AdherenceOf,
) -> CommandResult<Adherence> {
    time_zone(&args.tz)?;
    dates(args.from, args.to)?;
    svc.on_vault(move |vault| {
        vault.medication_adherence(args.medication_id, args.from, args.to, &args.tz)
    })
    .await
}

// ---- allergies -------------------------------------------------------------

async fn list_allergies(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<Vec<Allergy>> {
    svc.on_vault_listing(|vault| vault.list_allergies()).await
}

async fn save_allergy(svc: Arc<Service>, _ctx: Ctx, args: SaveAllergy) -> CommandResult<Allergy> {
    svc.on_vault(move |vault| vault.save_allergy(&args.allergy)).await
}

async fn delete_allergy(svc: Arc<Service>, _ctx: Ctx, args: Ref<AllergyId>) -> CommandResult<()> {
    svc.on_vault(move |vault| vault.delete_allergy(args.id)).await
}

// ---- conditions ------------------------------------------------------------

async fn list_conditions(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<Vec<Condition>> {
    svc.on_vault_listing(|vault| vault.list_conditions()).await
}

async fn save_condition(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SaveCondition,
) -> CommandResult<Condition> {
    svc.on_vault(move |vault| vault.save_condition(&args.condition)).await
}

/// Delete a condition. Medications and documents that named it lose the
/// reference, and with `removeTrackers` the trackers its plan made go too.
async fn delete_condition(svc: Arc<Service>, ctx: Ctx, args: DeleteCondition) -> CommandResult<()> {
    let DeleteCondition { id, remove_trackers } = args;
    svc.on_vault(move |vault| vault.delete_condition(id, remove_trackers)).await?;
    also(&svc, &ctx, Kind::Medication, Op::Updated);
    also(&svc, &ctx, Kind::HealthDocument, Op::Updated);
    if remove_trackers {
        also(&svc, &ctx, Kind::Tracker, Op::Deleted);
    }
    Ok(())
}

/// The templates the "Add a condition" screen offers. A copy of the code's
/// own list, so it needs an open vault only because the facade lives on one.
async fn condition_templates(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<Vec<TemplateInfo>> {
    Ok(svc.require()?.condition_templates())
}

/// Create a condition from a template as the person ticked it. The symptom
/// trackers it creates are announced beside the condition.
async fn apply_condition_template(
    svc: Arc<Service>,
    ctx: Ctx,
    args: ApplyTemplate,
) -> CommandResult<Condition> {
    let ApplyTemplate { template, choice } = args;
    let condition =
        svc.on_vault(move |vault| vault.apply_condition_template(template, &choice)).await?;
    also(&svc, &ctx, Kind::Tracker, Op::Created);
    Ok(condition)
}

async fn condition_report(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ConditionAt,
) -> CommandResult<ConditionReport> {
    time_zone(&args.tz)?;
    svc.on_vault(move |vault| vault.condition_report(args.id, args.date, &args.tz)).await
}

// ---- labs ------------------------------------------------------------------

async fn list_labs(svc: Arc<Service>, _ctx: Ctx, args: Labs) -> CommandResult<Vec<LabResult>> {
    if let Some(key) = &args.key {
        query_text(key)?;
    }
    svc.on_vault_listing(move |vault| vault.list_labs(args.key.as_deref())).await
}

async fn save_lab(svc: Arc<Service>, _ctx: Ctx, args: SaveLab) -> CommandResult<LabResult> {
    svc.on_vault(move |vault| vault.save_lab(&args.lab)).await
}

async fn delete_lab(svc: Arc<Service>, _ctx: Ctx, args: Ref<LabResultId>) -> CommandResult<()> {
    svc.on_vault(move |vault| vault.delete_lab(args.id)).await
}

async fn lab_trends(svc: Arc<Service>, _ctx: Ctx, _args: Nothing) -> CommandResult<Vec<LabTrend>> {
    svc.on_vault(|vault| vault.lab_trends()).await
}

// ---- documents -------------------------------------------------------------

async fn list_health_documents(
    svc: Arc<Service>,
    _ctx: Ctx,
    _args: Nothing,
) -> CommandResult<Vec<HealthDocument>> {
    svc.on_vault_listing(|vault| vault.list_health_documents()).await
}

async fn get_health_document(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Ref<HealthDocumentId>,
) -> CommandResult<HealthDocument> {
    svc.on_vault(move |vault| vault.get_health_document(args.id)).await
}

/// A new document from files the interface has already uploaded.
async fn add_health_document(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: AddDocument,
) -> CommandResult<HealthDocument> {
    let AddDocument { title, kind, date, files } = args;
    if title.chars().count() > MAX_TITLE {
        return Err(CommandError::new(codes::INVALID, "that title is too long"));
    }
    if files.len() > MAX_FILES {
        return Err(CommandError::new(
            codes::TOO_LARGE,
            format!("at most {MAX_FILES} files in one document"),
        ));
    }
    svc.on_vault(move |vault| vault.add_health_document(&title, kind, date, &files)).await
}

async fn save_health_document(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SaveDocument,
) -> CommandResult<HealthDocument> {
    svc.on_vault(move |vault| vault.save_health_document(&args.document)).await
}

/// Delete a document. Its results go with it, or lose the reference.
async fn delete_health_document(
    svc: Arc<Service>,
    ctx: Ctx,
    args: DeleteDocument,
) -> CommandResult<()> {
    let DeleteDocument { id, delete_labs } = args;
    svc.on_vault(move |vault| vault.delete_health_document(id, delete_labs)).await?;
    also(&svc, &ctx, Kind::LabResult, if delete_labs { Op::Deleted } else { Op::Updated });
    Ok(())
}

/// Have the large model read lab results out of a document. They wait on
/// the document for the person to accept; nothing is saved as a result here.
async fn extract_health_document(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: ExtractDocument,
) -> CommandResult<HealthDocument> {
    let ExtractDocument { id, text } = args;
    if text.as_ref().is_some_and(|t| t.len() > MAX_DOCUMENT_TEXT) {
        return Err(CommandError::new(
            codes::TOO_LARGE,
            "that document’s text is too long to read in one go",
        ));
    }
    let vault = svc.require_unlocked()?;
    extract::extract(&svc, vault, id, text).await
}

/// Save the results the person reviewed, as results pointing at the
/// document, and clear them from its waiting list.
async fn accept_document_labs(
    svc: Arc<Service>,
    ctx: Ctx,
    args: AcceptLabs,
) -> CommandResult<Vec<LabResult>> {
    let AcceptLabs { id, labs } = args;
    if labs.len() > MAX_LABS {
        return Err(CommandError::new(
            codes::TOO_LARGE,
            format!("at most {MAX_LABS} results at once"),
        ));
    }
    let saved = svc.on_vault(move |vault| vault.accept_document_labs(id, &labs)).await?;
    also(&svc, &ctx, Kind::HealthDocument, Op::Updated);
    Ok(saved)
}

// ---- mind ------------------------------------------------------------------

async fn list_health_entries(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: EntriesQuery,
) -> CommandResult<Vec<HealthEntry>> {
    let to = args.to.unwrap_or_else(Timestamp::now);
    let from = args.from.unwrap_or_else(|| {
        to.checked_sub(SignedDuration::from_hours(24 * (MAX_RANGE_DAYS - 1))).unwrap_or(to)
    });
    instants(from, to, MAX_RANGE_DAYS)?;
    let mut kinds = Vec::new();
    for word in args.kinds.unwrap_or_default() {
        match word.trim() {
            "mood" | "checkin" | "pain" | "injury" => kinds.push(word.trim().to_string()),
            other => {
                return Err(CommandError::new(
                    codes::INVALID,
                    format!("{other:?} is not a kind of health entry"),
                ));
            }
        }
    }
    let mut rows = svc.on_vault_listing(move |vault| vault.list_health_entries(from, to)).await?;
    if !kinds.is_empty() {
        rows.retain(|entry| kinds.iter().any(|k| k == entry.kind_key()));
    }
    Ok(rows)
}

async fn save_health_entry(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SaveHealthEntry,
) -> CommandResult<HealthEntry> {
    svc.on_vault(move |vault| vault.save_health_entry(&args.entry)).await
}

async fn delete_health_entry(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Ref<HealthEntryId>,
) -> CommandResult<()> {
    svc.on_vault(move |vault| vault.delete_health_entry(args.id)).await
}

// ---- body check-ins --------------------------------------------------------

async fn list_body_checkins(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: CheckinsQuery,
) -> CommandResult<Vec<BodyCheckin>> {
    if let (Some(from), Some(to)) = (args.from, args.to)
        && from > to
    {
        return Err(CommandError::new(codes::INVALID, "the start comes after the end"));
    }
    svc.on_vault_listing(move |vault| vault.list_body_checkins(args.from, args.to)).await
}

async fn estimate_body_checkin(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: EstimateBodyCheckin,
) -> CommandResult<BodyEstimate> {
    let vault = svc.require_unlocked()?;
    body::estimate(&svc, vault, args.photos).await
}

async fn save_body_checkin(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: SaveBodyCheckin,
) -> CommandResult<BodyCheckin> {
    svc.on_vault(move |vault| vault.save_body_checkin(&args.checkin)).await
}

async fn delete_body_checkin(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Ref<BodyCheckinId>,
) -> CommandResult<()> {
    svc.on_vault(move |vault| vault.delete_body_checkin(args.id)).await
}

async fn mind_summary(svc: Arc<Service>, _ctx: Ctx, args: MindRange) -> CommandResult<MindSummary> {
    dates(args.from, args.to)?;
    svc.on_vault(move |vault| vault.mind_summary(args.from, args.to)).await
}

async fn log_meditation(svc: Arc<Service>, _ctx: Ctx, args: Meditation) -> CommandResult<()> {
    let at = args.at.unwrap_or_else(Timestamp::now);
    svc.on_vault(move |vault| vault.log_meditation(at, args.minutes)).await
}

// ---- foods and meals -------------------------------------------------------

async fn list_foods(svc: Arc<Service>, _ctx: Ctx, args: Query) -> CommandResult<Vec<Food>> {
    let query = query_text(&args.query)?;
    svc.on_vault_listing(move |vault| vault.list_foods(&query)).await
}

async fn save_food(svc: Arc<Service>, _ctx: Ctx, args: SaveFood) -> CommandResult<Food> {
    svc.on_vault(move |vault| vault.save_food(&args.food)).await
}

async fn delete_food(svc: Arc<Service>, _ctx: Ctx, args: Ref<FoodId>) -> CommandResult<()> {
    svc.on_vault(move |vault| vault.delete_food(args.id)).await
}

/// Search this vault's foods and then FoodData Central. Only the text leaves
/// the machine, and not from a locked vault.
async fn search_foods(svc: Arc<Service>, _ctx: Ctx, args: Query) -> CommandResult<Vec<FoodHit>> {
    let query = query_text(&args.query)?;
    let vault = svc.require_unlocked()?;
    if query.is_empty() {
        return Ok(Vec::new());
    }
    food::search(&svc, vault, &query).await
}

/// Look a barcode up: this vault's foods, then Open Food Facts, then
/// FoodData Central's branded ones. `None` when nobody knows it.
async fn lookup_barcode(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Barcode,
) -> CommandResult<Option<FoodHit>> {
    let code = args.code.trim();
    if !(8..=14).contains(&code.len()) || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Err(CommandError::new(codes::INVALID, "that is not a barcode"));
    }
    let vault = svc.require_unlocked()?;
    food::barcode(&svc, vault, code).await
}

async fn list_meals(svc: Arc<Service>, _ctx: Ctx, args: Instants) -> CommandResult<Vec<Meal>> {
    instants(args.from, args.to, MAX_RANGE_DAYS)?;
    svc.on_vault_listing(move |vault| vault.list_meals(args.from, args.to)).await
}

/// Save a meal. Each food it names has its last use moved on, which is
/// announced as the food changing.
async fn save_meal(svc: Arc<Service>, ctx: Ctx, args: SaveMeal) -> CommandResult<Meal> {
    let meal = svc.on_vault(move |vault| vault.save_meal(&args.meal)).await?;
    also(&svc, &ctx, Kind::Food, Op::Updated);
    Ok(meal)
}

async fn delete_meal(svc: Arc<Service>, _ctx: Ctx, args: Ref<MealId>) -> CommandResult<()> {
    svc.on_vault(move |vault| vault.delete_meal(args.id)).await
}

/// A meal worked out from words, a photo or both, and again from what was said
/// to be wrong with it. Every item is marked `estimated`; nothing is saved.
async fn estimate_meal(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: EstimateMeal,
) -> CommandResult<MealEstimate> {
    let vault = svc.require_unlocked()?;
    let EstimateMeal { words, photo, change, items } = args;
    meal::estimate(vault, meal::Ask { words, photo, change, items }).await
}

/// The foods of a photographed plate, as an app from before `estimate_meal`
/// asks for them.
async fn estimate_meal_photo(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Photo,
) -> CommandResult<Vec<MealItem>> {
    let vault = svc.require_unlocked()?;
    let ask = meal::Ask { photo: Some(args.photo), ..meal::Ask::default() };
    Ok(meal::estimate(vault, ask).await?.items.into_iter().map(|g| g.item).collect())
}

/// The supplement's name, brand, serving and what one serving holds, read
/// from a photograph of its label. Lines that cannot be placed are kept apart.
async fn read_supplement_label(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Photo,
) -> CommandResult<SupplementLabel> {
    let vault = svc.require_unlocked()?;
    label::read(vault, args.photo).await
}

async fn meal_response(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Ref<MealId>,
) -> CommandResult<MealResponse> {
    svc.on_vault(move |vault| vault.meal_response(args.id)).await
}

// ---- a visit ---------------------------------------------------------------

/// A page for a clinic visit, written by the large model from the vault's
/// own numbers.
async fn health_visit_brief(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: Brief,
) -> CommandResult<VisitBrief> {
    time_zone(&args.tz)?;
    let vault = svc.require_unlocked()?;
    brief::write(&svc, vault, args.condition_id, args.since, args.tz).await
}

// ---- what a command answers without ----------------------------------------

fn scrub_workout(mut workout: Workout) -> Workout {
    workout.external_id.clear();
    workout
}

fn scrub_day(mut day: HealthDay) -> HealthDay {
    day.workouts = day.workouts.into_iter().map(scrub_workout).collect();
    day
}

fn scrub_timeline(mut timeline: DayTimeline) -> DayTimeline {
    timeline.workouts = timeline.workouts.into_iter().map(scrub_workout).collect();
    timeline
}

// ---- cascades --------------------------------------------------------------

/// Announce the records a command's vault call touched of `kind`, beside the
/// one its own `change:` names. Nothing is raised when it touched none.
fn also(svc: &Arc<Service>, ctx: &Ctx, kind: Kind, op: Op) {
    crate::events::emit_touched(
        svc.events().as_ref(),
        ctx.origin(),
        &crate::touched::current(),
        kind,
        op,
    );
}

// ---- checks at the edge ----------------------------------------------------

/// Refuse a time zone name longer than any IANA one. Whether it names a
/// zone at all is the vault's to say.
fn time_zone(tz: &str) -> CommandResult<()> {
    if tz.chars().count() > MAX_TZ {
        return Err(CommandError::new(codes::INVALID, "that is not a time zone"));
    }
    Ok(())
}

/// Refuse a search, a filter or a source's name longer than anything a
/// screen sends, and give it back trimmed.
fn query_text(text: &str) -> CommandResult<String> {
    if text.chars().count() > MAX_QUERY {
        return Err(CommandError::new(codes::INVALID, format!("at most {MAX_QUERY} characters")));
    }
    Ok(text.trim().to_string())
}

/// Refuse local dates that run backwards or cover more than
/// [`MAX_RANGE_DAYS`].
fn dates(from: Date, to: Date) -> CommandResult<()> {
    if from > to {
        return Err(CommandError::new(codes::INVALID, "the start comes after the end"));
    }
    if i64::from((to - from).get_days()) + 1 > MAX_RANGE_DAYS {
        return Err(CommandError::new(
            codes::INVALID,
            format!("at most {MAX_RANGE_DAYS} days at once"),
        ));
    }
    Ok(())
}

/// [`dates`] and [`time_zone`] for the commands that take both.
fn between(args: &Between) -> CommandResult<()> {
    time_zone(&args.tz)?;
    dates(args.from, args.to)
}

/// Refuse instants that run backwards or are more than `days` apart.
fn instants(from: Timestamp, to: Timestamp, days: i64) -> CommandResult<()> {
    if from > to {
        return Err(CommandError::new(codes::INVALID, "the start comes after the end"));
    }
    if to.duration_since(from) > SignedDuration::from_hours(24 * days) {
        return Err(CommandError::new(codes::INVALID, format!("at most {days} days at once")));
    }
    Ok(())
}

pub static COMMANDS: &[crate::command::Command] = &[
    // ---- the catalogue and the settings ----
    command! {
        name: "health_catalog", scope: Health, effect: Read,
        args: Nothing, returns: "MetricEntry[]", signature: &[],
        run: health_catalog,
    },
    command! {
        name: "health_settings", scope: Health, effect: Read,
        args: Nothing, returns: "HealthSettings", signature: &[],
        run: health_settings,
    },
    command! {
        name: "nutrient_catalog", scope: Health, effect: Read,
        args: Nothing, returns: "MicroInfo[]", signature: &[],
        run: nutrient_catalog,
    },
    command! {
        name: "search_food_references", scope: Health, effect: Read,
        args: FoodReferenceQuery, returns: "FoodMatch[]",
        signature: &[("query", "string", true), ("limit", "number | null", false)],
        run: search_food_references,
    },
    command! {
        name: "save_health_settings", scope: Health, effect: Write,
        change: Settings / Updated,
        args: SaveSettings, returns: "void",
        signature: &[("settings", "HealthSettings", true)],
        run: save_health_settings,
    },
    command! {
        name: "exercise_library", scope: Health, effect: Read,
        args: ExerciseLibraryQuery, returns: "ExerciseInfo[]",
        signature: &[
            ("query", "string | null", false),
            ("muscle", "Muscle | null", false),
            ("commonOnly", "boolean", false),
            ("limit", "number | null", false),
        ],
        run: exercise_library,
    },
    command! {
        name: "training_summary", scope: Health, effect: Read,
        args: TrainingRange, returns: "TrainingSummary",
        signature: &[("from", "string", true), ("to", "string", true)],
        run: training_summary,
    },
    command! {
        name: "exercise_history", scope: Health, effect: Read,
        args: ExerciseHistoryQuery, returns: "ExerciseSession[]",
        signature: &[("exercise", "string", true), ("limit", "number | null", false)],
        run: exercise_history,
    },
    command! {
        name: "health_readiness", scope: Health, effect: Read,
        args: ReadinessQuery, returns: "Readiness",
        signature: &[("date", "string", true)],
        run: health_readiness,
    },
    command! {
        name: "health_composition", scope: Health, effect: Read,
        args: ReadinessQuery, returns: "BodyComposition",
        signature: &[("date", "string", true)],
        run: health_composition,
    },
    command! {
        name: "workout_zones", scope: Health, effect: Read,
        args: Ref<WorkoutId>, returns: "WorkoutZones",
        signature: &[("id", "WorkoutId", true)],
        run: workout_zones,
    },
    command! {
        name: "save_own_exercise", scope: Health, effect: Write,
        change: Settings / Updated,
        id: |a: &SaveOwnExercise| (!a.exercise.id.is_empty()).then(|| a.exercise.id.clone()),
        args: SaveOwnExercise, returns: "OwnExercise",
        signature: &[("exercise", "OwnExercise", true)],
        run: save_own_exercise,
    },
    command! {
        name: "delete_own_exercise", scope: Health, effect: Destructive,
        change: Settings / Updated,
        id: |a: &Ref<String>| Some(a.id.clone()),
        records: Says("Deleted an exercise of your own"),
        args: Ref<String>, returns: "void",
        signature: &[("id", "string", true)],
        run: delete_own_exercise,
    },
    command! {
        name: "save_training_routine", scope: Health, effect: Write,
        change: Settings / Updated,
        id: |a: &SaveTrainingRoutine| {
            (!a.routine.id.is_empty()).then(|| a.routine.id.clone())
        },
        args: SaveTrainingRoutine, returns: "TrainingRoutine",
        signature: &[("routine", "TrainingRoutine", true)],
        run: save_training_routine,
    },
    command! {
        name: "delete_training_routine", scope: Health, effect: Destructive,
        change: Settings / Updated,
        id: |a: &Ref<String>| Some(a.id.clone()),
        records: Says("Deleted a training routine"),
        args: Ref<String>, returns: "void",
        signature: &[("id", "string", true)],
        run: delete_training_routine,
    },
    // ---- sources ----
    command! {
        name: "list_health_sources", scope: Health, effect: Read,
        args: Nothing, returns: "HealthSource[]", signature: &[],
        run: list_health_sources,
    },
    command! {
        name: "save_health_source", scope: Health, effect: Write,
        change: HealthSource / Updated,
        id: |a: &SaveSource| Some(a.source.id.to_string()),
        args: SaveSource, returns: "HealthSource",
        signature: &[("source", "HealthSource", true)],
        run: save_health_source,
    },
    command! {
        name: "delete_health_source", scope: Health, effect: Destructive,
        change: HealthSource / Deleted,
        id: |a: &Ref<HealthSourceId>| Some(a.id.to_string()),
        records: Deletes("a health source", "health sources", HealthSource),
        args: Ref<HealthSourceId>, returns: "void",
        signature: &[("id", "HealthSourceId", true)],
        run: delete_health_source,
    },
    // ---- the phone app's own health ----
    //
    // A phone binds a source to itself, then sends what it read into it.
    // Connecting announces the sources list without an id: the source it
    // answers may be new, and its id is not known until it is made.
    // Recording is never with an id: samples are written by the thousand,
    // and what a window does about any of them is reload what it shows.
    command! {
        name: "connect_phone_health", scope: Health, effect: Write,
        change: HealthSource / Updated,
        args: ConnectPhone, returns: "HealthSource",
        signature: &[("connector", "Connector", true), ("name", "string", true)],
        run: connect_phone_health,
    },
    command! {
        name: "record_phone_health", scope: HealthIngest, effect: Write,
        change: HealthSample / Updated,
        // The phone app sending what HealthKit or Health Connect gathered -- a
        // watch's heart rate from the night, steps counted in a pocket -- on its own
        // timer and whenever it comes to the front. Health arriving while somebody
        // slept is not somebody at the vault, and a phone left on with the app
        // running would otherwise keep the key in memory for as long as it had a
        // watch to read.
        idle: true,
        // Health's sample writes declare `HealthSample`, which names no record:
        // samples are filed by the thousand into series days, and the collector sees
        // only the records a write touched beside them -- the source whose status
        // moved, a workout, a dose. A push of nothing new touches only its source.
        // See `Vault::ingest_health`.
        unchecked_change: true,
        args: PhonePush, returns: "HealthIngestReport",
        signature: &[("sourceId", "HealthSourceId", true), ("batch", "PhoneHealthBatch", true)],
        run: record_phone_health,
    },
    // ---- connectors ----
    //
    // Connecting stores a password for an account elsewhere, so it wants
    // `all`, as the food-lookup key does. It announces the sources list
    // without an id: the source it answers may be new. Fetching and
    // importing write readings, announced as a push is: never with an id.
    command! {
        name: "health_connectors", scope: Health, effect: Read,
        args: Nothing, returns: "ConnectorInfo[]", signature: &[],
        run: health_connectors,
    },
    command! {
        name: "connect_health_source", scope: All, effect: Write,
        change: HealthSource / Updated,
        records: Says("Connected a health source"),
        args: ConnectHealthSource, returns: "HealthConnect",
        signature: &[
            ("connector", "Connector", true),
            ("fields", "SignInFields", true),
            ("choice", "string | null", false),
            ("sourceId", "HealthSourceId | null", false),
            ("name", "string | null", false),
        ],
        run: connect_health_source,
    },
    command! {
        name: "sync_health_source", scope: Health, effect: Write,
        change: HealthSample / Updated,
        // `HealthSample` names no record: see `record_phone_health`.
        unchecked_change: true,
        args: Ref<HealthSourceId>, returns: "HealthIngestReport",
        signature: &[("id", "HealthSourceId", true)],
        run: sync_health_source,
    },
    command! {
        name: "import_health_file", scope: Health, effect: Write,
        change: HealthSample / Updated,
        records: Says("Imported health data"),
        // `HealthSample` names no record: see `record_phone_health`.
        unchecked_change: true,
        args: ImportHealthFile, returns: "HealthIngestReport",
        signature: &[
            ("connector", "Connector", true),
            ("content", "string", true),
            ("tz", "string", false),
            ("sourceId", "HealthSourceId | null", false),
        ],
        run: import_health_file,
    },
    // ---- the export import ----
    command! {
        name: "import_apple_health", scope: Health, effect: Write,
        change: HealthSample / Updated,
        records: Says("Imported Apple Health data"),
        args: ImportApple, returns: "ImportStatus",
        signature: &[
            ("path", "string", true),
            ("sourceId", "HealthSourceId | null", false),
        ],
        run: import_apple_health,
    },
    command! {
        name: "import_apple_health_file", scope: Health, effect: Write,
        change: HealthSample / Updated,
        records: Says("Imported Apple Health data"),
        args: ImportAppleFile, returns: "ImportStatus",
        signature: &[
            ("file", "FileId", true),
            ("sourceId", "HealthSourceId | null", false),
            ("trashAfter", "boolean", false),
        ],
        run: import_apple_health_file,
    },
    command! {
        name: "apple_import_status", scope: Health, effect: Read,
        args: Nothing, returns: "ImportStatus", signature: &[],
        run: apple_import_status,
    },
    // Writes nothing itself: the import it stops raises its own changes as
    // it ends. Announced here too so that a screen showing the import looks
    // again at once, and because a write that announces nothing has to say
    // so with `unannounced: true`.
    command! {
        name: "cancel_apple_import", scope: Health, effect: Write,
        change: HealthSample / Updated,
        // `HealthSample` names no record: see `record_phone_health`.
        unchecked_change: true,
        args: Nothing, returns: "boolean", signature: &[],
        run: cancel_apple_import,
    },
    // ---- the food-lookup key ----
    //
    // Setting or removing it needs the whole vault, not `health` alone: a
    // client narrowed to Health could otherwise put its own key in, and the
    // next food somebody looked up would be looked up under that client.
    command! {
        name: "health_keys", scope: Health, effect: Read,
        args: Nothing, returns: "HealthKeysInfo", signature: &[],
        run: health_keys,
    },
    command! {
        name: "save_health_keys", scope: All, effect: Write,
        change: Settings / Updated,
        sensitive: true,
        args: FdcKeys, returns: "void",
        signature: &[("fdcKey", "string", true)],
        run: save_health_keys,
    },
    command! {
        name: "clear_health_keys", scope: All, effect: Destructive,
        change: Settings / Updated,
        sensitive: true,
        records: Says("Removed the food database key"),
        args: Nothing, returns: "void", signature: &[],
        run: clear_health_keys,
    },
    // ---- samples and reports ----
    command! {
        name: "health_today", scope: Health, effect: Read,
        args: Day, returns: "HealthDay",
        signature: &[("date", "string", true), ("tz", "string", true)],
        run: health_today,
    },
    command! {
        name: "health_dashboard", scope: Health, effect: Read,
        args: DashboardQuery, returns: "HealthDashboard",
        signature: &[
            ("date", "string", true),
            ("days", "number", true),
            ("tz", "string", false),
        ],
        run: health_dashboard,
    },
    command! {
        name: "health_series", scope: Health, effect: Read,
        args: Series, returns: "SeriesResult",
        signature: &[("query", "SeriesQuery", true)],
        run: health_series,
    },
    command! {
        name: "health_samples", scope: Health, effect: Read,
        args: Samples, returns: "SamplePoint[]",
        signature: &[
            ("metric", "Metric", true),
            ("from", "string", true),
            ("to", "string", true),
        ],
        run: health_samples,
    },
    command! {
        name: "health_latest", scope: Health, effect: Read,
        args: LatestOf, returns: "Latest[]",
        signature: &[("metrics", "Metric[]", true), ("on", "string", true)],
        run: health_latest,
    },
    command! {
        name: "add_health_reading", scope: Health, effect: Write,
        change: HealthSample / Updated,
        records: Says("Added a health reading"),
        // `HealthSample` names no record: see `record_phone_health`.
        unchecked_change: true,
        args: Reading, returns: "void",
        signature: &[("reading", "ManualReading", true)],
        run: add_health_reading,
    },
    command! {
        name: "delete_health_samples", scope: Health, effect: Destructive,
        change: HealthSample / Deleted,
        records: Says("Deleted health readings"),
        // `HealthSample` names no record: see `record_phone_health`.
        unchecked_change: true,
        args: DeleteSamples, returns: "number",
        signature: &[
            ("metric", "Metric", true),
            ("from", "string", true),
            ("to", "string", true),
            ("source", "string | null", false),
        ],
        run: delete_health_samples,
    },
    command! {
        name: "health_activity", scope: Health, effect: Read,
        args: Between, returns: "ActivityDay[]",
        signature: &[
            ("from", "string", true),
            ("to", "string", true),
            ("tz", "string", true),
        ],
        run: health_activity,
    },
    command! {
        name: "health_sleep", scope: Health, effect: Read,
        args: Between, returns: "SleepNight[]",
        signature: &[
            ("from", "string", true),
            ("to", "string", true),
            ("tz", "string", true),
        ],
        run: health_sleep,
    },
    command! {
        name: "health_glucose", scope: Health, effect: Read,
        args: Between, returns: "GlucoseReport",
        signature: &[
            ("from", "string", true),
            ("to", "string", true),
            ("tz", "string", true),
        ],
        run: health_glucose,
    },
    command! {
        name: "health_nutrition", scope: Health, effect: Read,
        args: Between, returns: "NutritionDay[]",
        signature: &[
            ("from", "string", true),
            ("to", "string", true),
            ("tz", "string", true),
        ],
        run: health_nutrition,
    },
    command! {
        name: "health_day_timeline", scope: Health, effect: Read,
        args: Day, returns: "DayTimeline",
        signature: &[("date", "string", true), ("tz", "string", true)],
        run: health_day_timeline,
    },
    // ---- workouts ----
    command! {
        name: "list_workouts", scope: Health, effect: Read,
        args: Instants, returns: "Workout[]",
        signature: &[("from", "string", true), ("to", "string", true)],
        run: list_workouts,
    },
    command! {
        name: "get_workout", scope: Health, effect: Read,
        args: Ref<WorkoutId>, returns: "WorkoutDetail",
        signature: &[("id", "WorkoutId", true)],
        run: get_workout,
    },
    command! {
        name: "save_workout", scope: Health, effect: Write,
        change: Workout / Updated,
        id: |a: &SaveWorkout| Some(a.workout.id.to_string()),
        records: Saves("a workout", "workouts", Workout),
        args: SaveWorkout, returns: "Workout",
        signature: &[("workout", "Workout", true)],
        run: save_workout,
    },
    command! {
        name: "delete_workout", scope: Health, effect: Destructive,
        change: Workout / Deleted,
        id: |a: &Ref<WorkoutId>| Some(a.id.to_string()),
        records: Deletes("a workout", "workouts", Workout),
        args: Ref<WorkoutId>, returns: "void",
        signature: &[("id", "WorkoutId", true)],
        run: delete_workout,
    },
    // ---- medications and doses ----
    command! {
        name: "list_medications", scope: Health, effect: Read,
        args: Nothing, returns: "Medication[]", signature: &[],
        run: list_medications,
    },
    command! {
        name: "save_medication", scope: Health, effect: Write,
        change: Medication / Updated,
        id: |a: &SaveMedication| Some(a.medication.id.to_string()),
        records: Saves("a medication", "medications", Medication),
        args: SaveMedication, returns: "Medication",
        signature: &[("medication", "Medication", true)],
        run: save_medication,
    },
    command! {
        name: "delete_medication", scope: Health, effect: Destructive,
        change: Medication / Deleted,
        id: |a: &Ref<MedicationId>| Some(a.id.to_string()),
        records: Deletes("a medication", "medications", Medication),
        args: Ref<MedicationId>, returns: "void",
        signature: &[("id", "MedicationId", true)],
        run: delete_medication,
    },
    command! {
        name: "list_doses", scope: Health, effect: Read,
        args: DoseRange, returns: "Dose[]",
        signature: &[
            ("from", "string", true),
            ("to", "string", true),
            ("medicationId", "MedicationId | null", false),
        ],
        run: list_doses,
    },
    command! {
        name: "log_dose", scope: Health, effect: Write,
        change: Dose / Updated,
        id: |a: &SaveDose| Some(a.dose.id.to_string()),
        records: Says("Logged a dose"),
        args: SaveDose, returns: "Dose",
        signature: &[("dose", "Dose", true)],
        run: log_dose,
    },
    command! {
        name: "delete_dose", scope: Health, effect: Destructive,
        change: Dose / Deleted,
        id: |a: &Ref<DoseId>| Some(a.id.to_string()),
        records: Says("Deleted a dose"),
        args: Ref<DoseId>, returns: "void",
        signature: &[("id", "DoseId", true)],
        run: delete_dose,
    },
    command! {
        name: "doses_due", scope: Health, effect: Read,
        args: Day, returns: "DueDose[]",
        signature: &[("date", "string", true), ("tz", "string", true)],
        run: doses_due,
    },
    command! {
        name: "medication_alerts", scope: Health, effect: Read,
        args: Between, returns: "RuleAlert[]",
        signature: &[
            ("from", "string", true),
            ("to", "string", true),
            ("tz", "string", true),
        ],
        run: medication_alerts,
    },
    command! {
        name: "medication_adherence", scope: Health, effect: Read,
        args: AdherenceOf, returns: "Adherence",
        signature: &[
            ("medicationId", "MedicationId | null", false),
            ("from", "string", true),
            ("to", "string", true),
            ("tz", "string", true),
        ],
        run: medication_adherence,
    },
    // ---- allergies ----
    command! {
        name: "list_allergies", scope: Health, effect: Read,
        args: Nothing, returns: "Allergy[]", signature: &[],
        run: list_allergies,
    },
    command! {
        name: "save_allergy", scope: Health, effect: Write,
        change: Allergy / Updated,
        id: |a: &SaveAllergy| Some(a.allergy.id.to_string()),
        records: Saves("an allergy", "allergies", Allergy),
        args: SaveAllergy, returns: "Allergy",
        signature: &[("allergy", "Allergy", true)],
        run: save_allergy,
    },
    command! {
        name: "delete_allergy", scope: Health, effect: Destructive,
        change: Allergy / Deleted,
        id: |a: &Ref<AllergyId>| Some(a.id.to_string()),
        records: Deletes("an allergy", "allergies", Allergy),
        args: Ref<AllergyId>, returns: "void",
        signature: &[("id", "AllergyId", true)],
        run: delete_allergy,
    },
    // ---- conditions ----
    command! {
        name: "list_conditions", scope: Health, effect: Read,
        args: Nothing, returns: "Condition[]", signature: &[],
        run: list_conditions,
    },
    command! {
        name: "save_condition", scope: Health, effect: Write,
        change: Condition / Updated,
        id: |a: &SaveCondition| Some(a.condition.id.to_string()),
        records: Saves("a condition", "conditions", Condition),
        args: SaveCondition, returns: "Condition",
        signature: &[("condition", "Condition", true)],
        run: save_condition,
    },
    command! {
        name: "delete_condition", scope: Health, effect: Destructive,
        change: Condition / Deleted,
        id: |a: &DeleteCondition| Some(a.id.to_string()),
        records: Deletes("a condition", "conditions", Condition),
        args: DeleteCondition, returns: "void",
        signature: &[("id", "ConditionId", true), ("removeTrackers", "boolean", true)],
        run: delete_condition,
    },
    command! {
        name: "condition_templates", scope: Health, effect: Read,
        args: Nothing, returns: "TemplateInfo[]", signature: &[],
        run: condition_templates,
    },
    // No id: the condition is minted by the vault, so it did not exist when
    // the call began.
    command! {
        name: "apply_condition_template", scope: Health, effect: Write,
        change: Condition / Created,
        records: Says("Added a condition from a template"),
        args: ApplyTemplate, returns: "Condition",
        signature: &[
            ("template", "TemplateKey", true),
            ("choice", "TemplateChoice", true),
        ],
        run: apply_condition_template,
    },
    command! {
        name: "condition_report", scope: Health, effect: Read,
        args: ConditionAt, returns: "ConditionReport",
        signature: &[
            ("id", "ConditionId", true),
            ("date", "string", true),
            ("tz", "string", true),
        ],
        run: condition_report,
    },
    // ---- labs ----
    command! {
        name: "list_labs", scope: Health, effect: Read,
        args: Labs, returns: "LabResult[]",
        signature: &[("key", "string | null", false)],
        run: list_labs,
    },
    command! {
        name: "save_lab", scope: Health, effect: Write,
        change: LabResult / Updated,
        id: |a: &SaveLab| Some(a.lab.id.to_string()),
        records: Saves("a lab result", "lab results", LabResult),
        args: SaveLab, returns: "LabResult",
        signature: &[("lab", "LabResult", true)],
        run: save_lab,
    },
    command! {
        name: "delete_lab", scope: Health, effect: Destructive,
        change: LabResult / Deleted,
        id: |a: &Ref<LabResultId>| Some(a.id.to_string()),
        records: Deletes("a lab result", "lab results", LabResult),
        args: Ref<LabResultId>, returns: "void",
        signature: &[("id", "LabResultId", true)],
        run: delete_lab,
    },
    command! {
        name: "lab_trends", scope: Health, effect: Read,
        args: Nothing, returns: "LabTrend[]", signature: &[],
        run: lab_trends,
    },
    // ---- documents ----
    command! {
        name: "list_health_documents", scope: Health, effect: Read,
        args: Nothing, returns: "HealthDocument[]", signature: &[],
        run: list_health_documents,
    },
    command! {
        name: "get_health_document", scope: Health, effect: Read,
        args: Ref<HealthDocumentId>, returns: "HealthDocument",
        signature: &[("id", "HealthDocumentId", true)],
        run: get_health_document,
    },
    // No id: the document is minted by the vault.
    command! {
        name: "add_health_document", scope: Health, effect: Write,
        change: HealthDocument / Created,
        records: Says("Added a health document"),
        args: AddDocument, returns: "HealthDocument",
        signature: &[
            ("title", "string", true),
            ("kind", "DocKind", true),
            ("date", "string | null", false),
            ("files", "FileId[]", true),
        ],
        run: add_health_document,
    },
    command! {
        name: "save_health_document", scope: Health, effect: Write,
        change: HealthDocument / Updated,
        id: |a: &SaveDocument| Some(a.document.id.to_string()),
        records: Saves("a health document", "health documents", HealthDocument),
        args: SaveDocument, returns: "HealthDocument",
        signature: &[("document", "HealthDocument", true)],
        run: save_health_document,
    },
    command! {
        name: "delete_health_document", scope: Health, effect: Destructive,
        change: HealthDocument / Deleted,
        id: |a: &DeleteDocument| Some(a.id.to_string()),
        records: Deletes("a health document", "health documents", HealthDocument),
        args: DeleteDocument, returns: "void",
        signature: &[("id", "HealthDocumentId", true), ("deleteLabs", "boolean", true)],
        run: delete_health_document,
    },
    command! {
        name: "extract_health_document", scope: Health, effect: Write,
        change: HealthDocument / Updated,
        id: |a: &ExtractDocument| Some(a.id.to_string()),
        args: ExtractDocument, returns: "HealthDocument",
        signature: &[
            ("id", "HealthDocumentId", true),
            ("text", "string | null", false),
        ],
        run: extract_health_document,
    },
    // No ids: the results are minted by the vault from what was reviewed.
    command! {
        name: "accept_document_labs", scope: Health, effect: Write,
        change: LabResult / Created,
        records: Says("Added lab results from a document"),
        args: AcceptLabs, returns: "LabResult[]",
        signature: &[("id", "HealthDocumentId", true), ("labs", "LabResult[]", true)],
        run: accept_document_labs,
    },
    // ---- mind ----
    command! {
        name: "list_health_entries", scope: Health, effect: Read,
        args: EntriesQuery, returns: "HealthEntry[]",
        signature: &[
            ("from", "string | null", false),
            ("to", "string | null", false),
            ("kinds", "string[] | null", false),
        ],
        run: list_health_entries,
    },
    command! {
        name: "save_health_entry", scope: Health, effect: Write,
        change: HealthEntry / Updated,
        id: |a: &SaveHealthEntry| Some(a.entry.id.to_string()),
        records: Says("Saved a mood or pain entry"),
        args: SaveHealthEntry, returns: "HealthEntry",
        signature: &[("entry", "HealthEntry", true)],
        run: save_health_entry,
    },
    command! {
        name: "delete_health_entry", scope: Health, effect: Destructive,
        change: HealthEntry / Deleted,
        id: |a: &Ref<HealthEntryId>| Some(a.id.to_string()),
        records: Says("Deleted a mood or pain entry"),
        args: Ref<HealthEntryId>, returns: "void",
        signature: &[("id", "HealthEntryId", true)],
        run: delete_health_entry,
    },
    command! {
        name: "mind_summary", scope: Health, effect: Read,
        args: MindRange, returns: "MindSummary",
        signature: &[("from", "string", true), ("to", "string", true)],
        run: mind_summary,
    },
    command! {
        name: "log_meditation", scope: Health, effect: Write,
        change: HealthSample / Updated,
        args: Meditation, returns: "void",
        signature: &[("minutes", "number", true), ("at", "string | null", false)],
        run: log_meditation,
    },
    // ---- body check-ins ----
    command! {
        name: "list_body_checkins", scope: Health, effect: Read,
        args: CheckinsQuery, returns: "BodyCheckin[]",
        signature: &[
            ("from", "string | null", false),
            ("to", "string | null", false),
        ],
        run: list_body_checkins,
    },
    command! {
        name: "estimate_body_checkin", scope: Health, effect: Read,
        args: EstimateBodyCheckin, returns: "BodyEstimate",
        signature: &[("photos", "CheckinPhoto[]", true)],
        run: estimate_body_checkin,
    },
    command! {
        name: "save_body_checkin", scope: Health, effect: Write,
        change: BodyCheckin / Updated,
        id: |a: &SaveBodyCheckin| Some(a.checkin.id.to_string()),
        records: Saves("a body check-in", "body check-ins", BodyCheckin),
        args: SaveBodyCheckin, returns: "BodyCheckin",
        signature: &[("checkin", "BodyCheckin", true)],
        run: save_body_checkin,
    },
    command! {
        name: "delete_body_checkin", scope: Health, effect: Destructive,
        change: BodyCheckin / Deleted,
        id: |a: &Ref<BodyCheckinId>| Some(a.id.to_string()),
        records: Deletes("a body check-in", "body check-ins", BodyCheckin),
        args: Ref<BodyCheckinId>, returns: "void",
        signature: &[("id", "BodyCheckinId", true)],
        run: delete_body_checkin,
    },
    // ---- foods and meals ----
    command! {
        name: "list_foods", scope: Health, effect: Read,
        args: Query, returns: "Food[]",
        signature: &[("query", "string", true)],
        run: list_foods,
    },
    command! {
        name: "save_food", scope: Health, effect: Write,
        change: Food / Updated,
        id: |a: &SaveFood| Some(a.food.id.to_string()),
        records: Saves("a food", "foods", Food),
        args: SaveFood, returns: "Food",
        signature: &[("food", "Food", true)],
        run: save_food,
    },
    command! {
        name: "delete_food", scope: Health, effect: Destructive,
        change: Food / Deleted,
        id: |a: &Ref<FoodId>| Some(a.id.to_string()),
        records: Deletes("a food", "foods", Food),
        args: Ref<FoodId>, returns: "void",
        signature: &[("id", "FoodId", true)],
        run: delete_food,
    },
    command! {
        name: "search_foods", scope: Health, effect: Read,
        args: Query, returns: "FoodHit[]",
        signature: &[("query", "string", true)],
        run: search_foods,
    },
    command! {
        name: "lookup_barcode", scope: Health, effect: Read,
        args: Barcode, returns: "FoodHit | null",
        signature: &[("code", "string", true)],
        run: lookup_barcode,
    },
    command! {
        name: "list_meals", scope: Health, effect: Read,
        args: Instants, returns: "Meal[]",
        signature: &[("from", "string", true), ("to", "string", true)],
        run: list_meals,
    },
    command! {
        name: "save_meal", scope: Health, effect: Write,
        change: Meal / Updated,
        id: |a: &SaveMeal| Some(a.meal.id.to_string()),
        records: Says("Saved a meal"),
        args: SaveMeal, returns: "Meal",
        signature: &[("meal", "Meal", true)],
        run: save_meal,
    },
    command! {
        name: "delete_meal", scope: Health, effect: Destructive,
        change: Meal / Deleted,
        id: |a: &Ref<MealId>| Some(a.id.to_string()),
        records: Says("Deleted a meal"),
        args: Ref<MealId>, returns: "void",
        signature: &[("id", "MealId", true)],
        run: delete_meal,
    },
    command! {
        name: "estimate_meal", scope: Health, effect: Read,
        args: EstimateMeal, returns: "MealEstimate",
        signature: &[("words", "string", false), ("photo", "FileId | null", false),
            ("change", "string", false), ("items", "MealItem[]", false)],
        run: estimate_meal,
    },
    command! {
        name: "estimate_meal_photo", scope: Health, effect: Read,
        args: Photo, returns: "MealItem[]",
        signature: &[("photo", "FileId", true)],
        run: estimate_meal_photo,
    },
    command! {
        name: "read_supplement_label", scope: Health, effect: Read,
        args: Photo, returns: "SupplementLabel",
        signature: &[("photo", "FileId", true)],
        run: read_supplement_label,
    },
    command! {
        name: "meal_response", scope: Health, effect: Read,
        args: Ref<MealId>, returns: "MealResponse",
        signature: &[("id", "MealId", true)],
        run: meal_response,
    },
    // ---- a visit ----
    command! {
        name: "health_visit_brief", scope: Health, effect: Read,
        args: Brief, returns: "VisitBrief",
        signature: &[
            ("conditionId", "ConditionId | null", false),
            ("since", "string", true),
            ("tz", "string", true),
        ],
        run: health_visit_brief,
    },
];
