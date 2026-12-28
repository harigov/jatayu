//! The rules the vault applies to the data half of Health, over a real
//! SQLite backend: samples filed once however often, and from whomever,
//! they arrive; units made canonical on the way in and the impossible
//! refused; workouts upserted by what they are without undoing what a person
//! called them; paused sources; buckets; readings typed in; deletion; the
//! food-lookup key; health metrics as a tracker's source; and a phone's own
//! connection, bound to the phone, whose readings meet an export's as one.
//!
//! Samples are filed on fixed days in October 2026 and read back over the
//! same days in UTC. The tracker tests are the exception: a tracker counts
//! days where this computer is, so they record a few hours before the real
//! clock.

mod support;
use jatayu_core::measure::Access;
use support::vault;

use jatayu_core::health::connect::{apple, phone as native};
use jatayu_core::health::{
    Activity, BucketSize, Connector, EntryKind, ExerciseLog, HealthBatch, HealthEntry,
    HealthIngestReport, HealthKeys, HealthSettings, HealthSource, ManualReading, Meal, MealItem,
    Metric, Nutrients, OwnExercise, RawSample, RawWorkout, RoutePoint, RoutineItem, SamplePoint,
    SeriesQuery, SeriesResult, SetKind, SourceStatus, Stat, TrainingRoutine, WorkSet, Workout,
};
use jatayu_core::{
    Error, HealthEntryId, HealthSourceId, MealId, ReadingQuery, Tracker, TrackerKind,
    TrackerSource, Vault, WorkoutId,
};
use jiff::civil::{Date, date};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use std::sync::atomic::AtomicBool;

fn day(d: i8) -> Date {
    Date::constant(2026, 10, d)
}

/// `hour` o'clock UTC on October `d`, 2026.
fn at(d: i8, hour: i8) -> Timestamp {
    TimeZone::UTC.to_timestamp(date(2026, 10, d).at(hour, 0, 0, 0)).unwrap()
}

fn plus(at: Timestamp, secs: i64) -> Timestamp {
    at + SignedDuration::from_secs(secs)
}

/// An instant reading (a heart rate, a weight, a glucose).
fn sample(metric: Metric, at: Timestamp, value: f64, source: &str) -> RawSample {
    RawSample {
        metric,
        start: at,
        end: at,
        value,
        unit: String::new(),
        source: source.into(),
        offset_min: 0,
    }
}

/// A reading over a stretch of time (steps, energy).
fn lasting(metric: Metric, start: Timestamp, secs: i64, value: f64, source: &str) -> RawSample {
    RawSample { end: plus(start, secs), ..sample(metric, start, value, source) }
}

fn a_source(vault: &Vault, connector: Connector, name: &str) -> HealthSource {
    let now = Timestamp::now();
    let source = HealthSource {
        id: HealthSourceId::new(),
        connector,
        name: name.into(),
        paused: false,
        status: SourceStatus::default(),
        token_id: String::new(),
        fetched: false,
        created_at: now,
        updated_at: now,
    };
    vault.save_health_source(&source).unwrap()
}

fn phone(vault: &Vault) -> HealthSource {
    a_source(vault, Connector::HEALTH_AUTO_EXPORT, "Phone")
}

fn ingest(vault: &Vault, source: &HealthSource, samples: Vec<RawSample>) -> HealthIngestReport {
    vault.ingest_health(source.id, HealthBatch { samples, ..Default::default() }).unwrap()
}

fn values(points: &[SamplePoint]) -> Vec<f64> {
    points.iter().map(|p| p.value).collect()
}

fn heart_rate(vault: &Vault, from_day: i8, to_day: i8) -> Vec<f64> {
    values(&vault.health_samples(Metric::HeartRate, at(from_day, 0), at(to_day, 0)).unwrap())
}

// ---- samples ------------------------------------------------------------------

#[test]
fn a_batch_ingested_twice_is_stored_once() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    let batch = || {
        vec![
            sample(Metric::HeartRate, at(5, 8), 61.0, "Apple Watch"),
            sample(Metric::HeartRate, at(5, 9), 72.0, "Apple Watch"),
            sample(Metric::HeartRate, at(6, 9), 70.0, "Apple Watch"),
        ]
    };

    let once = ingest(&vault, &phone, batch());
    assert_eq!((once.samples_added, once.samples_duplicate, once.samples_rejected), (3, 0, 0));
    assert_eq!((once.first, once.last), (Some(at(5, 8)), Some(at(6, 9))));

    let twice = ingest(&vault, &phone, batch());
    assert_eq!((twice.samples_added, twice.samples_duplicate), (0, 3));
    assert_eq!(heart_rate(&vault, 5, 7), [61.0, 72.0, 70.0]);

    // The source says what it has brought: only what was new counts.
    let status = vault.health_source(phone.id).unwrap().status;
    assert_eq!(status.samples_total, 3);
    assert_eq!(status.devices, ["Apple Watch"]);
    assert!(status.last_received_at.is_some());
    assert_eq!(status.newest_sample_at, Some(at(6, 9)));
}

#[test]
fn the_same_reading_from_two_sources_is_stored_once() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let watch = a_source(&vault, Connector::APPLE_EXPORT, "Export");
    let phone = phone(&vault);

    ingest(&vault, &watch, vec![sample(Metric::HeartRate, at(5, 8), 61.0, "Apple Watch")]);
    let again = ingest(&vault, &phone, vec![sample(Metric::HeartRate, at(5, 8), 61.0, "iPhone")]);

    assert_eq!((again.samples_added, again.samples_duplicate), (0, 1));
    assert_eq!(heart_rate(&vault, 5, 6), [61.0]);
}

#[test]
fn a_weight_in_pounds_is_stored_in_kilograms() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    let mut pounds = sample(Metric::Weight, at(5, 7), 180.0, "Scale");
    pounds.unit = "lb".into();

    let report = ingest(&vault, &phone, vec![pounds]);

    assert_eq!(report.samples_added, 1);
    let held = vault.health_samples(Metric::Weight, at(5, 0), at(6, 0)).unwrap();
    assert_eq!(held.len(), 1);
    assert!((held[0].value - 81.6466).abs() < 0.01, "{}", held[0].value);
    assert_eq!(held[0].source, "Scale");
}

#[test]
fn an_implausible_sample_is_refused_and_counted() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    let backwards =
        RawSample { end: at(5, 7), ..sample(Metric::HeartRate, at(5, 8), 60.0, "Watch") };
    let too_long = lasting(Metric::Steps, at(5, 8), 40 * 3600, 100.0, "Watch");

    let report = ingest(
        &vault,
        &phone,
        vec![
            sample(Metric::Weight, at(5, 7), 70.0, "Scale"),
            // A unit mix-up: no one weighs five tonnes.
            sample(Metric::Weight, at(5, 8), 5000.0, "Scale"),
            sample(Metric::HeartRate, at(5, 9), f64::NAN, "Watch"),
            backwards,
            too_long,
        ],
    );

    assert_eq!((report.samples_added, report.samples_rejected), (1, 4));
    let weights = vault.health_samples(Metric::Weight, at(5, 0), at(6, 0)).unwrap();
    assert_eq!(values(&weights), [70.0]);
    assert!(heart_rate(&vault, 5, 6).is_empty());
}

#[test]
fn what_a_batch_could_not_place_is_reported_and_a_nameless_sample_takes_its_connections() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    let mut batch = HealthBatch {
        samples: vec![sample(Metric::HeartRate, at(5, 8), 61.0, "  ")],
        rejected: 2,
        ..Default::default()
    };
    batch.skip("HKQuantityTypeIdentifierMadeUp");
    batch.skip("HKQuantityTypeIdentifierMadeUp");

    let report = vault.ingest_health(phone.id, batch).unwrap();

    assert_eq!(report.skipped["HKQuantityTypeIdentifierMadeUp"], 2);
    assert_eq!((report.samples_added, report.samples_rejected), (1, 2));
    let held = vault.health_samples(Metric::HeartRate, at(5, 0), at(6, 0)).unwrap();
    assert_eq!(held[0].source, "Phone");
}

// ---- sources ------------------------------------------------------------------

#[test]
fn a_paused_source_is_refused_and_files_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    let paused = vault.save_health_source(&HealthSource { paused: true, ..phone.clone() }).unwrap();
    let batch = || HealthBatch {
        samples: vec![sample(Metric::HeartRate, at(5, 8), 61.0, "Watch")],
        ..Default::default()
    };

    let refused = vault.ingest_health(paused.id, batch()).unwrap_err();
    assert!(matches!(&refused, Error::Invalid(why) if why == "paused"), "{refused}");
    assert!(heart_rate(&vault, 5, 6).is_empty());
    assert_eq!(vault.health_source(paused.id).unwrap().status.last_received_at, None);

    vault.save_health_source(&HealthSource { paused: false, ..paused }).unwrap();
    assert_eq!(vault.ingest_health(phone.id, batch()).unwrap().samples_added, 1);
}

#[test]
fn a_push_to_a_source_that_is_not_there_is_not_found() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let unknown = HealthSourceId::new();
    let err = vault.ingest_health(unknown, HealthBatch::default()).unwrap_err();
    assert_eq!(err.code(), "not_found");
}

#[test]
fn a_source_keeps_the_status_arrival_gave_it() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    let batch = HealthBatch {
        samples: vec![sample(Metric::HeartRate, at(5, 8), 61.0, "Watch")],
        ..Default::default()
    };
    vault.ingest_health(phone.id, batch).unwrap();
    let stored = vault.health_source(phone.id).unwrap();
    assert_eq!(stored.status.samples_total, 1);

    // A person renames it; whatever status they send is not taken.
    let tampered = HealthSource {
        name: "  Renamed  ".into(),
        status: SourceStatus { samples_total: 999, ..Default::default() },
        ..stored.clone()
    };
    let saved = vault.save_health_source(&tampered).unwrap();
    assert_eq!(saved.name, "Renamed");
    assert_eq!(saved.status, stored.status);
    assert_eq!(vault.health_sources().unwrap().len(), 1);
    let blank = HealthSource { name: "   ".into(), ..stored.clone() };
    assert_eq!(vault.save_health_source(&blank).unwrap_err().code(), "invalid");

    // The binding of a phone source is the vault's to record, and the caller
    // of a save cannot change it.
    let meddled = HealthSource { token_id: "another".into(), ..stored.clone() };
    assert_eq!(vault.save_health_source(&meddled).unwrap().token_id, "");

    vault.delete_health_source(phone.id).unwrap();
    assert!(vault.health_sources().unwrap().is_empty());
    assert_eq!(heart_rate(&vault, 5, 6), [61.0], "what it brought stays");
}

// ---- workouts -----------------------------------------------------------------

fn run(name: &str, kcal: f64) -> RawWorkout {
    RawWorkout {
        activity: Activity::Running,
        name: name.into(),
        start: at(5, 7),
        end: at(5, 8),
        offset_min: 0,
        active_energy_kcal: Some(kcal),
        total_energy_kcal: None,
        distance_m: Some(5000.0),
        elevation_up_m: None,
        avg_hr: Some(150.0),
        max_hr: Some(175.0),
        effort: None,
        indoor: Some(false),
        source: "Apple Watch".into(),
        external_id: "w-1".into(),
        route: Vec::new(),
        heart_rate: Vec::new(),
    }
}

fn workouts(vault: &Vault, source: &HealthSource, list: Vec<RawWorkout>) -> HealthIngestReport {
    let batch = HealthBatch { workouts: list, ..Default::default() };
    vault.ingest_health(source.id, batch).unwrap()
}

fn listed(vault: &Vault) -> Vec<Workout> {
    vault.list_workouts(at(5, 0), at(7, 0)).unwrap()
}

#[test]
fn a_workout_is_upserted_by_what_it_is_and_keeps_the_name_a_person_gave_it() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    let point = |lat: f64, lon: f64| RoutePoint { at: at(5, 7), lat, lon, alt: None };
    let mut first = run("Outdoor Run", 400.0);
    first.heart_rate = vec![sample(Metric::HeartRate, plus(at(5, 7), 1800), 150.0, "Apple Watch")];
    first.route = vec![point(51.5, -0.12), point(51.6, -0.13), point(200.0, 0.0)];
    let route_again = first.route.clone();

    let report = workouts(&vault, &phone, vec![first]);
    assert_eq!((report.workouts_added, report.workouts_updated), (1, 0));
    assert_eq!(report.samples_added, 0, "the heart rate a workout carries is not filed");
    assert!(heart_rate(&vault, 5, 6).is_empty());
    // Its detail reads the raw samples over its span, whoever sent them.
    let inside = sample(Metric::HeartRate, plus(at(5, 7), 1200), 148.0, "Apple Watch");
    ingest(&vault, &phone, vec![inside]);
    let original = listed(&vault).remove(0);
    assert_eq!(original.activity, Activity::Running);
    assert_eq!((original.source.as_str(), original.source_id), ("Apple Watch", Some(phone.id)));
    assert_eq!(original.key.len(), 32);
    let detail = vault.workout_detail(original.id).unwrap();
    assert_eq!(values(&detail.heart_rate), [148.0]);
    assert_eq!(detail.route.len(), 2, "a point off the globe is dropped");

    // A person names it, and tries to change what the watch measured.
    let mine = Workout {
        name: "Tuesday tempo".into(),
        note: " felt strong ".into(),
        distance_m: Some(1.0),
        start: plus(original.start, 60),
        ..original.clone()
    };
    let saved = vault.save_workout(&mine).unwrap();
    assert_eq!((saved.name.as_str(), saved.note.as_str()), ("Tuesday tempo", "felt strong"));
    assert_eq!((saved.distance_m, saved.start), (Some(5000.0), original.start));

    // The watch revises its energy, and sends no route this time.
    let again = workouts(&vault, &phone, vec![run("Outdoor Run", 420.0)]);
    assert_eq!((again.workouts_added, again.workouts_updated), (0, 1));
    let after = listed(&vault);
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].id, original.id);
    assert_eq!(after[0].name, "Tuesday tempo");
    assert_eq!(after[0].note, "felt strong");
    assert_eq!(after[0].active_energy_kcal, Some(420.0));
    assert_eq!(after[0].route, original.route, "a push without a route does not unmake it");

    // The same again changes nothing, and neither does a route that has
    // changed: a workout's route is sealed once.
    let third = workouts(&vault, &phone, vec![run("Outdoor Run", 420.0)]);
    assert_eq!((third.workouts_added, third.workouts_updated), (0, 0));
    let rerouted = RawWorkout { route: route_again[..1].to_vec(), ..run("Outdoor Run", 420.0) };
    let fourth = workouts(&vault, &phone, vec![rerouted]);
    assert_eq!((fourth.workouts_added, fourth.workouts_updated), (0, 0));
    assert_eq!(listed(&vault)[0].route, original.route);
}

#[test]
fn a_phone_workout_sent_again_with_a_route_fills_the_missing_route_and_elevation() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let source = connect(&vault, Connector::APPLE_HEALTH, "iPhone", "a-phone");
    let mut first = run("Outdoor Run", 400.0);
    first.external_id = "phone-run-1".into();
    first.elevation_up_m = None;
    first.route = Vec::new();
    let batch = || HealthBatch { workouts: vec![first.clone()], ..Default::default() };
    assert_eq!(vault.ingest_health(source.id, batch()).unwrap().workouts_added, 1);

    let mut with_route = first;
    with_route.external_id = "phone-run-1".into();
    with_route.elevation_up_m = Some(52.0);
    with_route.route = vec![
        RoutePoint { at: at(5, 7), lat: 51.5, lon: -0.12, alt: Some(10.0) },
        RoutePoint { at: plus(at(5, 7), 600), lat: 51.6, lon: -0.13, alt: Some(62.0) },
    ];
    let report = vault
        .ingest_health(source.id, HealthBatch { workouts: vec![with_route], ..Default::default() })
        .unwrap();
    assert_eq!((report.workouts_added, report.workouts_updated), (0, 1), "{report:?}");
    let listed = listed(&vault);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].elevation_up_m, Some(52.0));
    let detail = vault.workout_detail(listed[0].id).unwrap();
    assert_eq!(detail.route.len(), 2);
    assert_eq!((detail.route[0].lat, detail.route[1].alt), (51.5, Some(62.0)));
}

#[test]
fn a_workout_deleted_here_is_not_brought_back_by_its_source() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    workouts(&vault, &phone, vec![run("Outdoor Run", 400.0)]);
    let held = listed(&vault).remove(0);

    vault.delete_workout(held.id).unwrap();
    assert!(listed(&vault).is_empty());
    assert!(vault.health_day_timeline(day(5), "UTC").unwrap().workouts.is_empty());
    assert!(vault.health_today(day(5), "UTC").unwrap().workouts.is_empty());
    let activity = vault.health_activity(day(5), day(5), "UTC").unwrap();
    assert!(activity.iter().all(|d| d.workouts == 0), "{activity:?}");

    // The next push of the week brings it again: it stays deleted, and the
    // row is not rewritten.
    let again = workouts(&vault, &phone, vec![run("Outdoor Run", 450.0)]);
    assert_eq!((again.workouts_added, again.workouts_updated), (0, 0));
    assert!(listed(&vault).is_empty());
}

/// A workout edited where it was recorded -- finished later than first
/// written, its kind corrected -- comes back with other times under the same
/// id its source gave it: the same workout, updated, not a second beside it.
/// One the person deleted stays deleted, edited or not; and the same id from
/// another source is another workout.
#[test]
fn a_workout_edited_at_its_source_is_updated_by_its_id_not_added_again() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    workouts(&vault, &phone, vec![run("Outdoor Run", 400.0)]);
    let original = listed(&vault).remove(0);

    let longer = RawWorkout { end: plus(at(5, 8), 660), ..run("Outdoor Run", 460.0) };
    let report = workouts(&vault, &phone, vec![longer]);
    assert_eq!((report.workouts_added, report.workouts_updated), (0, 1));
    let held = listed(&vault);
    assert_eq!(held.len(), 1, "{held:?}");
    assert_eq!(held[0].id, original.id);
    assert_eq!(held[0].end, plus(at(5, 8), 660));
    assert_eq!(held[0].active_energy_kcal, Some(460.0));
    assert_ne!(held[0].key, original.key, "filed under its new times");

    let retyped = RawWorkout {
        activity: Activity::Walking,
        end: plus(at(5, 8), 660),
        ..run("Outdoor Run", 460.0)
    };
    workouts(&vault, &phone, vec![retyped]);
    let held = listed(&vault);
    assert_eq!((held.len(), held[0].activity), (1, Activity::Walking));

    // Another source's workout of the same id is its own.
    let other = a_source(&vault, Connector::HEALTH_AUTO_EXPORT, "Strava");
    let theirs = RawWorkout { start: at(5, 9), end: at(5, 10), ..run("Ride", 300.0) };
    assert_eq!(workouts(&vault, &other, vec![theirs]).workouts_added, 1);
    assert_eq!(listed(&vault).len(), 2);

    // Deleted here, an edit at the source does not bring it back.
    vault.delete_workout(original.id).unwrap();
    let edited = RawWorkout { end: plus(at(5, 8), 900), ..run("Outdoor Run", 480.0) };
    let report = workouts(&vault, &phone, vec![edited]);
    assert_eq!((report.workouts_added, report.workouts_updated), (0, 0));
    assert_eq!(listed(&vault).len(), 1, "only the other source's");
}

#[test]
fn a_workout_sent_twice_in_one_batch_is_one_workout() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);

    let twice = vec![run("Outdoor Run", 400.0), run("Outdoor Run", 410.0)];
    let report = workouts(&vault, &phone, twice);

    assert_eq!(report.workouts_added, 1);
    let held = listed(&vault);
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].active_energy_kcal, Some(410.0), "the later word");
}

#[test]
fn a_workout_that_ends_before_it_starts_is_counted_and_not_kept() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    let backwards = RawWorkout { start: at(5, 8), end: at(5, 7), ..run("Backwards", 1.0) };

    let report = workouts(&vault, &phone, vec![backwards]);

    assert_eq!(report.workouts_added, 0);
    assert_eq!(report.skipped.values().sum::<u64>(), 1);
    assert!(listed(&vault).is_empty());
}

fn typed(activity: Activity, start: Timestamp, end: Timestamp) -> Workout {
    let now = Timestamp::now();
    Workout {
        id: WorkoutId::new(),
        activity,
        name: "Evening stretch".into(),
        start,
        end,
        offset_min: 0,
        active_energy_kcal: Some(80.0),
        total_energy_kcal: None,
        distance_m: None,
        elevation_up_m: None,
        avg_hr: None,
        max_hr: None,
        effort: None,
        indoor: Some(true),
        source: String::new(),
        source_id: None,
        external_id: String::new(),
        route: None,
        note: String::new(),
        exercises: Vec::new(),
        key: String::new(),
        hidden: false,
        created_at: now,
        updated_at: now,
    }
}

#[test]
fn a_workout_typed_in_can_be_edited_but_not_duplicated() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let yoga = typed(Activity::Yoga, at(6, 18), at(6, 19));

    let saved = vault.save_workout(&yoga).unwrap();
    assert_eq!(saved.source, "Jatayu");
    assert_eq!(saved.key.len(), 32);

    let twin = Workout { id: WorkoutId::new(), ..yoga.clone() };
    assert_eq!(vault.save_workout(&twin).unwrap_err().code(), "invalid");

    // Unlike one a watch brought, its numbers are its own to change.
    let longer = Workout { end: at(6, 20), active_energy_kcal: Some(160.0), ..saved.clone() };
    let after = vault.save_workout(&longer).unwrap();
    assert_eq!((after.id, after.end, after.active_energy_kcal), (saved.id, at(6, 20), Some(160.0)));
    assert_eq!(vault.list_workouts(at(6, 0), at(7, 0)).unwrap().len(), 1);

    let negative = Workout { distance_m: Some(-1.0), ..saved.clone() };
    assert_eq!(vault.save_workout(&negative).unwrap_err().code(), "invalid");
    let backwards = Workout { end: at(6, 17), ..saved.clone() };
    assert_eq!(vault.save_workout(&backwards).unwrap_err().code(), "invalid");

    // One typed in goes for real, and its times are free again.
    vault.delete_workout(saved.id).unwrap();
    assert!(vault.list_workouts(at(6, 0), at(7, 0)).unwrap().is_empty());
    let retyped = typed(Activity::Yoga, at(6, 18), at(6, 20));
    assert_eq!(vault.save_workout(&retyped).unwrap().end, at(6, 20));
}

// ---- series -------------------------------------------------------------------

#[test]
fn a_day_and_a_week_add_up_the_same_steps() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    let steps: Vec<RawSample> = (1..=14)
        .map(|d| {
            lasting(Metric::Steps, at(d, 12), 600, 1000.0 + f64::from(d) * 10.0, "Apple Watch")
        })
        .collect();
    let expected: Vec<f64> = (1..=14).map(|d| 1000.0 + f64::from(d) * 10.0).collect();
    ingest(&vault, &phone, steps);
    let query = |bucket, stat| SeriesQuery {
        metric: Metric::Steps,
        from: day(1),
        to: day(14),
        tz: "UTC".into(),
        bucket,
        stat,
    };

    let by_day = vault.health_series(&query(BucketSize::Day, Stat::Sum)).unwrap();
    assert_eq!(by_day.unit, "count");
    assert_eq!(by_day.stat, Stat::Sum);
    assert_eq!(values_of(&by_day), expected);
    let latest = by_day.latest.as_ref().unwrap();
    assert_eq!((latest.value, latest.source.as_str()), (1140.0, "Apple Watch"));

    let by_week = vault.health_series(&query(BucketSize::Week, Stat::Sum)).unwrap();
    assert!(!by_week.points.is_empty() && by_week.points.len() < 14, "{:?}", by_week.points);
    assert_eq!(values_of(&by_week).iter().sum::<f64>(), expected.iter().sum::<f64>());

    // Left to the metric, steps are a sum.
    let auto = vault.health_series(&query(BucketSize::Day, Stat::Auto)).unwrap();
    assert_eq!((auto.stat, values_of(&auto)), (Stat::Sum, expected.clone()));

    let daily = vault.health_daily(Metric::Steps, Stat::Sum, day(1), day(14), "UTC").unwrap();
    assert_eq!(daily.len(), 14);
    assert_eq!(daily[&day(3)], 1030.0);
}

fn values_of(result: &SeriesResult) -> Vec<f64> {
    result.points.iter().map(|p| p.value).collect()
}

#[test]
fn raw_samples_are_for_a_few_days_and_ranges_are_capped() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    ingest(
        &vault,
        &phone,
        vec![
            sample(Metric::HeartRate, at(5, 10), 64.0, "Watch"),
            sample(Metric::HeartRate, at(5, 8), 60.0, "Watch"),
            sample(Metric::HeartRate, at(5, 9), 62.0, "Watch"),
        ],
    );
    let query = |from, to, bucket| SeriesQuery {
        metric: Metric::HeartRate,
        from,
        to,
        tz: "UTC".into(),
        bucket,
        stat: Stat::Auto,
    };

    let one_day = vault.health_series(&query(day(5), day(5), BucketSize::Raw)).unwrap();
    assert_eq!(values_of(&one_day), [60.0, 62.0, 64.0], "in time order");
    let at_hours: Vec<Timestamp> = one_day.points.iter().map(|p| p.at).collect();
    assert_eq!(at_hours, [at(5, 8), at(5, 9), at(5, 10)]);

    let too_wide = vault.health_series(&query(day(1), day(14), BucketSize::Raw)).unwrap_err();
    assert_eq!(too_wide.code(), "invalid");
    let years = query(Date::constant(2020, 1, 1), Date::constant(2026, 1, 1), BucketSize::Month);
    assert_eq!(vault.health_series(&years).unwrap_err().code(), "invalid");
    let backwards = query(day(6), day(5), BucketSize::Day);
    assert_eq!(vault.health_series(&backwards).unwrap_err().code(), "invalid");
    let zoned = SeriesQuery { tz: "Not/AZone".into(), ..query(day(5), day(5), BucketSize::Day) };
    assert_eq!(vault.health_series(&zoned).unwrap_err().code(), "invalid");

    // A metric with nothing stored answers an empty series, not an error.
    let empty = SeriesQuery { metric: Metric::Weight, ..query(day(5), day(5), BucketSize::Day) };
    let nothing = vault.health_series(&empty).unwrap();
    assert!(nothing.points.is_empty() && nothing.latest.is_none());
}

#[test]
fn extents_name_each_metric_with_anything_stored_in_catalogue_order() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    assert!(vault.health_extents().unwrap().is_empty());

    ingest(
        &vault,
        &phone,
        vec![
            sample(Metric::Weight, at(5, 7), 70.0, "Scale"),
            sample(Metric::HeartRate, at(5, 8), 60.0, "Watch"),
            sample(Metric::HeartRate, at(5, 9), 62.0, "Watch"),
            sample(Metric::HeartRate, at(6, 9), 66.0, "Watch"),
        ],
    );

    assert_eq!(
        vault.health_extents().unwrap(),
        [(Metric::HeartRate, day(5), day(6), 2), (Metric::Weight, day(5), day(5), 1)]
    );
}

// ---- typed in -------------------------------------------------------------------

#[test]
fn a_blood_pressure_typed_in_makes_two_samples() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());

    vault
        .add_health_reading(&ManualReading {
            metric: Metric::BloodPressureSystolic,
            at: at(5, 9),
            value: 128.0,
            unit: String::new(),
            second: Some(82.0),
            tz: "UTC".into(),
        })
        .unwrap();

    let read = |metric| vault.health_samples(metric, at(5, 0), at(6, 0)).unwrap();
    let (systolic, diastolic) =
        (read(Metric::BloodPressureSystolic), read(Metric::BloodPressureDiastolic));
    assert_eq!((values(&systolic), values(&diastolic)), ([128.0].to_vec(), [82.0].to_vec()));
    assert_eq!((systolic[0].start, systolic[0].source.as_str()), (at(5, 9), "Jatayu"));
    assert_eq!(diastolic[0].start, at(5, 9));

    // Typing the same one twice is the same reading.
    let again = ManualReading {
        metric: Metric::BloodPressureSystolic,
        at: at(5, 9),
        value: 128.0,
        unit: String::new(),
        second: Some(82.0),
        tz: "UTC".into(),
    };
    vault.add_health_reading(&again).unwrap();
    assert_eq!(read(Metric::BloodPressureSystolic).len(), 1);
}

#[test]
fn a_reading_no_one_could_have_is_refused_when_typed_in() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let weight = |value: f64, unit: &str| ManualReading {
        metric: Metric::Weight,
        at: at(5, 7),
        value,
        unit: unit.into(),
        second: None,
        tz: "UTC".into(),
    };

    assert_eq!(vault.add_health_reading(&weight(9000.0, "")).unwrap_err().code(), "invalid");
    assert_eq!(vault.add_health_reading(&weight(70.0, "furlongs")).unwrap_err().code(), "invalid");
    let two = ManualReading { second: Some(80.0), ..weight(70.0, "") };
    assert_eq!(vault.add_health_reading(&two).unwrap_err().code(), "invalid");
    let zoned = ManualReading { tz: "Not/AZone".into(), ..weight(70.0, "") };
    assert_eq!(vault.add_health_reading(&zoned).unwrap_err().code(), "invalid");
    assert!(vault.health_samples(Metric::Weight, at(5, 0), at(6, 0)).unwrap().is_empty());

    vault.add_health_reading(&weight(154.0, "lb")).unwrap();
    let held = vault.health_samples(Metric::Weight, at(5, 0), at(6, 0)).unwrap();
    assert!((held[0].value - 69.85).abs() < 0.01, "{}", held[0].value);
}

#[test]
fn a_reading_typed_in_belongs_to_the_day_where_it_was_taken() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    // 23:30 on the 5th in Los Angeles (seven hours behind UTC in October) is
    // already the 6th in UTC; a person typing it in means the 5th.
    let late = plus(at(6, 6), 1800);
    vault
        .add_health_reading(&ManualReading {
            metric: Metric::Weight,
            at: late,
            value: 70.0,
            unit: String::new(),
            second: None,
            tz: "America/Los_Angeles".into(),
        })
        .unwrap();

    let daily = vault
        .health_daily(Metric::Weight, Stat::Last, day(5), day(6), "America/Los_Angeles")
        .unwrap();
    assert_eq!(daily.keys().copied().collect::<Vec<_>>(), [day(5)]);
}

// ---- deleting ---------------------------------------------------------------------

#[test]
fn samples_are_deleted_by_range_and_source_and_the_summary_follows() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    ingest(
        &vault,
        &phone,
        vec![
            sample(Metric::HeartRate, at(5, 8), 60.0, "Apple Watch"),
            sample(Metric::HeartRate, at(5, 9), 62.0, "iPhone"),
            sample(Metric::HeartRate, at(5, 10), 64.0, "Apple Watch"),
            sample(Metric::HeartRate, at(6, 9), 66.0, "Apple Watch"),
        ],
    );
    let highest = |d: i8| {
        let daily = vault.health_daily(Metric::HeartRate, Stat::Max, day(5), day(6), "UTC");
        daily.unwrap()[&day(d)]
    };
    assert_eq!(highest(5), 64.0);

    // Only the watch's, and only in the range: the 10:00 reading.
    let gone = vault
        .delete_health_samples(Metric::HeartRate, at(5, 9), at(5, 11), Some("Apple Watch"))
        .unwrap();
    assert_eq!(gone, 1);
    assert_eq!(heart_rate(&vault, 5, 7), [60.0, 62.0, 66.0]);
    assert_eq!(highest(5), 62.0, "the day's summary was rebuilt");

    // Anyone's, over both days.
    let gone = vault.delete_health_samples(Metric::HeartRate, at(5, 0), at(7, 0), None).unwrap();
    assert_eq!(gone, 3);
    assert!(heart_rate(&vault, 5, 7).is_empty());

    // Nothing there is not an error; a backwards range is.
    let none = vault.delete_health_samples(Metric::HeartRate, at(5, 0), at(7, 0), None).unwrap();
    assert_eq!(none, 0);
    let backwards = vault.delete_health_samples(Metric::HeartRate, at(7, 0), at(5, 0), None);
    assert_eq!(backwards.unwrap_err().code(), "invalid");
}

#[test]
fn a_deleted_reading_is_not_brought_back_by_a_push_that_overlaps() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    let week = || {
        vec![
            sample(Metric::HeartRate, at(5, 8), 60.0, "Apple Watch"),
            sample(Metric::HeartRate, at(5, 9), 62.0, "Apple Watch"),
        ]
    };
    ingest(&vault, &phone, week());

    let gone = vault.delete_health_samples(Metric::HeartRate, at(5, 0), at(6, 0), None).unwrap();
    assert_eq!(gone, 2);

    // "Previous 7 Days" sends them again.
    let again = ingest(&vault, &phone, week());
    assert_eq!(again.samples_added, 0);
    assert!(heart_rate(&vault, 5, 6).is_empty());

    // A reading that was never deleted still arrives.
    let later = sample(Metric::HeartRate, at(5, 10), 64.0, "Apple Watch");
    let fresh = ingest(&vault, &phone, vec![later]);
    assert_eq!(fresh.samples_added, 1);
    assert_eq!(heart_rate(&vault, 5, 6), [64.0]);
    let latest = vault.health_latest(&[Metric::HeartRate], day(5)).unwrap();
    assert_eq!(latest.len(), 1);
    assert_eq!(latest[0].value, 64.0);
}

#[test]
fn a_reading_typed_in_and_deleted_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let typed_in = ManualReading {
        metric: Metric::Weight,
        at: at(5, 7),
        value: 70.0,
        unit: String::new(),
        second: None,
        tz: "UTC".into(),
    };
    vault.add_health_reading(&typed_in).unwrap();
    assert_eq!(vault.health_extents().unwrap().len(), 1);

    let gone = vault.delete_health_samples(Metric::Weight, at(5, 0), at(6, 0), None).unwrap();
    assert_eq!(gone, 1);
    assert!(vault.health_extents().unwrap().is_empty(), "no device brought it, so no tombstone");

    // So typing it again is a new reading.
    vault.add_health_reading(&typed_in).unwrap();
    assert_eq!(vault.health_samples(Metric::Weight, at(5, 0), at(6, 0)).unwrap().len(), 1);
}

// ---- settings and keys -------------------------------------------------------------

#[test]
fn settings_are_checked_before_they_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let mut stone = HealthSettings::default();
    stone.units.weight = "stone".into();
    assert_eq!(vault.save_health_settings(&stone).unwrap_err().code(), "invalid");
    let mut idle = HealthSettings::default();
    idle.goals.steps = 0.0;
    assert_eq!(vault.save_health_settings(&idle).unwrap_err().code(), "invalid");
    let long_wait = HealthSettings { stale_hours: 721, ..Default::default() };
    assert_eq!(vault.save_health_settings(&long_wait).unwrap_err().code(), "invalid");
    let crowded = HealthSettings {
        priority: (0..51).map(|i| format!("device {i}")).collect(),
        ..Default::default()
    };
    assert_eq!(vault.save_health_settings(&crowded).unwrap_err().code(), "invalid");
    let wordy = HealthSettings { priority: vec!["x".repeat(201)], ..Default::default() };
    assert_eq!(vault.save_health_settings(&wordy).unwrap_err().code(), "invalid");

    let mut kept = HealthSettings {
        priority: vec!["  Apple Watch ".into(), "".into(), "iPhone".into(), "Apple Watch".into()],
        stale_hours: 12,
        ..Default::default()
    };
    kept.units.glucose = "mmol/L".into();
    vault.save_health_settings(&kept).unwrap();

    let stored = vault.health_settings().unwrap();
    assert_eq!(stored.units.glucose, "mmol/L");
    assert_eq!(stored.priority, ["Apple Watch", "iPhone"]);
    assert_eq!(stored.stale_hours, 12);
}

#[test]
fn the_food_lookup_key_is_sealed_and_only_its_tail_is_shown() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    assert!(!vault.health_keys_info().unwrap().fdc_key_set);
    assert_eq!(vault.health_keys_access().unwrap().fdc_key, "", "none set is DEMO_KEY's cue");

    let key = "abcdefghijklmnopqrstuvwxyz0123456789ABCD";
    vault.save_health_keys(&HealthKeys { fdc_key: format!("  {key} ") }).unwrap();
    let info = vault.health_keys_info().unwrap();
    assert!(info.fdc_key_set);
    assert_eq!(info.fdc_key_hint, "ABCD");
    assert_eq!(vault.health_keys_access().unwrap().fdc_key, key);

    let spaced = HealthKeys { fdc_key: "two words".into() };
    assert_eq!(vault.save_health_keys(&spaced).unwrap_err().code(), "invalid");
    assert_eq!(vault.health_keys_access().unwrap().fdc_key, key, "a refused key changes nothing");

    vault.clear_health_keys().unwrap();
    assert!(!vault.health_keys_info().unwrap().fdc_key_set);

    // A blank key is the same as none.
    vault.save_health_keys(&HealthKeys { fdc_key: key.into() }).unwrap();
    vault.save_health_keys(&HealthKeys::default()).unwrap();
    assert!(!vault.health_keys_info().unwrap().fdc_key_set);
}

// ---- the day -------------------------------------------------------------------------

#[test]
fn today_draws_from_what_the_vault_holds() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    let mut pounds = sample(Metric::Weight, at(5, 7), 180.0, "Scale");
    pounds.unit = "lb".into();
    let mut batch = vec![
        pounds,
        lasting(Metric::Steps, at(5, 12), 600, 5000.0, "Apple Watch"),
        sample(Metric::HeartRate, at(5, 9), 70.0, "Apple Watch"),
    ];
    batch.extend(
        (0..12).map(|i| sample(Metric::BloodGlucose, plus(at(5, 13), i * 300), 110.0, "Dexcom")),
    );
    ingest(&vault, &phone, batch);

    let today = vault.health_today(day(5), "UTC").unwrap();

    assert_eq!(today.date, day(5));
    assert_eq!(today.activity.steps, 5000.0);
    assert_eq!(today.goals, HealthSettings::default().goals);
    let weight = today.latest.iter().find(|l| l.metric == Metric::Weight).unwrap();
    assert!((weight.value - 81.6466).abs() < 0.01, "{}", weight.value);
    assert_eq!(weight.previous, None, "nothing a month earlier");
    assert!(today.latest.iter().any(|l| l.metric == Metric::BloodGlucose));
    assert!(
        today.latest.iter().all(|l| l.metric != Metric::HeartRate && l.metric != Metric::Steps),
        "only the metrics Today shows, and only those with something"
    );
    assert_eq!(today.glucose.as_ref().map(|g| g.readings), Some(12));
    assert!(today.sleep.is_none());
    assert!(today.stale_sources.is_empty());

    // A day with nothing is still a day.
    let quiet = vault.health_today(day(20), "UTC").unwrap();
    assert_eq!(quiet.activity.steps, 0.0);
    let weights = quiet.latest.iter().filter(|l| l.metric == Metric::Weight);
    assert_eq!(weights.count(), 1, "the latest is as of the day, not on it");
    assert!(quiet.glucose.is_none());
    assert!(quiet.workouts.is_empty());
}

#[test]
fn a_days_timeline_gathers_glucose_and_the_workouts_of_that_day() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    let samples: Vec<RawSample> = (0..6)
        .map(|i| sample(Metric::BloodGlucose, plus(at(5, 13), i * 300), 100.0 + i as f64, "Dexcom"))
        .chain([
            sample(Metric::InsulinBolus, at(5, 13), 4.0, "Pen"),
            sample(Metric::InsulinBasal, at(5, 22), 20.0, "Pen"),
            sample(Metric::BloodGlucose, at(6, 13), 140.0, "Dexcom"),
        ])
        .collect();
    ingest(&vault, &phone, samples);
    workouts(&vault, &phone, vec![run("Outdoor Run", 400.0)]);

    let timeline = vault.health_day_timeline(day(5), "UTC").unwrap();

    assert_eq!(timeline.date, day(5));
    assert_eq!(timeline.glucose.len(), 6, "the next day's reading is not in it");
    assert_eq!(values(&timeline.insulin), [4.0, 20.0], "basal and bolus, in time order");
    assert_eq!(timeline.workouts.len(), 1);
    assert!(timeline.meals.is_empty() && timeline.doses.is_empty());
}

// ---- trackers -------------------------------------------------------------------------

/// The top of the hour two hours ago: far enough back that a run of a few
/// minutes never reaches the future, and on the hour so that the minutes after
/// it cannot cross a local midnight.
fn base() -> Timestamp {
    let two_hours_ago = Timestamp::now().as_second() - 2 * 3600;
    Timestamp::from_second(two_hours_ago - two_hours_ago.rem_euclid(3600)).unwrap()
}

fn health_tracker(vault: &Vault, name: &str, metric: Metric, stat: Stat) -> Tracker {
    let mut tracker = Tracker::new(name, TrackerKind::Amount);
    tracker.source = TrackerSource::Health { metric, stat };
    vault.save_tracker(&tracker).unwrap();
    vault.tracker(&Access::everything(), tracker.id).unwrap()
}

fn tracker_values(vault: &Vault, tracker: &Tracker) -> Vec<f64> {
    let today = jiff::Zoned::now().date();
    let query = ReadingQuery {
        tracker_ids: vec![tracker.id],
        ..ReadingQuery::between(today.yesterday().unwrap().yesterday().unwrap(), today)
    };
    vault.tracker_days(&Access::everything(), &query).unwrap().iter().map(|d| d.sum).collect()
}

#[test]
fn health_metrics_are_a_trackers_source() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    let now = base();
    ingest(
        &vault,
        &phone,
        vec![
            lasting(Metric::Steps, now, 600, 3000.0, "Apple Watch"),
            lasting(Metric::Steps, plus(now, -86_400), 600, 2000.0, "Apple Watch"),
            sample(Metric::BloodGlucose, now, 100.0, "Dexcom"),
            sample(Metric::BloodGlucose, plus(now, 60), 120.0, "Dexcom"),
            sample(Metric::BloodGlucose, plus(now, 120), 90.0, "Dexcom"),
            sample(Metric::HeartRate, now, 60.0, "Apple Watch"),
            sample(Metric::HeartRate, plus(now, 60), 100.0, "Apple Watch"),
        ],
    );

    // Steps are summed per day, in the metric's own unit.
    let steps = health_tracker(&vault, "Steps", Metric::Steps, Stat::Sum);
    assert_eq!(steps.unit, "steps");
    assert_eq!(tracker_values(&vault, &steps), [2000.0, 3000.0]);

    // Under another stat, the same metric answers differently.
    let peak = health_tracker(&vault, "Peak heart rate", Metric::HeartRate, Stat::Max);
    assert_eq!(tracker_values(&vault, &peak), [100.0]);

    // A share in range is shown as a percentage.
    let share = Stat::InRange { low: 70, high: 180 };
    let in_range = health_tracker(&vault, "Time in range", Metric::BloodGlucose, share);
    assert_eq!(in_range.unit, "%");
    let held = tracker_values(&vault, &in_range);
    assert_eq!(held.len(), 1);
    assert!((held[0] - 100.0).abs() < 1e-6, "every reading was in range: {held:?}");

    // A metric with nothing stored has no days.
    let weight = health_tracker(&vault, "Weight", Metric::Weight, Stat::Auto);
    assert!(tracker_values(&vault, &weight).is_empty());
}

/// The phone sends a step count with only its start; the export, later, the
/// same count with its half hour. Nothing new arrives, but the day is written
/// again: the count is spread over the quarter hours it was walked in rather
/// than left whole in the one it began.
#[test]
fn an_instant_given_its_interval_later_spreads_over_the_hours_it_lasted() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    let export = a_source(&vault, Connector::APPLE_EXPORT, "Apple Health export");
    let start = plus(at(3, 12), 50 * 60);
    ingest(&vault, &phone, vec![sample(Metric::Steps, start, 900.0, "Apple Watch")]);
    let hourly = |vault: &Vault| {
        let query = SeriesQuery {
            metric: Metric::Steps,
            from: day(3),
            to: day(3),
            tz: "UTC".into(),
            bucket: BucketSize::Hour,
            stat: Stat::Sum,
        };
        let result = vault.health_series(&query).unwrap();
        result.points.iter().filter(|p| p.value > 0.0).map(|p| p.value).collect::<Vec<f64>>()
    };
    assert_eq!(hourly(&vault), [900.0], "an instant is all in the hour it began");

    let report =
        ingest(&vault, &export, vec![lasting(Metric::Steps, start, 30 * 60, 900.0, "Apple Watch")]);
    assert_eq!((report.samples_added, report.samples_duplicate), (0, 1), "one reading, still");
    assert_eq!(hourly(&vault), [300.0, 600.0], "ten minutes in one hour, twenty in the next");
}

// ---- a phone's own connection -------------------------------------------------

/// The phone's own source, as `connect_phone_health` makes it for a device.
fn connect(vault: &Vault, connector: Connector, name: &str, device: &str) -> HealthSource {
    vault.connect_phone_health_source(connector, name, device).unwrap()
}

fn refused(vault: &Vault, connector: Connector, name: &str, device: &str) -> Error {
    vault.connect_phone_health_source(connector, name, device).unwrap_err()
}

#[test]
fn a_phone_is_connected_once_and_bound_to_itself() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let first = connect(&vault, Connector::APPLE_HEALTH, " iPhone ", "a-phone");
    assert_eq!(first.connector, Connector::APPLE_HEALTH);
    assert_eq!(first.name, "iPhone", "trimmed");
    assert_eq!(first.token_id, "a-phone", "bound to the phone that asked");
    assert!(!first.paused);

    // Asked again -- the app reinstalled, the switch turned off and on --
    // the same source comes back as it is, under the name it already had.
    let again = connect(&vault, Connector::APPLE_HEALTH, "Another name", "a-phone");
    assert_eq!(again, first);
    assert_eq!(vault.health_sources().unwrap(), vec![first]);
}

#[test]
fn two_phones_get_a_source_each_and_one_phone_one_per_connector() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let a = connect(&vault, Connector::HEALTH_CONNECT, "Pixel", "phone-a");
    let b = connect(&vault, Connector::HEALTH_CONNECT, "Pixel", "phone-b");
    assert_ne!(a.id, b.id);
    assert_eq!((a.token_id.as_str(), b.token_id.as_str()), ("phone-a", "phone-b"));
    let other = connect(&vault, Connector::APPLE_HEALTH, "iPad", "phone-a");
    assert_ne!(other.id, a.id, "one source per connector");
    assert_eq!(vault.health_sources().unwrap().len(), 3);

    // A source of another connector is not a phone's own connection, and is
    // not handed back for one.
    let other_connector = phone(&vault);
    let c = connect(&vault, Connector::APPLE_HEALTH, "iPhone", "phone-c");
    assert_ne!(c.id, other_connector.id);
}

#[test]
fn a_phones_connection_keeps_its_binding_when_renamed_or_paused() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let held = connect(&vault, Connector::HEALTH_CONNECT, "Pixel", "a-phone");
    let renamed = vault
        .save_health_source(&HealthSource { name: "My Pixel".into(), paused: true, ..held.clone() })
        .unwrap();
    assert_eq!(renamed.token_id, "a-phone", "a rename never touches the binding");
    let stored = vault.health_source(held.id).unwrap();
    let kept = (stored.name.as_str(), stored.paused, stored.token_id.as_str());
    assert_eq!(kept, ("My Pixel", true, "a-phone"));

    // Asked again -- Health turned on again on the phone -- it is the same
    // source under the person's name, and the phone means to send: resumed.
    let again = connect(&vault, Connector::HEALTH_CONNECT, "Pixel", "a-phone");
    assert_eq!(again.id, held.id);
    assert_eq!(again.name, "My Pixel", "found as it is, the person's name kept");
    assert!(!again.paused, "resumed");
    assert!(again.updated_at >= stored.updated_at);
    let stored = vault.health_source(held.id).unwrap();
    assert_eq!(stored, again, "resumed where it is kept");
    let batch = HealthBatch {
        samples: vec![sample(Metric::Weight, at(5, 8), 80.0, "Scale")],
        ..Default::default()
    };
    assert_eq!(vault.ingest_health(held.id, batch).unwrap().samples_added, 1);
}

#[test]
fn only_a_phones_own_connector_is_connected_from_a_phone() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    for connector in [Connector::APPLE_EXPORT, Connector::HEALTH_AUTO_EXPORT, Connector::MANUAL] {
        let e = refused(&vault, connector.clone(), "Phone", "a-phone");
        assert!(matches!(e, Error::Invalid(_)), "{connector:?}: {e}");
    }
    let e = refused(&vault, Connector::APPLE_HEALTH, "iPhone", "  ");
    assert!(matches!(e, Error::Invalid(_)), "no device: {e}");
    let e = refused(&vault, Connector::APPLE_HEALTH, "  ", "a-phone");
    assert!(matches!(e, Error::Invalid(_)), "no name: {e}");
    assert!(vault.health_sources().unwrap().is_empty(), "nothing made along the way");
}

/// Apple's export of what the phone also read, natively: a step count, a
/// blood oxygen in HealthKit's fraction, a stretch of core sleep and a run.
const EXPORT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<HealthData locale="en_US">
 <Record type="HKQuantityTypeIdentifierStepCount" sourceName="iPhone" unit="count" startDate="2026-10-05 08:00:00 -0700" endDate="2026-10-05 08:05:00 -0700" value="312"/>
 <Record type="HKQuantityTypeIdentifierOxygenSaturation" sourceName="Apple Watch" unit="%" startDate="2026-10-05 09:00:00 -0700" endDate="2026-10-05 09:00:00 -0700" value="0.97"/>
 <Record type="HKCategoryTypeIdentifierSleepAnalysis" sourceName="Apple Watch" startDate="2026-10-05 01:00:00 -0700" endDate="2026-10-05 01:30:00 -0700" value="HKCategoryValueSleepAnalysisAsleepCore"/>
 <Workout workoutActivityType="HKWorkoutActivityTypeRunning" duration="30" durationUnit="min" sourceName="Apple Watch" startDate="2026-10-05 07:00:00 -0700" endDate="2026-10-05 07:30:00 -0700"/>
</HealthData>
"#;

/// Apple's `<Me>`: the profile fields an export carries.
const PROFILE_EXPORT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<HealthData locale="en_US">
 <Me HKCharacteristicTypeIdentifierDateOfBirth="1980-01-01" HKCharacteristicTypeIdentifierBiologicalSex="HKBiologicalSexMale" HKCharacteristicTypeIdentifierFitzpatrickSkinType="HKFitzpatrickSkinTypeIII"/>
</HealthData>
"#;

#[test]
fn an_export_fills_only_the_profile_fields_that_were_still_empty() {
    use jatayu_core::health::Sex;

    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let export = a_source(&vault, Connector::APPLE_EXPORT, "Apple Health export");

    let mut report = HealthIngestReport::default();
    for batch in from_export(PROFILE_EXPORT) {
        report.absorb(vault.ingest_health(export.id, batch).unwrap());
    }
    assert_eq!(report.profile_filled, ["sex", "birthDate", "skinTone"]);
    let profile = vault.health_settings().unwrap().profile;
    assert_eq!(profile.sex, Some(Sex::Male));
    assert_eq!(profile.birth_date, Some(date(1980, 1, 1)));
    assert_eq!(profile.skin_tone, Some(3));

    // A second import changes nothing and says so.
    let mut again = HealthIngestReport::default();
    for batch in from_export(PROFILE_EXPORT) {
        again.absorb(vault.ingest_health(export.id, batch).unwrap());
    }
    assert!(again.profile_filled.is_empty());

    // What the person set stays, and only the empty fields fill in.
    let mut settings = vault.health_settings().unwrap();
    settings.profile.sex = Some(Sex::Female);
    settings.profile.birth_date = None;
    settings.profile.skin_tone = Some(5);
    vault.save_health_settings(&settings).unwrap();
    let mut third = HealthIngestReport::default();
    for batch in from_export(PROFILE_EXPORT) {
        third.absorb(vault.ingest_health(export.id, batch).unwrap());
    }
    assert_eq!(third.profile_filled, ["birthDate"]);
    let profile = vault.health_settings().unwrap().profile;
    assert_eq!(profile.sex, Some(Sex::Female));
    assert_eq!(profile.birth_date, Some(date(1980, 1, 1)));
    assert_eq!(profile.skin_tone, Some(5));
}

fn from_export(xml: &str) -> Vec<HealthBatch> {
    let mut batches = Vec::new();
    apple::read_export_xml(
        xml.as_bytes(),
        xml.len() as u64,
        &mut |batch| {
            batches.push(batch);
            Ok(())
        },
        &mut |_| {},
        &AtomicBool::new(false),
    )
    .unwrap();
    batches
}

/// The same four things as HealthKit hands them to the phone: times to the
/// millisecond, the sleep stage and the activity as raw values.
fn from_the_phone() -> native::PhoneHealthBatch {
    let record = |kind: &str, start: &str, end: &str, value: f64, unit: &str| native::PhoneRecord {
        kind: kind.into(),
        start: start.parse().unwrap(),
        end: end.parse().unwrap(),
        value,
        unit: unit.into(),
        source: "iPhone".into(),
        offset_min: -420,
        meta: None,
    };
    native::PhoneHealthBatch {
        platform: native::PhonePlatform::Ios,
        records: vec![
            record(
                "HKQuantityTypeIdentifierStepCount",
                "2026-10-05T15:00:00.734Z",
                "2026-10-05T15:05:00.250Z",
                312.0,
                "count",
            ),
            record(
                "HKQuantityTypeIdentifierOxygenSaturation",
                "2026-10-05T16:00:00.120Z",
                "2026-10-05T16:00:00.120Z",
                0.97,
                "%",
            ),
            record(
                "HKCategoryTypeIdentifierSleepAnalysis",
                "2026-10-05T08:00:00.500Z",
                "2026-10-05T08:30:00.900Z",
                3.0,
                "",
            ),
        ],
        workouts: vec![native::PhoneWorkout {
            activity: "37".into(),
            name: String::new(),
            start: "2026-10-05T14:00:00.310Z".parse().unwrap(),
            end: "2026-10-05T14:30:00.870Z".parse().unwrap(),
            offset_min: -420,
            active_energy_kcal: Some(280.0),
            total_energy_kcal: None,
            distance_m: Some(4800.0),
            elevation_up_m: None,
            route: Vec::new(),
            avg_hr: None,
            max_hr: None,
            indoor: Some(false),
            source: "Apple Watch".into(),
            external_id: "6A1B2C3D-0000-4000-8000-000000000001".into(),
        }],
        doses: Vec::new(),
        retract: Vec::new(),
        profile: None,
    }
}

#[test]
fn a_reading_from_healthkit_and_the_same_in_an_export_are_stored_once() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let export = a_source(&vault, Connector::APPLE_EXPORT, "Apple Health export");
    let iphone = connect(&vault, Connector::APPLE_HEALTH, "iPhone", "a-phone");

    let mut imported = HealthIngestReport::default();
    for batch in from_export(EXPORT) {
        imported.absorb(vault.ingest_health(export.id, batch).unwrap());
    }
    assert_eq!((imported.samples_added, imported.workouts_added), (3, 1), "{imported:?}");

    let batch = native::parse(&from_the_phone());
    assert_eq!((batch.samples.len(), batch.workouts.len(), batch.rejected), (3, 1, 0));
    let pushed = vault.ingest_health(iphone.id, batch).unwrap();
    assert_eq!(
        (pushed.samples_added, pushed.samples_duplicate, pushed.samples_rejected),
        (0, 3, 0),
        "the phone's readings are the export's: {pushed:?}"
    );
    let workouts = (pushed.workouts_added, pushed.workouts_updated);
    assert_eq!(workouts, (0, 1), "the run is the export's run");

    let steps = vault.health_samples(Metric::Steps, at(5, 0), at(6, 0)).unwrap();
    assert_eq!(values(&steps), [312.0], "one step count, not two");
    let oxygen = vault.health_samples(Metric::OxygenSaturation, at(5, 0), at(6, 0)).unwrap();
    assert_eq!(values(&oxygen), [97.0]);
    let sleep = vault.health_samples(Metric::SleepStage, at(5, 0), at(6, 0)).unwrap();
    assert_eq!(sleep.len(), 1);
    let runs = vault.list_workouts(at(5, 0), at(6, 0)).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].activity, Activity::Running);
    // What the phone measured joined the export's run rather than standing
    // beside it.
    assert_eq!(runs[0].distance_m, Some(4800.0));

    // The phone's source heard from, its devices noted, nothing counted
    // twice in its total.
    let status = vault.health_source(iphone.id).unwrap().status;
    assert!(status.last_received_at.is_some());
    assert_eq!(status.samples_total, 0);
    assert!(status.devices.contains(&"iPhone".to_string()));
}

// ---- a record changed on an Android phone ---------------------------------------

/// The app that wrote the records in these tests, as Health Connect names
/// it.
const SAMSUNG_HEALTH: &str = "com.sec.android.app.shealth";

/// One record as Health Connect hands it to the phone: `secs` long from
/// `start`.
fn record(kind: &str, start: Timestamp, secs: i64, value: f64, unit: &str) -> native::PhoneRecord {
    native::PhoneRecord {
        kind: kind.into(),
        start,
        end: plus(start, secs),
        value,
        unit: unit.into(),
        source: SAMSUNG_HEALTH.into(),
        offset_min: 0,
        meta: None,
    }
}

/// What an Android phone sends: `records`, and `retract`, the readings it
/// sent before that those replace.
fn from_android(
    records: Vec<native::PhoneRecord>,
    retract: Vec<native::PhoneRecord>,
) -> HealthBatch {
    native::parse(&native::PhoneHealthBatch {
        platform: native::PhonePlatform::Android,
        records,
        workouts: Vec::new(),
        doses: Vec::new(),
        retract,
        profile: None,
    })
}

fn steps_on_5th(vault: &Vault) -> Vec<f64> {
    values(&vault.health_samples(Metric::Steps, at(5, 0), at(6, 0)).unwrap())
}

#[test]
fn a_reading_taken_back_goes_without_a_tombstone_and_may_be_sent_again() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let pixel = connect(&vault, Connector::HEALTH_CONNECT, "Pixel", "a-phone");
    let hour = |h: i8, value: f64| record("Steps", at(5, h), 3600, value, "count");
    let first = from_android(vec![hour(14, 800.0), hour(15, 300.0)], Vec::new());
    assert_eq!(vault.ingest_health(pixel.id, first).unwrap().samples_added, 2);

    // The app went on counting the two o'clock hour and wrote the record
    // again: the phone takes back the 800 it sent and sends 1,500.
    let changed = from_android(vec![hour(14, 1500.0)], vec![hour(14, 800.0)]);
    let report = vault.ingest_health(pixel.id, changed).unwrap();
    let counts = (report.samples_added, report.samples_duplicate, report.samples_rejected);
    assert_eq!(counts, (1, 0, 0), "{report:?}");
    assert_eq!(steps_on_5th(&vault), [1500.0, 300.0], "the hour once, not 2,300");
    assert_eq!(vault.health_source(pixel.id).unwrap().status.samples_total, 2);

    // Changed back, the 800 is a reading like any other: taking it back
    // left nothing to refuse it with.
    let back = from_android(vec![hour(14, 800.0)], vec![hour(14, 1500.0)]);
    assert_eq!(vault.ingest_health(pixel.id, back).unwrap().samples_added, 1);
    assert_eq!(steps_on_5th(&vault), [800.0, 300.0]);

    // Only the exact reading goes: not one of another value or length, and
    // not one sent first by another source, which is that source's still.
    let watch = phone(&vault);
    ingest(&vault, &watch, vec![lasting(Metric::Steps, at(5, 16), 3600, 400.0, "Galaxy Watch")]);
    let wrong = from_android(
        Vec::new(),
        vec![hour(14, 801.0), record("Steps", at(5, 14), 1800, 800.0, "count"), hour(16, 400.0)],
    );
    let report = vault.ingest_health(pixel.id, wrong).unwrap();
    assert_eq!((report.samples_added, report.samples_duplicate), (0, 0));
    assert_eq!(steps_on_5th(&vault), [800.0, 300.0, 400.0]);
}

#[test]
fn a_day_left_with_nothing_once_a_reading_is_taken_back_goes() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let pixel = connect(&vault, Connector::HEALTH_CONNECT, "Pixel", "a-phone");
    let weighed = record("Weight", at(7, 8), 0, 80.4, "kg");
    vault.ingest_health(pixel.id, from_android(vec![weighed.clone()], Vec::new())).unwrap();
    assert_eq!(vault.health_extents().unwrap().len(), 1);

    // An edit on the phone moved the weighing to the day before.
    let moved = record("Weight", at(6, 20), 0, 80.4, "kg");
    vault.ingest_health(pixel.id, from_android(vec![moved], vec![weighed])).unwrap();
    let held = vault.health_samples(Metric::Weight, at(6, 0), at(8, 0)).unwrap();
    assert_eq!(held.len(), 1, "{held:?}");
    assert_eq!(held[0].start, at(6, 20));
    let extents = vault.health_extents().unwrap();
    assert_eq!(extents, [(Metric::Weight, day(6), day(6), 1)], "the emptied day is not kept");
}

/// The phone sends the basal metabolic rate as the whole local day's resting
/// energy at the latest rate. Measured again later that day, the second
/// reading comes in a later batch with the first taken back, and the day
/// holds the second alone.
#[test]
fn the_days_basal_rate_measured_again_replaces_the_first() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let pixel = connect(&vault, Connector::HEALTH_CONNECT, "Pixel", "a-phone");
    let rate = |value: f64| record("BasalMetabolicRate", at(5, 0), 86_400, value, "kcal");
    let resting = |vault: &Vault| {
        vault.health_daily(Metric::BasalEnergy, Stat::Sum, day(5), day(5), "UTC").unwrap()
    };

    vault.ingest_health(pixel.id, from_android(vec![rate(1600.0)], Vec::new())).unwrap();
    assert!((resting(&vault)[&day(5)] - 1600.0).abs() < 1e-6, "{:?}", resting(&vault));

    let again = from_android(vec![rate(1650.0)], vec![rate(1600.0)]);
    assert_eq!(vault.ingest_health(pixel.id, again).unwrap().samples_added, 1);
    let day_total = resting(&vault)[&day(5)];
    assert!((day_total - 1650.0).abs() < 1e-6, "the second reading, not 3,250: {day_total}");
    let held = vault.health_samples(Metric::BasalEnergy, at(5, 0), at(6, 0)).unwrap();
    assert_eq!(values(&held), [1650.0]);
}

// ---- a fetched source's sealed state ---------------------------------------

fn libre() -> Connector {
    Connector::new("libre").unwrap()
}

/// What a connector might keep: Libre's sign-in, say. Opaque to the vault.
fn state(password: &str) -> serde_json::Value {
    serde_json::json!({
        "email": "sam@example.com",
        "password": password,
        "region": "eu",
        "token": "a-session",
    })
}

#[test]
fn a_fetched_source_is_made_with_its_state_sealed_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let source = vault.create_fetched_source(&libre(), "Sam's sensor", &state("pw 1")).unwrap();
    assert_eq!(source.connector, libre());
    assert!(source.fetched && source.arrives_unasked());
    assert_eq!(vault.health_source(source.id).unwrap().name, "Sam's sensor");

    assert_eq!(vault.connector_state(source.id).unwrap(), state("pw 1"), "kept exactly");

    // Nothing the interface reads carries any of it.
    let listed = serde_json::to_string(&vault.health_sources().unwrap()).unwrap();
    assert!(!listed.contains("pw 1") && !listed.contains("sam@example.com"));

    // Refused when larger than any real one, and stored nothing.
    let huge = serde_json::json!({ "blob": "x".repeat(jatayu_core::health::MAX_CONNECTOR_STATE) });
    assert!(matches!(vault.create_fetched_source(&libre(), "Nope", &huge), Err(Error::Invalid(_))));
    assert_eq!(vault.health_sources().unwrap().len(), 1);
}

#[test]
fn a_source_is_only_fetched_when_made_so() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let now = Timestamp::now();
    // A caller cannot make itself a fetched source: the flag is not taken.
    let claimed = HealthSource {
        id: HealthSourceId::new(),
        connector: libre(),
        name: "Libre".into(),
        paused: false,
        status: SourceStatus::default(),
        token_id: String::new(),
        fetched: true,
        created_at: now,
        updated_at: now,
    };
    let saved = vault.save_health_source(&claimed).unwrap();
    assert!(!saved.fetched && !saved.arrives_unasked());
    assert!(matches!(
        vault.set_connector_state(saved.id, &state("x"), true),
        Err(Error::Invalid(_))
    ));

    // A made one may still be renamed and paused the ordinary way, and stays
    // fetched.
    let made = vault.create_fetched_source(&libre(), "Libre", &state("pw")).unwrap();
    let renamed = vault
        .save_health_source(&HealthSource {
            name: "Mine".into(),
            paused: true,
            fetched: false,
            ..made
        })
        .unwrap();
    assert_eq!((renamed.name.as_str(), renamed.paused, renamed.fetched), ("Mine", true, true));
}

#[test]
fn signing_in_again_replaces_the_state_and_clears_the_problem() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let source = vault.create_fetched_source(&libre(), "Libre", &state("old")).unwrap();
    vault.note_health_source_problem(source.id, "refused", true).unwrap();
    let held = vault.health_source(source.id).unwrap();
    assert!(held.status.needs_sign_in);
    assert_eq!(held.status.last_error, "refused");

    // A session renewed by the fetcher leaves the problem as it is.
    vault.set_connector_state(source.id, &state("old"), false).unwrap();
    assert!(vault.health_source(source.id).unwrap().status.needs_sign_in);

    vault.set_connector_state(source.id, &state("new"), true).unwrap();
    assert_eq!(vault.connector_state(source.id).unwrap(), state("new"));
    let held = vault.health_source(source.id).unwrap();
    assert!(!held.status.needs_sign_in);
    assert!(held.status.last_error.is_empty());

    // Only a fetched source takes one.
    let other = phone(&vault);
    assert!(matches!(
        vault.set_connector_state(other.id, &state("x"), true),
        Err(Error::Invalid(_))
    ));
    assert!(vault.connector_state(other.id).is_err());
}

#[test]
fn readings_arriving_clear_a_fetched_source_s_problem() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let source = vault.create_fetched_source(&libre(), "Libre", &state("pw")).unwrap();
    vault.note_health_source_problem(source.id, "LibreLinkUp is down", false).unwrap();
    assert_eq!(vault.health_source(source.id).unwrap().status.last_error, "LibreLinkUp is down");
    ingest(
        &vault,
        &source,
        vec![sample(Metric::BloodGlucose, at(10, 8), 104.0, "FreeStyle Libre")],
    );
    let held = vault.health_source(source.id).unwrap();
    assert!(held.status.last_error.is_empty() && !held.status.needs_sign_in);
    assert_eq!(held.status.devices, vec!["FreeStyle Libre".to_string()]);
}

/// A fetched source answers every few minutes whether or not its device has
/// anything new, so Today counts its silence from its newest reading, not
/// from the last fetch: a sensor that ended is listed as quiet although the
/// service answered a moment ago. A phone that sent the same old reading
/// just now was heard just now.
#[test]
fn a_fetched_source_with_nothing_new_is_quiet_on_today() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    assert!(HealthSettings::default().stale_hours > 0);
    let sensor = vault.create_fetched_source(&libre(), "Sam", &state("pw")).unwrap();
    let old = vec![sample(Metric::BloodGlucose, at(10, 8), 104.0, "FreeStyle Libre")];
    ingest(&vault, &sensor, old.clone());
    let phone = phone(&vault);
    ingest(&vault, &phone, old);

    let held = vault.health_source(sensor.id).unwrap();
    assert!(held.status.last_received_at.is_some_and(|t| t > at(10, 8)), "fetched just now");
    assert_eq!(held.heard_at(), Some(at(10, 8)));
    let stale: Vec<_> = vault
        .health_today(day(10), "UTC")
        .unwrap()
        .stale_sources
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(stale, vec![sensor.id]);
}

#[test]
fn deleting_a_fetched_source_forgets_its_state() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let source = vault.create_fetched_source(&libre(), "Libre", &state("pw")).unwrap();
    ingest(
        &vault,
        &source,
        vec![sample(Metric::BloodGlucose, at(10, 8), 104.0, "FreeStyle Libre")],
    );
    vault.delete_health_source(source.id).unwrap();
    assert!(matches!(vault.connector_state(source.id), Err(Error::Invalid(_))));
    // What it brought stays.
    let glucose = vault.health_glucose(day(10), day(10), "UTC").unwrap();
    assert_eq!(glucose.readings, 1);
}

// ---- training: settings preservation and merging -----------------------------

#[test]
fn saving_the_whole_settings_keeps_the_stored_exercises_and_routines() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let stored = vault.health_settings().unwrap();
    let own = vault
        .save_own_exercise(&OwnExercise {
            id: String::new(),
            name: "Landmine press".into(),
            primary: vec![jatayu_core::health::Muscle::Chest],
            secondary: vec![jatayu_core::health::Muscle::Triceps],
            measure: jatayu_core::health::training::Measure::WeightReps,
            equipment: "barbell".into(),
        })
        .unwrap();
    assert!(own.id.starts_with("own:"), "{}", own.id);
    let routine = vault
        .save_training_routine(&TrainingRoutine {
            id: String::new(),
            name: "Push day".into(),
            items: vec![RoutineItem {
                exercise: "Barbell_Bench_Press_-_Medium_Grip".into(),
                name: "Barbell Bench Press - Medium Grip".into(),
                sets: 3,
                reps: Some(8),
                weight_kg: Some(80.0),
                seconds: None,
                rest_seconds: None,
                step_kg: None,
                warmup_sets: None,
            }],
        })
        .unwrap();
    assert!(routine.id.starts_with("routine:"), "{}", routine.id);

    // A window holding the settings from before either save cannot undo them.
    let mut stale = stored;
    stale.stale_hours = 12;
    stale.exercises.clear();
    stale.routines.clear();
    vault.save_health_settings(&stale).unwrap();
    let after = vault.health_settings().unwrap();
    assert_eq!(after.exercises, vec![own.clone()]);
    assert_eq!(after.routines, vec![routine.clone()]);
    assert_eq!(after.stale_hours, 12);

    // And the settings save cannot overwrite them from its argument either.
    let mut forged = after.clone();
    forged.exercises = Vec::new();
    forged.routines = Vec::new();
    vault.save_health_settings(&forged).unwrap();
    let after = vault.health_settings().unwrap();
    assert_eq!(after.exercises, vec![own.clone()]);
    assert_eq!(after.routines, vec![routine.clone()]);

    vault.delete_own_exercise(&own.id).unwrap();
    vault.delete_training_routine(&routine.id).unwrap();
    let after = vault.health_settings().unwrap();
    assert!(after.exercises.is_empty(), "{:?}", after.exercises);
    assert!(after.routines.is_empty(), "{:?}", after.routines);
    assert!(vault.delete_own_exercise(&own.id).is_err(), "deleting a missing one says so");
}

fn logged_session(start: Timestamp, end: Timestamp) -> Workout {
    let now = Timestamp::now();
    Workout {
        id: WorkoutId::new(),
        activity: Activity::StrengthTraining,
        name: String::new(),
        start,
        end,
        offset_min: 0,
        active_energy_kcal: None,
        total_energy_kcal: None,
        distance_m: None,
        elevation_up_m: None,
        avg_hr: None,
        max_hr: None,
        effort: None,
        indoor: None,
        source: "Jatayu".into(),
        source_id: None,
        external_id: String::new(),
        route: None,
        note: String::new(),
        exercises: vec![ExerciseLog {
            exercise: "Barbell_Bench_Press_-_Medium_Grip".into(),
            name: "Barbell Bench Press - Medium Grip".into(),
            sets: vec![WorkSet {
                reps: Some(8),
                weight_kg: Some(80.0),
                seconds: None,
                metres: None,
                rpe: None,
                kind: SetKind::Working,
                done_at: Some(start),
            }],
            note: String::new(),
            plan: None,
        }],
        key: String::new(),
        hidden: false,
        created_at: now,
        updated_at: now,
    }
}

fn strength_raw(start: Timestamp, end: Timestamp) -> RawWorkout {
    RawWorkout {
        activity: Activity::StrengthTraining,
        name: "Watch strength".into(),
        start,
        end,
        offset_min: 0,
        active_energy_kcal: Some(200.0),
        total_energy_kcal: None,
        distance_m: None,
        elevation_up_m: None,
        avg_hr: Some(120.0),
        max_hr: Some(150.0),
        effort: None,
        indoor: Some(true),
        source: "Test Watch".into(),
        external_id: "strength-1".into(),
        route: Vec::new(),
        heart_rate: Vec::new(),
    }
}

#[test]
fn a_logged_session_first_is_moved_onto_a_pushed_workout_and_reingesting_keeps_it() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    let start = at(5, 7);
    let end = at(5, 8);
    let logged_start = start + SignedDuration::from_mins(10);
    let logged_end = start + SignedDuration::from_mins(40);
    let logged = vault.save_workout(&logged_session(logged_start, logged_end)).unwrap();
    assert_eq!(logged.exercises.len(), 1);

    let batch = HealthBatch { workouts: vec![strength_raw(start, end)], ..Default::default() };
    let report = vault.ingest_health(phone.id, batch).unwrap();
    assert_eq!(report.workouts_added, 1);
    let held = listed(&vault);
    assert_eq!(held.len(), 1, "the logged one was deleted: {held:?}");
    let source = &held[0];
    assert!(source.id != logged.id);
    assert!(source.source_id.is_some());
    assert_eq!(source.exercises.len(), 1);
    assert_eq!(source.exercises[0].sets[0].reps, Some(8));

    // Edit the source workout's note, then let the watch push the same
    // workout again: the note and the exercises both stay.
    let edited =
        vault.save_workout(&Workout { note: "Felt strong".into(), ..source.clone() }).unwrap();
    assert_eq!(edited.note, "Felt strong");
    let again = vault
        .ingest_health(
            phone.id,
            HealthBatch { workouts: vec![strength_raw(start, end)], ..Default::default() },
        )
        .unwrap();
    assert_eq!(again.workouts_added, 0);
    let after = listed(&vault);
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].note, "Felt strong");
    assert_eq!(after[0].exercises.len(), 1);
    assert_eq!(after[0].exercises[0].sets[0].weight_kg, Some(80.0));
}

#[test]
fn a_pushed_workout_first_takes_a_logged_session_saved_over_it() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    let start = at(5, 7);
    let end = at(5, 8);
    let batch = HealthBatch {
        workouts: vec![RawWorkout {
            activity: Activity::FunctionalTraining,
            external_id: "functional-1".into(),
            ..strength_raw(start, end)
        }],
        ..Default::default()
    };
    vault.ingest_health(phone.id, batch).unwrap();
    let source = listed(&vault)[0].clone();

    let logged = logged_session(
        at(5, 7).checked_add(SignedDuration::from_mins(10)).unwrap(),
        at(5, 7).checked_add(SignedDuration::from_mins(40)).unwrap(),
    );
    let saved = vault.save_workout(&logged).unwrap();
    assert_eq!(saved.id, source.id, "the logged session moved onto the source workout");
    let after = listed(&vault);
    assert_eq!(after.len(), 1, "no separate logged row: {after:?}");
    assert_eq!(after[0].exercises.len(), 1);
    assert_eq!(after[0].exercises[0].sets[0].reps, Some(8));

    // A window that has not seen the merge saves the same session again,
    // with one more set: the held set is not added twice, the new one is.
    let mut more = logged.clone();
    let mut second = more.exercises[0].sets[0].clone();
    second.done_at = Some(at(5, 7).checked_add(SignedDuration::from_mins(15)).unwrap());
    second.reps = Some(6);
    more.exercises[0].sets.push(second);
    let saved = vault.save_workout(&more).unwrap();
    assert_eq!(saved.id, source.id);
    let after = listed(&vault);
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].exercises.len(), 1, "one bench press, not two");
    let reps: Vec<Option<u32>> = after[0].exercises[0].sets.iter().map(|s| s.reps).collect();
    assert_eq!(reps, [Some(8), Some(6)]);

    // Equal sets are counted, not collapsed: two more of the same six reps
    // logged at once land as two, and saving them again adds none.
    let mut repeats = more.clone();
    let third = repeats.exercises[0].sets[1].clone();
    repeats.exercises[0].sets.push(third.clone());
    repeats.exercises[0].sets.push(third);
    vault.save_workout(&repeats).unwrap();
    vault.save_workout(&repeats).unwrap();
    let after = listed(&vault);
    let reps: Vec<Option<u32>> = after[0].exercises[0].sets.iter().map(|s| s.reps).collect();
    assert_eq!(reps, [Some(8), Some(6), Some(6), Some(6)]);

    // A workout of another kind does not swallow a logged session.
    let mut run = strength_raw(at(6, 7), at(6, 8));
    run.activity = Activity::Running;
    run.external_id = "run-1".into();
    vault
        .ingest_health(phone.id, HealthBatch { workouts: vec![run], ..Default::default() })
        .unwrap();
    let separate = logged_session(
        at(6, 7).checked_add(SignedDuration::from_mins(5)).unwrap(),
        at(6, 7).checked_add(SignedDuration::from_mins(30)).unwrap(),
    );
    let saved = vault.save_workout(&separate).unwrap();
    assert_ne!(
        saved.id,
        listed(&vault).iter().find(|w| w.activity == Activity::Running).unwrap().id
    );
    assert_eq!(listed(&vault).len(), 3, "run, source strength and the logged session");
}

/// Stretching, or a run, gone through here while a watch counted it: one
/// workout, whichever came first. A few minutes of it at the end of another
/// workout is a workout of its own, unless that one was strength training.
#[test]
fn exercise_with_no_weights_is_one_workout_with_the_watchs() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    let mins = SignedDuration::from_mins;
    let push = |activity, name: &str, start: Timestamp, end: Timestamp| {
        let raw = RawWorkout { activity, external_id: name.into(), ..strength_raw(start, end) };
        vault
            .ingest_health(phone.id, HealthBatch { workouts: vec![raw], ..Default::default() })
            .unwrap();
    };
    let here = |activity, start: Timestamp, end: Timestamp| Workout {
        activity,
        exercises: Vec::new(),
        ..logged_session(start, end)
    };

    // Here first, then the watch's.
    vault.save_workout(&here(Activity::Running, at(5, 7), at(5, 7) + mins(30))).unwrap();
    push(Activity::Running, "run", at(5, 7) + mins(1), at(5, 7) + mins(31));
    let held = listed(&vault);
    assert_eq!((held.len(), held[0].source_id.is_some()), (1, true), "{held:?}");

    // The watch's first.
    push(Activity::Flexibility, "stretch", at(6, 7), at(6, 7) + mins(12));
    let stretches = Workout {
        activity: Activity::Flexibility,
        ..logged_session(at(6, 7) + mins(1), at(6, 7) + mins(11))
    };
    let saved = vault.save_workout(&stretches).unwrap();
    assert!(saved.source_id.is_some());
    assert_eq!((listed(&vault).len(), saved.exercises.len()), (2, 1));

    // Stretching begun as a run was ending is not the run.
    push(Activity::Running, "another run", at(6, 17), at(6, 17) + mins(30));
    let after = Workout {
        activity: Activity::Flexibility,
        ..logged_session(at(6, 17) + mins(29), at(6, 17) + mins(39))
    };
    assert!(vault.save_workout(&after).unwrap().source_id.is_none());
    assert_eq!(listed(&vault).len(), 4);
}

/// A few minutes that a phone noticed of an hour's walk do not take its place,
/// and what was typed in is not lost to a watch that did not measure it.
#[test]
fn a_logged_workout_gives_way_only_to_one_that_covers_it_and_keeps_its_numbers() {
    let mins = SignedDuration::from_mins;
    let noticed = |activity, name: &str, start: Timestamp, end: Timestamp| HealthBatch {
        workouts: vec![RawWorkout {
            activity,
            external_id: name.into(),
            ..strength_raw(start, end)
        }],
        ..Default::default()
    };
    let typed = |activity, start: Timestamp, end: Timestamp| Workout {
        activity,
        distance_m: Some(5_000.0),
        active_energy_kcal: Some(400.0),
        exercises: Vec::new(),
        ..logged_session(start, end)
    };
    for source_first in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let vault = vault(dir.path());
        let phone = phone(&vault);
        let walk = typed(Activity::Walking, at(5, 7), at(5, 8));
        let run = typed(Activity::Running, at(6, 7), at(6, 7) + mins(30));
        let part = noticed(Activity::Walking, "part", at(5, 7) + mins(20), at(5, 7) + mins(25));
        let whole = noticed(Activity::Running, "whole", at(6, 7) + mins(1), at(6, 7) + mins(31));
        let push = || {
            for batch in [part.clone(), whole.clone()] {
                vault.ingest_health(phone.id, batch).unwrap();
            }
        };
        if source_first {
            push();
        }
        for w in [&walk, &run] {
            vault.save_workout(w).unwrap();
        }
        if !source_first {
            push();
        }
        let held = listed(&vault);
        assert_eq!(held.len(), 3, "{held:?}");
        let kept = held.iter().find(|w| w.id == walk.id).unwrap();
        assert_eq!((kept.end, kept.distance_m), (walk.end, Some(5_000.0)));
        let ran = held.iter().find(|w| w.activity == Activity::Running).unwrap();
        assert!(ran.source_id.is_some());
        // The watch's own figure where it has one.
        assert_eq!((ran.distance_m, ran.active_energy_kcal), (Some(5_000.0), Some(200.0)));
    }
}

// ---- the dashboard and comparisons --------------------------------------------

fn meal_with_extra(vault: &Vault, at_stamp: Timestamp, key: &str, amount: f64) {
    let meal = Meal {
        id: MealId::new(),
        at: at_stamp,
        offset_min: 0,
        slot: Default::default(),
        name: "Logged".into(),
        items: vec![MealItem {
            food_id: None,
            name: "Logged".into(),
            amount: 100.0,
            unit: "g".into(),
            grams: Some(100.0),
            nutrients: Nutrients {
                extra: std::collections::BTreeMap::from([(key.to_string(), amount)]),
                ..Default::default()
            },
            estimated: false,
            doubt: String::new(),
            reference: None,
        }],
        photo: None,
        note: String::new(),
        created_at: at_stamp,
        updated_at: at_stamp,
    };
    vault.save_meal(&meal).unwrap();
}

#[test]
fn the_dashboard_gathers_every_section_and_leaves_empty_series_out() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let phone = phone(&vault);
    let today = Timestamp::now().to_zoned(TimeZone::UTC).date();
    let ago = |n: i64| today.checked_sub(jiff::Span::new().days(n)).unwrap();
    let stamp = |d: Date, h: i8| TimeZone::UTC.to_timestamp(d.at(h, 0, 0, 0)).unwrap();

    let mut samples = vec![
        sample(Metric::Weight, stamp(ago(2), 7), 80.5, "Scale"),
        sample(Metric::Weight, stamp(ago(0), 7), 80.0, "Scale"),
        sample(Metric::RestingHeartRate, stamp(ago(20), 7), 70.0, "Watch"),
        sample(Metric::RestingHeartRate, stamp(ago(2), 7), 56.0, "Watch"),
        sample(Metric::RestingHeartRate, stamp(ago(0), 7), 55.0, "Watch"),
        sample(Metric::Vo2Max, stamp(ago(3), 8), 42.0, "Watch"),
        lasting(Metric::MindfulMinutes, stamp(ago(1), 7), 600, 10.0, "Jatayu"),
        sample(Metric::BloodGlucose, stamp(ago(0), 8), 100.0, "CGM"),
        sample(
            Metric::BloodGlucose,
            stamp(ago(0), 8).checked_add(SignedDuration::from_secs(300)).unwrap(),
            115.0,
            "CGM",
        ),
    ];
    // Two weeks of nights, with the older seven after a drinking day and a
    // lower HRV.
    for i in 0..14 {
        let night = ago(13 - i);
        let prev = ago(14 - i);
        samples.push(lasting(Metric::SleepStage, stamp(prev, 23), 8 * 3600, 3.0, "Watch"));
        samples.push(sample(
            Metric::HeartRateVariability,
            stamp(night, 2),
            if i < 7 { 40.0 } else { 50.0 },
            "Watch",
        ));
        if i < 7 {
            meal_with_extra(&vault, stamp(prev, 20), "alcohol_g", 30.0);
        }
    }
    ingest(&vault, &phone, samples);
    let run = Workout {
        id: WorkoutId::new(),
        activity: Activity::Running,
        name: "Run".into(),
        start: stamp(ago(1), 7),
        end: stamp(ago(1), 8),
        offset_min: 0,
        active_energy_kcal: Some(300.0),
        total_energy_kcal: None,
        distance_m: Some(6000.0),
        elevation_up_m: None,
        avg_hr: Some(140.0),
        max_hr: Some(160.0),
        effort: Some(6.0),
        indoor: None,
        source: "Jatayu".into(),
        source_id: None,
        external_id: String::new(),
        route: None,
        note: String::new(),
        exercises: Vec::new(),
        key: String::new(),
        hidden: false,
        created_at: stamp(ago(1), 8),
        updated_at: stamp(ago(1), 8),
    };
    vault.save_workout(&run).unwrap();
    // A run long before, inside only the 90-day window.
    vault
        .save_workout(&Workout {
            id: WorkoutId::new(),
            start: stamp(ago(80), 7),
            end: stamp(ago(80), 8),
            created_at: stamp(ago(80), 8),
            updated_at: stamp(ago(80), 8),
            ..run.clone()
        })
        .unwrap();
    let mood_at = stamp(ago(0), 12);
    vault
        .save_health_entry(&HealthEntry {
            id: HealthEntryId::new(),
            at: mood_at,
            offset_min: 0,
            kind: EntryKind::Mood {
                valence: 2,
                feelings: vec!["calm".into()],
                about: Vec::new(),
                momentary: false,
            },
            note: String::new(),
            created_at: mood_at,
            updated_at: mood_at,
        })
        .unwrap();

    // The comparisons say the HRV was lower after the seven drinking days.
    let insights = vault.health_insights(today, "UTC").unwrap();
    let hrv = insights.iter().find(|i| i.key == "alcohol_hrv").expect("an HRV comparison");
    assert_eq!((hrv.with_days, hrv.other_days), (7, 7));
    assert!(hrv.text.contains("tended to be 20% lower"), "{}", hrv.text);

    let dashboard = vault.health_dashboard(today, 30, "UTC").unwrap();
    assert_eq!((dashboard.date, dashboard.days), (today, 30));
    assert_eq!(dashboard.readiness.date, today);
    assert!(!dashboard.training.load.by_day.is_empty());
    assert_eq!(dashboard.mind.to, today);
    assert_eq!(dashboard.nutrition.date, today);
    assert_eq!(dashboard.nutrition_coverage.items, 7);
    assert!(dashboard.insights.iter().any(|i| i.key == "alcohol_hrv"));
    let keys: Vec<&str> = dashboard.trends.iter().map(|t| t.key.as_str()).collect();
    for expected in [
        "weight",
        "resting_hr",
        "hrv",
        "sleep_score",
        "training_load",
        "vo2_max",
        "glucose_in_range",
        "mood",
        "mindful_minutes",
    ] {
        assert!(keys.contains(&expected), "{expected} missing from {keys:?}");
    }
    let weight = dashboard.trends.iter().find(|t| t.key == "weight").unwrap();
    assert_eq!(weight.points.len(), 2);
    assert!(weight.points.iter().all(|p| p.reference.is_some()));
    let glucose = dashboard.trends.iter().find(|t| t.key == "glucose_in_range").unwrap();
    assert!(glucose.points.iter().all(|p| p.value == 100.0));

    // A week's baseline is still thirty days long: it reads the days before
    // the window, and shows only the window's days.
    let week = vault.health_dashboard(today, 7, "UTC").unwrap();
    let resting = week.trends.iter().find(|t| t.key == "resting_hr").unwrap();
    assert_eq!(resting.points.iter().map(|p| p.date).collect::<Vec<_>>(), [ago(2), ago(0)]);
    assert_eq!(resting.points[0].reference, Some(63.0), "{:?}", resting.points);
    // The load chart covers the whole window, not only the summary's 56 days.
    let quarter = vault.health_dashboard(today, 90, "UTC").unwrap();
    let load = quarter.trends.iter().find(|t| t.key == "training_load").unwrap();
    assert_eq!(load.points.len(), 90);
    assert_eq!(load.points[0].date, ago(89));
    let old_run = load.points.iter().find(|p| p.date == ago(80)).unwrap();
    assert!(old_run.value > 0.0, "{old_run:?}");

    // A vault with nothing in it has no trend series at all.
    let empty_dir = tempfile::tempdir().unwrap();
    let empty = support::vault(empty_dir.path()).health_dashboard(today, 7, "UTC").unwrap();
    assert!(empty.trends.is_empty(), "{:?}", empty.trends);
    assert!(vault.health_dashboard(today, 14, "UTC").is_err(), "days is 7, 30 or 90");
}

#[test]
fn runs_and_walks_of_a_kilometre_get_distance_duration_and_pace_records() {
    let run = |minutes: i64, metres: f64| {
        let start = at(5, 7);
        let end = plus(start, minutes * 60);
        Workout { distance_m: Some(metres), ..typed(Activity::Running, start, end) }
    };
    let walk = |minutes: i64, metres: f64| {
        let start = at(5, 9);
        let end = plus(start, minutes * 60);
        Workout { distance_m: Some(metres), ..typed(Activity::Walking, start, end) }
    };
    let short_walk = walk(10, 900.0);
    let long_walk = walk(25, 2_000.0);
    let strength = Workout {
        distance_m: Some(3_000.0),
        ..typed(Activity::StrengthTraining, at(5, 18), plus(at(5, 18), 1_800))
    };
    let workouts = vec![
        run(30, 5_000.0),
        run(60, 10_000.0),
        run(25, 5_000.0),
        short_walk,
        long_walk,
        strength,
    ];
    let records = jatayu_core::health::training::records(&workouts);
    use jatayu_core::health::PersonalRecordKind;
    let of = |kind: PersonalRecordKind, exercise: &str| -> Vec<f64> {
        records
            .iter()
            .filter(|record| record.kind == kind && record.exercise == exercise)
            .map(|record| record.value)
            .collect()
    };

    let distance = of(PersonalRecordKind::LongestDistance, "running");
    assert_eq!(distance, [10_000.0]);
    let named = records
        .iter()
        .find(|record| {
            record.kind == PersonalRecordKind::LongestDistance && record.exercise == "running"
        })
        .unwrap();
    assert_eq!(named.name, "Running");
    assert_eq!(of(PersonalRecordKind::LongestDuration, "running"), [3_600.0]);
    assert_eq!(of(PersonalRecordKind::FastestPace, "running"), [300.0], "25 minutes for 5 km");
    assert_eq!(of(PersonalRecordKind::LongestDistance, "walking"), [2_000.0]);
    assert_eq!(of(PersonalRecordKind::FastestPace, "walking"), [750.0]);
    assert!(
        records.iter().all(|record| record.exercise != "strengthTraining"),
        "only runs and walks carry these records"
    );
}

#[test]
fn saving_a_workout_matches_a_session_due_the_same_day() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let area = jatayu_core::purpose::Area::new("Health");
    vault.save_area(&area).unwrap();
    let goal = jatayu_core::purpose::Goal::new(area.id, "Run regularly");
    vault.save_goal(&goal).unwrap();
    let day = Date::constant(2026, 10, 6);
    let zone = vault.zone();
    let start = zone.to_timestamp(day.at(9, 0, 0, 0)).unwrap();
    let end = start + SignedDuration::from_mins(30);
    let mut task = jatayu_core::task::Task::new("Morning run");
    task.due_date = Some(day);
    let mut session = jatayu_core::task::Session::new(goal.id);
    session.activity = Some(Activity::Running);
    task.session = Some(session);
    vault.save_task(&task).unwrap();
    let saved = vault.save_workout(&typed(Activity::Running, start, end)).unwrap();
    let after = vault.task(task.id).unwrap();
    assert_eq!(after.status, jatayu_core::task::TaskStatus::Done);
    let held = after.session.unwrap();
    assert_eq!(held.workout_id, Some(saved.id));
    assert_eq!(after.completed_at, Some(saved.end));
}

#[test]
fn ingesting_a_workout_matches_a_session_due_the_same_day() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let source = phone(&vault);
    let area = jatayu_core::purpose::Area::new("Health");
    vault.save_area(&area).unwrap();
    let goal = jatayu_core::purpose::Goal::new(area.id, "Walk more");
    vault.save_goal(&goal).unwrap();
    let day = Date::constant(2026, 10, 7);
    let zone = vault.zone();
    let start = zone.to_timestamp(day.at(10, 0, 0, 0)).unwrap();
    let end = start + SignedDuration::from_mins(40);
    let mut task = jatayu_core::task::Task::new("Lunch walk");
    task.due_date = Some(day);
    let mut session = jatayu_core::task::Session::new(goal.id);
    session.activity = Some(Activity::Walking);
    task.session = Some(session);
    vault.save_task(&task).unwrap();
    let raw = RawWorkout {
        activity: Activity::Walking,
        name: "Lunch walk".into(),
        start,
        end,
        external_id: "walk-1".into(),
        ..run("Lunch walk", 100.0)
    };
    workouts(&vault, &source, vec![raw]);
    let after = vault.task(task.id).unwrap();
    assert_eq!(after.status, jatayu_core::task::TaskStatus::Done);
    let held = after.session.unwrap();
    let workout = held.workout_id.expect("the ingested workout was linked");
    assert_eq!(vault.workout_detail(workout).unwrap().workout.end, end);
    assert_eq!(after.completed_at, Some(end));
}
