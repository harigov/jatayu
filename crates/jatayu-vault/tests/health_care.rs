//! The rules the vault applies to the care half of Health, over a real
//! SQLite backend: a dose change remembered, a supply that runs down, due
//! doses and adherence, a source's dose events matched and not filed twice,
//! a template that makes its symptom trackers, a condition's targets, a
//! document's results accepted, foods that know when they were last eaten,
//! and what deleting a condition leaves behind.

mod support;
use jatayu_core::measure::Access;
use support::vault;

use jatayu_core::files::{FileOrigin, FileStatus, ImportOptions, RefKind};
use jatayu_core::health::templates;
use jatayu_core::health::{
    Adherence, Allergy, AllergyKind, BodyCheckin, BodyRegion, CarePlan, CareTarget, CheckinPhoto,
    CheckinSource, Code, Condition, ConditionStatus, Connector, DocKind, Dose, DoseChange,
    DoseOrigin, DoseStatus, EntryKind, ExtractionState, Food, FoodSource, HealthBatch, HealthEntry,
    HealthSource, Instrument, LabFlag, LabOrigin, LabResult, LabSchedule, Meal, MealItem, MealSlot,
    Measure, MedKind, MedSchedule, MedStatus, Medication, Metric, MindSettings, Nutrients,
    PhotoView, RawDose, Severity, Side, SizeGroup, SourceStatus, Stat, Supply, TemplateChoice,
    TemplateKey,
};
use jatayu_core::trash::TrashKind;
use jatayu_core::{
    AllergyId, BodyCheckinId, ConditionId, DoseId, FileId, FoodId, HealthEntryId, HealthSourceId,
    LabResultId, MealId, MedicationId, TrackerKind, Vault,
};
use jiff::civil::{Date, Time};
use jiff::{Span, Timestamp};

// ---- things to build -------------------------------------------------------

fn today() -> Date {
    jiff::Zoned::now().date()
}

fn days_ago(days: i64) -> Date {
    today().checked_sub(Span::new().days(days)).unwrap()
}

/// `hour:minute` UTC on `date`.
fn at(date: Date, hour: i8, minute: i8) -> Timestamp {
    format!("{date}T{hour:02}:{minute:02}:00Z").parse().unwrap()
}

fn medication(name: &str) -> Medication {
    let now = Timestamp::now();
    Medication {
        id: MedicationId::new(),
        name: name.into(),
        kind: MedKind::Prescription,
        form: String::new(),
        strength: String::new(),
        dose: 1.0,
        dose_unit: String::new(),
        schedule: MedSchedule::Daily { times: vec![Time::constant(8, 0, 0, 0)] },
        rules: Vec::new(),
        tags: Vec::new(),
        contents: None,
        status: MedStatus::Active,
        started: None,
        stopped: None,
        stop_reason: String::new(),
        history: Vec::new(),
        dose_steps: Vec::new(),
        terms: Vec::new(),
        condition_ids: Vec::new(),
        prescriber: String::new(),
        pharmacy: String::new(),
        supply: None,
        remind: true,
        codes: Vec::new(),
        source_names: Vec::new(),
        notes: String::new(),
        sort_order: 0,
        created_at: now,
        updated_at: now,
    }
}

fn dose(medication: &Medication, at: Timestamp, status: DoseStatus, amount: Option<f64>) -> Dose {
    let now = Timestamp::now();
    Dose {
        id: DoseId::new(),
        medication_id: medication.id,
        scheduled_at: None,
        at,
        offset_min: None,
        status,
        amount,
        origin: DoseOrigin::Manual,
        note: String::new(),
        key: String::new(),
        hidden: false,
        created_at: now,
        updated_at: now,
    }
}

fn raw_dose(name: &str, codes: Vec<Code>, at: Timestamp) -> RawDose {
    RawDose {
        name: name.into(),
        aliases: Vec::new(),
        codes,
        at,
        offset_min: None,
        scheduled_at: None,
        status: DoseStatus::Taken,
        amount: None,
        unit: String::new(),
        source: "Health".into(),
    }
}

fn code(system: &str, value: &str) -> Code {
    Code { system: system.into(), code: value.into(), display: String::new() }
}

fn lab(code: &str, name: &str, value: f64, collected: Date, unit: &str) -> LabResult {
    let now = Timestamp::now();
    LabResult {
        id: LabResultId::new(),
        code: code.into(),
        name: name.into(),
        value: Some(value),
        text: String::new(),
        unit: unit.into(),
        ref_low: None,
        ref_high: None,
        ref_text: String::new(),
        flag: LabFlag::None,
        collected,
        collected_at: None,
        lab: String::new(),
        panel: String::new(),
        document_id: None,
        origin: LabOrigin::Manual,
        note: String::new(),
        created_at: now,
        updated_at: now,
    }
}

fn condition(name: &str, plan: CarePlan) -> Condition {
    let now = Timestamp::now();
    Condition {
        id: ConditionId::new(),
        name: name.into(),
        template: None,
        status: ConditionStatus::Active,
        diagnosed: None,
        codes: Vec::new(),
        plan,
        notes: String::new(),
        created_at: now,
        updated_at: now,
    }
}

fn food(name: &str) -> Food {
    let now = Timestamp::now();
    Food {
        id: FoodId::new(),
        name: name.into(),
        brand: String::new(),
        barcode: String::new(),
        source: FoodSource::Own,
        per_100g: Nutrients { kcal: 52.0, carbs_g: 14.0, ..Default::default() },
        servings: Vec::new(),
        favorite: false,
        last_used: None,
        use_count: 0,
        created_at: now,
        updated_at: now,
    }
}

fn eaten(food: &Food, kcal: f64) -> MealItem {
    MealItem {
        food_id: Some(food.id),
        name: food.name.clone(),
        amount: 100.0,
        unit: "g".into(),
        grams: Some(100.0),
        nutrients: Nutrients { kcal, ..Default::default() },
        estimated: false,
        doubt: String::new(),
        reference: None,
    }
}

fn meal(at: Timestamp, items: Vec<MealItem>) -> Meal {
    let now = Timestamp::now();
    Meal {
        id: MealId::new(),
        at,
        offset_min: 0,
        slot: MealSlot::Lunch,
        name: String::new(),
        items,
        photo: None,
        note: String::new(),
        created_at: now,
        updated_at: now,
    }
}

fn checkin(at: Timestamp, photos: Vec<CheckinPhoto>) -> BodyCheckin {
    let now = Timestamp::now();
    BodyCheckin {
        id: BodyCheckinId::new(),
        at,
        offset_min: 0,
        source: if photos.is_empty() { CheckinSource::Hand } else { CheckinSource::Photos },
        photos,
        body_fat_pct: Some(20.0),
        body_fat_from: None,
        sizes: std::collections::BTreeMap::from([(SizeGroup::Chest, 0.2)]),
        summary: String::new(),
        note: String::new(),
        created_at: now,
        updated_at: now,
    }
}

fn a_source(vault: &Vault) -> HealthSource {
    let now = Timestamp::now();
    vault
        .save_health_source(&HealthSource {
            id: HealthSourceId::new(),
            connector: Connector::APPLE_EXPORT,
            name: "Apple Health".into(),
            paused: false,
            status: SourceStatus::default(),
            token_id: String::new(),
            fetched: false,
            created_at: now,
            updated_at: now,
        })
        .unwrap()
}

fn choosing(symptoms: &[&str]) -> TemplateChoice {
    TemplateChoice {
        plan: None,
        symptoms: symptoms.iter().map(|s| s.to_string()).collect(),
        diagnosed: None,
    }
}

/// A file added the way the interface adds one: into the files catalog,
/// sealed, as Health's.
fn uploaded(vault: &Vault, bytes: &[u8], name: &str) -> FileId {
    let opts = ImportOptions { encrypted: Some(true), ..ImportOptions::new(FileOrigin::Health) };
    vault.import_bytes(bytes, name, &opts).unwrap().id
}

fn remaining(vault: &Vault, medication: &Medication) -> f64 {
    vault.get_medication(medication.id).unwrap().supply.unwrap().remaining
}

// ---- medications -----------------------------------------------------------

#[test]
fn a_change_of_dose_is_written_into_the_history_dated_today() {
    // What a lab recheck is counted from. Nobody types "I changed it
    // today" into a form that is already asking about the new dose, so the
    // vault does.
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let mut thyroid = medication("Levothyroxine");
    thyroid.dose = 50.0;
    thyroid.strength = "50 mcg".into();
    let first = vault.save_medication(&thyroid).unwrap();
    assert!(first.history.is_empty(), "a first prescription is not a change");

    let before = today();
    let mut raised = first.clone();
    raised.dose = 75.0;
    raised.strength = "75 mcg".into();
    let second = vault.save_medication(&raised).unwrap();
    let after = today();
    assert_eq!(second.history.len(), 1, "{:?}", second.history);
    let change = &second.history[0];
    assert!(change.on == before || change.on == after, "dated {}", change.on);
    assert_eq!((change.dose, change.strength.as_str()), (75.0, "75 mcg"));

    // Changing something else is not a change of dose.
    let mut noted = second.clone();
    noted.notes = "with water".into();
    assert_eq!(vault.save_medication(&noted).unwrap().history.len(), 1);

    // A second change on the same day is not written beside the first.
    let mut again = vault.get_medication(thyroid.id).unwrap();
    again.dose = 88.0;
    assert_eq!(vault.save_medication(&again).unwrap().history.len(), 1);
}

#[test]
fn a_change_the_caller_dated_is_not_written_a_second_time() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let mut thyroid = medication("Levothyroxine");
    thyroid.dose = 50.0;
    vault.save_medication(&thyroid).unwrap();

    let mut raised = vault.get_medication(thyroid.id).unwrap();
    raised.dose = 75.0;
    raised.history.push(DoseChange {
        on: today(),
        dose: 75.0,
        strength: String::new(),
        note: "after the October labs".into(),
    });
    let saved = vault.save_medication(&raised).unwrap();
    assert_eq!(saved.history.len(), 1);
    assert_eq!(saved.history[0].note, "after the October labs");
}

#[test]
fn a_save_by_a_client_that_sends_no_terms_keeps_them() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let pills = vault.save_medication(&medication("Metformin")).unwrap();
    assert!(pills.terms.is_empty(), "a first prescription is not a change");

    let mut paused = pills.clone();
    paused.status = MedStatus::Paused;
    let paused = vault.save_medication(&paused).unwrap();
    assert_eq!(paused.terms.last().map(|term| term.status), Some(MedStatus::Paused));
    assert!(paused.terms.len() >= 2, "{:?}", paused.terms);

    let mut older = paused.clone();
    older.terms = Vec::new();
    older.notes = "with water".into();
    assert_eq!(vault.save_medication(&older).unwrap().terms, paused.terms);
    assert_eq!(vault.get_medication(pills.id).unwrap().terms, paused.terms);
}

#[test]
fn a_taken_dose_comes_off_the_supply_and_never_below_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let mut pills = medication("Metformin");
    pills.dose = 2.0;
    pills.supply = Some(Supply { remaining: 30.0, refill_days: 7, last_refill: None });
    vault.save_medication(&pills).unwrap();
    let day = days_ago(1);

    // No amount: the medication's own dose.
    let taken = vault.log_dose(&dose(&pills, at(day, 8, 0), DoseStatus::Taken, None)).unwrap();
    assert_eq!(remaining(&vault, &pills), 28.0);
    assert!(taken.key.is_empty(), "a typed-in dose has no source key");

    vault.log_dose(&dose(&pills, at(day, 9, 0), DoseStatus::Taken, Some(5.0))).unwrap();
    assert_eq!(remaining(&vault, &pills), 23.0);

    // Skipped took nothing, and an amount it came with is not believed.
    let skipped =
        vault.log_dose(&dose(&pills, at(day, 10, 0), DoseStatus::Skipped, Some(9.0))).unwrap();
    assert_eq!(skipped.amount, None);
    assert_eq!(remaining(&vault, &pills), 23.0);

    // Editing a dose already logged hands over no more pills.
    let mut edited = taken.clone();
    edited.note = "with lunch".into();
    vault.log_dose(&edited).unwrap();
    assert_eq!(remaining(&vault, &pills), 23.0);

    vault.log_dose(&dose(&pills, at(day, 11, 0), DoseStatus::Taken, Some(100.0))).unwrap();
    assert_eq!(remaining(&vault, &pills), 0.0);

    let all = vault.list_doses(at(days_ago(2), 0, 0), at(today(), 23, 59), Some(pills.id)).unwrap();
    assert_eq!(all.len(), 4, "the edit was the first dose again, not a fifth");
    assert_eq!(all.iter().find(|d| d.id == taken.id).unwrap().note, "with lunch");
}

#[test]
fn a_dose_of_a_medication_that_is_not_there_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let ghost = medication("Never saved");
    let err =
        vault.log_dose(&dose(&ghost, at(days_ago(1), 8, 0), DoseStatus::Taken, None)).unwrap_err();
    assert_eq!(err.code(), "invalid", "{err}");
}

#[test]
fn deleting_a_medication_takes_its_doses() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let pills = medication("Aspirin");
    vault.save_medication(&pills).unwrap();
    vault.log_dose(&dose(&pills, at(days_ago(1), 8, 0), DoseStatus::Taken, None)).unwrap();

    vault.delete_medication(pills.id).unwrap();
    assert!(vault.list_medications().unwrap().is_empty());
    let left = vault.list_doses(at(days_ago(2), 0, 0), at(today(), 23, 59), None).unwrap();
    assert!(left.is_empty(), "{left:?}");
}

// ---- due doses and adherence -----------------------------------------------

#[test]
fn due_doses_are_answered_by_what_was_logged_and_adherence_counts_the_rest() {
    // Three days back, so every due time is long past its window whatever
    // hour the test runs at.
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    // A dose keeps the offset of the person's zone, which is the machine's
    // until they choose one.
    let mut settings = vault.agent_settings().unwrap();
    settings.timezone = Some("UTC".into());
    vault.save_agent_settings(&settings).unwrap();
    let date = days_ago(3);
    let mut thyroid = medication("Levothyroxine");
    thyroid.schedule =
        MedSchedule::Daily { times: vec![Time::constant(8, 0, 0, 0), Time::constant(20, 0, 0, 0)] };
    vault.save_medication(&thyroid).unwrap();
    vault.log_dose(&dose(&thyroid, at(date, 8, 5), DoseStatus::Taken, None)).unwrap();

    let due = vault.doses_due(date, "UTC").unwrap();
    assert_eq!(due.len(), 2, "{due:?}");
    assert_eq!(due[0].due_at, at(date, 8, 0));
    assert!(due[0].dose.is_some());
    assert_eq!(due[1].due_at, at(date, 20, 0));
    assert!(due[1].dose.is_none() && due[1].overdue);

    let expected = Adherence { due: 2, taken: 1, skipped: 0, missed: 1, on_time: 1 };
    assert_eq!(vault.medication_adherence(Some(thyroid.id), date, date, "UTC").unwrap(), expected);
    assert_eq!(vault.medication_adherence(None, date, date, "UTC").unwrap(), expected);

    let unknown = vault.medication_adherence(Some(MedicationId::new()), date, date, "UTC");
    assert_eq!(unknown.unwrap_err().code(), "not_found");
    assert_eq!(vault.doses_due(date, "Mars/Olympus").unwrap_err().code(), "invalid");
    let backwards = vault.medication_adherence(None, date, days_ago(5), "UTC");
    assert_eq!(backwards.unwrap_err().code(), "invalid");
}

// ---- a source's dose events ------------------------------------------------

#[test]
fn a_sources_dose_events_are_matched_by_code_then_name_and_filed_once() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let mut thyroid = medication("Levothyroxine");
    thyroid.codes = vec![code("rxnorm", "10582")];
    let mut metformin = medication("Metformin");
    metformin.strength = "500 mg".into();
    vault.save_medication(&thyroid).unwrap();
    vault.save_medication(&metformin).unwrap();
    let source = a_source(&vault);
    let day = Date::constant(2026, 11, 10);

    let events = vec![
        // By code, under a brand the list does not know.
        raw_dose("Synthroid", vec![code("RxNorm", "10582")], at(day, 8, 0)),
        // By the name that one just taught, with no code.
        raw_dose("SYNTHROID", vec![], at(day, 20, 0)),
        // By name and strength.
        raw_dose("metformin 500 mg", vec![], at(day, 9, 0)),
        // By nothing.
        raw_dose("Mystery pill", vec![], at(day, 10, 0)),
    ];
    let batch = || HealthBatch { doses: events.clone(), ..Default::default() };
    let report = vault.ingest_health(source.id, batch()).unwrap();
    assert_eq!((report.doses_added, report.doses_unmatched), (3, 1), "{report:?}");

    let from = at(day, 0, 0);
    let to = at(day.tomorrow().unwrap(), 0, 0);
    let filed = vault.list_doses(from, to, None).unwrap();
    assert_eq!(filed.len(), 3);
    assert!(filed.iter().all(|d| d.origin == DoseOrigin::Source));
    assert!(filed.iter().all(|d| {
        d.key.len() == 32 && d.key.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
    }));
    let of = |m: &Medication| filed.iter().filter(|d| d.medication_id == m.id).count();
    assert_eq!((of(&thyroid), of(&metformin)), (2, 1));

    // The brand is remembered once; a medication's own name is not.
    let names = vault.get_medication(thyroid.id).unwrap().source_names;
    assert_eq!(names, ["Synthroid"]);
    assert!(vault.get_medication(metformin.id).unwrap().source_names.is_empty());

    // The same push again files nothing, and the stranger is counted again.
    let again = vault.ingest_health(source.id, batch()).unwrap();
    assert_eq!((again.doses_added, again.doses_unmatched), (0, 1), "{again:?}");
    assert_eq!(vault.list_doses(from, to, None).unwrap().len(), 3);

    // Skipped at the same minute is another event, not a repeat of that one.
    let mut skipped = raw_dose("Synthroid", vec![], at(day, 8, 0));
    skipped.status = DoseStatus::Skipped;
    let batch = HealthBatch { doses: vec![skipped], ..Default::default() };
    assert_eq!(vault.ingest_health(source.id, batch).unwrap().doses_added, 1);
    assert_eq!(vault.list_doses(from, to, None).unwrap().len(), 4);
}

#[test]
fn a_dose_alias_matches_a_medication_without_changing_identity() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let thyroid = medication("Thyroid pill");
    vault.save_medication(&thyroid).unwrap();
    let source = a_source(&vault);
    let day = Date::constant(2026, 11, 10);

    let mut dose = raw_dose("Levothyroxine", vec![], at(day, 8, 0));
    dose.aliases = vec!["Thyroid pill".into()];
    let batch = || HealthBatch { doses: vec![dose.clone()], ..Default::default() };
    let report = vault.ingest_health(source.id, batch()).unwrap();
    assert_eq!((report.doses_added, report.doses_unmatched), (1, 0), "{report:?}");
    // Same name and time is the same dose even when the nickname differs;
    // the alias never becomes the identity.
    let mut renamed = dose;
    renamed.aliases = vec!["Something else".into()];
    renamed.name = "levothyroxine".into();
    let again = vault
        .ingest_health(source.id, HealthBatch { doses: vec![renamed], ..Default::default() })
        .unwrap();
    assert_eq!(again.doses_added, 0, "{again:?}");
    let from = at(day, 0, 0);
    let to = at(day.tomorrow().unwrap(), 0, 0);
    assert_eq!(vault.list_doses(from, to, None).unwrap().len(), 1);
}

// ---- conditions ------------------------------------------------------------

#[test]
fn a_template_makes_its_symptom_trackers_and_a_plan_the_person_owns() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let template = templates::get(TemplateKey::Hypothyroidism);
    let choice = TemplateChoice {
        diagnosed: Some(Date::constant(2025, 3, 1)),
        ..choosing(&["Fatigue", " feeling cold ", "FATIGUE"])
    };

    let made = vault.apply_condition_template(TemplateKey::Hypothyroidism, &choice).unwrap();
    assert_eq!(made.template, Some(TemplateKey::Hypothyroidism));
    assert_eq!(made.name, template.name);
    assert_eq!(made.status, ConditionStatus::Active);
    assert_eq!(made.diagnosed, Some(Date::constant(2025, 3, 1)));
    assert_eq!(made.codes, template.codes);
    assert_eq!(made.plan.targets, template.plan.targets);
    assert_eq!(made.plan.labs, template.plan.labs);
    assert_eq!(made.plan.template_version, template.version);

    // "FATIGUE" is the symptom "Fatigue" again.
    assert_eq!(made.plan.tracker_ids.len(), 2);
    let names: Vec<String> = made
        .plan
        .tracker_ids
        .iter()
        .map(|id| vault.tracker(&Access::everything(), *id).unwrap().name)
        .collect();
    assert_eq!(names, ["Fatigue", "feeling cold"]);
    for id in &made.plan.tracker_ids {
        let tracker = vault.tracker(&Access::everything(), *id).unwrap();
        assert_eq!(tracker.kind, TrackerKind::Scale);
        assert_eq!(tracker.scale_max, 10.0);
    }
    assert_eq!(vault.get_condition(made.id).unwrap().plan.tracker_ids, made.plan.tracker_ids);
}

#[test]
fn a_plan_edited_on_the_checklist_is_kept_and_carries_no_stranger_trackers() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let target = CareTarget {
        label: "A1c below 7".into(),
        measure: Measure::Lab { code: "4548-4".into() },
        low: None,
        high: Some(7.0),
        use_reference_range: false,
        window_days: 0,
        note: String::new(),
    };
    let foreign = jatayu_core::TrackerId::new();
    let plan = CarePlan { targets: vec![target], tracker_ids: vec![foreign], ..Default::default() };
    let choice = TemplateChoice { plan: Some(plan), ..choosing(&[]) };

    let made = vault.apply_condition_template(TemplateKey::Type2Diabetes, &choice).unwrap();
    assert_eq!(made.plan.targets.len(), 1);
    assert_eq!(made.plan.targets[0].label, "A1c below 7");
    assert!(made.plan.tracker_ids.is_empty(), "an id the checklist carried must not stay");
}

#[test]
fn a_condition_report_says_where_a_lab_target_stands_and_what_is_due() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let a1c = CareTarget {
        label: "A1c below 7".into(),
        measure: Measure::Lab { code: "4548-4".into() },
        low: None,
        high: Some(7.0),
        use_reference_range: false,
        window_days: 0,
        note: String::new(),
    };
    // Nothing has been measured for this one, so there is nothing to judge.
    let steps = CareTarget {
        label: "8,000 steps".into(),
        measure: Measure::Metric { metric: Metric::Steps, stat: Stat::Sum },
        low: Some(8000.0),
        high: None,
        use_reference_range: false,
        window_days: 7,
        note: String::new(),
    };
    let recheck = LabSchedule {
        code: "4548-4".into(),
        name: "A1c".into(),
        every_days: 90,
        after_change_days: None,
        after_change_tag: String::new(),
    };
    let plan = CarePlan { targets: vec![a1c, steps], labs: vec![recheck], ..Default::default() };
    let diabetes = vault.save_condition(&condition("Type 2 diabetes", plan)).unwrap();
    let mut mine = medication("Metformin");
    mine.condition_ids = vec![diabetes.id];
    vault.save_medication(&mine).unwrap();
    vault.save_medication(&medication("Vitamin D")).unwrap();
    vault.save_lab(&lab("4548-4", "Hemoglobin A1c", 6.4, days_ago(30), "%")).unwrap();

    let report = vault.condition_report(diabetes.id, today(), "UTC").unwrap();
    assert_eq!(report.targets.len(), 2);
    assert_eq!((report.targets[0].state.as_str(), report.targets[0].value), ("met", Some(6.4)));
    assert_eq!((report.targets[1].state.as_str(), report.targets[1].value), ("unknown", None));
    assert_eq!(report.medications.len(), 1);
    assert_eq!(report.medications[0].id, mine.id);
    assert_eq!(report.labs_due.len(), 1);
    assert_eq!(report.labs_due[0].last, Some(days_ago(30)));
    assert!(!report.labs_due[0].overdue, "ninety days from thirty days ago is not yet");

    // A newer, higher result is the one that counts.
    vault.save_lab(&lab("4548-4", "Hemoglobin A1c", 7.8, days_ago(1), "%")).unwrap();
    let report = vault.condition_report(diabetes.id, today(), "UTC").unwrap();
    assert_eq!((report.targets[0].state.as_str(), report.targets[0].value), ("notMet", Some(7.8)));

    let missing = vault.condition_report(ConditionId::new(), today(), "UTC");
    assert_eq!(missing.unwrap_err().code(), "not_found");
}

#[test]
fn deleting_a_condition_strips_it_from_what_named_it_and_removes_its_trackers_on_request() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let doomed = vault
        .apply_condition_template(TemplateKey::Hypothyroidism, &choosing(&["Fatigue", "Brain fog"]))
        .unwrap();
    let kept =
        vault.apply_condition_template(TemplateKey::Type2Diabetes, &choosing(&["Thirst"])).unwrap();
    assert_eq!(doomed.plan.tracker_ids.len(), 2);

    let mut pills = medication("Levothyroxine");
    pills.condition_ids = vec![doomed.id, kept.id];
    vault.save_medication(&pills).unwrap();
    let file = uploaded(&vault, b"a visit note", "visit.pdf");
    let note = vault.add_health_document("Visit", DocKind::VisitNote, None, &[file]).unwrap();
    let mut tagged = note.clone();
    tagged.condition_ids = vec![doomed.id];
    vault.save_health_document(&tagged).unwrap();

    vault.delete_condition(doomed.id, true).unwrap();
    assert_eq!(vault.get_condition(doomed.id).unwrap_err().code(), "not_found");
    assert_eq!(vault.get_medication(pills.id).unwrap().condition_ids, [kept.id]);
    assert!(vault.get_health_document(note.id).unwrap().condition_ids.is_empty());
    for tracker in &doomed.plan.tracker_ids {
        assert_eq!(vault.tracker(&Access::everything(), *tracker).unwrap_err().code(), "not_found");
    }
    for tracker in &kept.plan.tracker_ids {
        vault.tracker(&Access::everything(), *tracker).unwrap();
    }

    // Without the flag the trackers stay: their readings are a history.
    vault.delete_condition(kept.id, false).unwrap();
    assert!(vault.get_medication(pills.id).unwrap().condition_ids.is_empty());
    for tracker in &kept.plan.tracker_ids {
        vault.tracker(&Access::everything(), *tracker).unwrap();
    }
}

// ---- labs ------------------------------------------------------------------

#[test]
fn results_are_grouped_by_test_and_found_by_code_or_name() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let day = |m: i8, d: i8| Date::constant(2026, m, d);
    for result in [
        lab("4548-4", "A1c", 7.4, day(3, 1), "%"),
        lab("", "Ferritin", 30.0, day(5, 20), "ng/mL"),
        lab("4548-4", "Hemoglobin A1c", 6.8, day(5, 1), "%"),
        lab("3016-3", "TSH", 2.1, day(5, 10), "mIU/L"),
        lab("", " ferritin ", 41.0, day(6, 2), "ng/mL"),
    ] {
        vault.save_lab(&result).unwrap();
    }

    let trends = vault.lab_trends().unwrap();
    let keys: Vec<&str> = trends.iter().map(|t| t.key.as_str()).collect();
    assert_eq!(keys, ["name:ferritin", "3016-3", "4548-4"]);
    let values: Vec<Option<f64>> = trends[2].results.iter().map(|r| r.value).collect();
    assert_eq!(values, [Some(7.4), Some(6.8)], "oldest first");
    assert_eq!(trends[2].name, "Hemoglobin A1c", "the latest result's name");

    assert_eq!(vault.list_labs(None).unwrap().len(), 5);
    assert_eq!(vault.list_labs(Some("4548-4")).unwrap().len(), 2);
    assert_eq!(vault.list_labs(Some("name:FERRITIN")).unwrap().len(), 2);
    assert!(vault.list_labs(Some("nothing")).unwrap().is_empty());
}

// ---- documents -------------------------------------------------------------

#[test]
fn a_document_holds_only_files_the_vault_has_and_at_most_twenty() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let bytes = b"%PDF-1.4 a lab report";
    let file = uploaded(&vault, bytes, "report.pdf");

    let doc =
        vault.add_health_document("  Quarterly labs ", DocKind::LabReport, None, &[file]).unwrap();
    assert_eq!(doc.title, "Quarterly labs");
    assert_eq!(doc.files[0].size, bytes.len() as u64, "the size is the catalog's own");
    assert_eq!(doc.files[0].name, "report.pdf");
    assert_eq!(doc.extraction, ExtractionState::None);
    assert_eq!(vault.health_document_file(doc.id, file).unwrap(), bytes);

    let ghost = FileId::new();
    let refused = vault.add_health_document("Ghost", DocKind::Other, None, &[ghost]);
    assert_eq!(refused.unwrap_err().code(), "invalid");
    let crowded = vault.add_health_document("Crowd", DocKind::Other, None, &[file; 21]);
    assert_eq!(crowded.unwrap_err().code(), "invalid");
    let blank = vault.add_health_document("   ", DocKind::Other, None, &[file]);
    assert_eq!(blank.unwrap_err().code(), "invalid");

    // A file the catalog holds but this document does not list is not its to hand out.
    let other = uploaded(&vault, b"another document's page", "other.pdf");
    let stranger = vault.health_document_file(doc.id, other);
    assert_eq!(stranger.unwrap_err().code(), "invalid");
}

#[test]
fn accepting_a_documents_results_moves_them_out_of_its_pending_list() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let day = Date::constant(2026, 10, 12);
    let file = uploaded(&vault, b"%PDF-1.4 labs", "labs.pdf");
    let doc = vault.add_health_document("Labs", DocKind::LabReport, Some(day), &[file]).unwrap();

    let found = vec![
        lab("4548-4", "Hemoglobin A1c", 6.1, day, "%"),
        lab("3016-3", "TSH", 2.4, day, "mIU/L"),
    ];
    let text = Some("HbA1c 6.1 %".to_string());
    let doc =
        vault.set_document_extraction(doc.id, ExtractionState::Proposed, text, found, "").unwrap();
    assert_eq!(doc.extraction, ExtractionState::Proposed);
    assert_eq!(doc.text, "HbA1c 6.1 %");
    assert_eq!(doc.pending_labs.len(), 2);
    assert!(doc.pending_labs.iter().all(|l| l.document_id == Some(doc.id)));
    assert!(vault.list_labs(None).unwrap().is_empty(), "nothing is a result until accepted");

    // The person corrects one beside the page, and accepts it alone.
    let mut reviewed = doc.pending_labs[0].clone();
    reviewed.value = Some(6.2);
    let saved = vault.accept_document_labs(doc.id, &[reviewed]).unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].value, Some(6.2));
    assert_eq!(saved[0].document_id, Some(doc.id));
    assert_eq!(saved[0].origin, LabOrigin::Extracted);
    assert_eq!(vault.list_labs(None).unwrap().len(), 1);

    let doc = vault.get_health_document(doc.id).unwrap();
    assert_eq!(doc.pending_labs.len(), 1);
    assert_eq!(doc.extraction, ExtractionState::Proposed, "one is still waiting");

    // The rest, and the document is done.
    let rest = doc.pending_labs.clone();
    vault.accept_document_labs(doc.id, &rest).unwrap();
    let doc = vault.get_health_document(doc.id).unwrap();
    assert!(doc.pending_labs.is_empty());
    assert_eq!(doc.extraction, ExtractionState::Done);
    assert_eq!(vault.list_labs(None).unwrap().len(), 2);

    // The same result accepted again is that result, not a second one.
    vault.accept_document_labs(doc.id, &saved).unwrap();
    assert_eq!(vault.list_labs(None).unwrap().len(), 2);
}

#[test]
fn saving_a_document_keeps_what_extraction_found_and_what_the_person_reviewed() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let file = uploaded(&vault, b"%PDF-1.4 labs", "labs.pdf");
    let doc = vault.add_health_document("Labs", DocKind::LabReport, None, &[file]).unwrap();
    let day = Date::constant(2026, 10, 12);
    let doc = vault
        .set_document_extraction(
            doc.id,
            ExtractionState::Proposed,
            Some("the text".into()),
            vec![lab("3016-3", "TSH", 2.4, day, "mIU/L")],
            "",
        )
        .unwrap();

    let mut edited = doc.clone();
    edited.title = "October labs".into();
    edited.provider = "Quest".into();
    edited.pending_labs[0].value = Some(2.5);
    // Things a person does not edit, sent back wrong on purpose.
    edited.text = "tampered".into();
    edited.files.clear();
    edited.extraction = ExtractionState::Done;
    let saved = vault.save_health_document(&edited).unwrap();

    assert_eq!((saved.title.as_str(), saved.provider.as_str()), ("October labs", "Quest"));
    assert_eq!(saved.pending_labs[0].value, Some(2.5));
    assert_eq!(saved.text, "the text");
    assert_eq!(saved.files, doc.files);
    assert_eq!(saved.extraction, ExtractionState::Proposed);
}

#[test]
fn deleting_a_document_detaches_or_removes_the_results_accepted_from_it() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let day = Date::constant(2026, 10, 12);
    let accepted_from = |title: &str| {
        let file = uploaded(&vault, title.as_bytes(), "page.pdf");
        let doc = vault.add_health_document(title, DocKind::LabReport, None, &[file]).unwrap();
        let mut result = lab("3016-3", "TSH", 2.4, day, "mIU/L");
        result.document_id = Some(doc.id);
        vault.accept_document_labs(doc.id, &[result]).unwrap();
        doc
    };
    let keeps = accepted_from("keep the results");
    let drops = accepted_from("drop the results");
    assert_eq!(vault.list_labs(None).unwrap().len(), 2);

    vault.delete_health_document(drops.id, true).unwrap();
    assert_eq!(vault.get_health_document(drops.id).unwrap_err().code(), "not_found");
    let left = vault.list_labs(None).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].document_id, Some(keeps.id));

    vault.delete_health_document(keeps.id, false).unwrap();
    let left = vault.list_labs(None).unwrap();
    assert_eq!(left.len(), 1, "the result stays");
    assert_eq!(left[0].document_id, None, "and no longer points at a document that is gone");
}

// ---- foods and meals -------------------------------------------------------

#[test]
fn a_meal_moves_each_foods_last_use_and_count_once() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let apple = vault.save_food(&food("Apple")).unwrap();
    let oats = vault.save_food(&food("Oats")).unwrap();
    let nuts = vault.save_food(&food("Almonds")).unwrap();
    assert_eq!((apple.use_count, apple.last_used), (0, None));
    let used = |food: &Food| {
        let stored = vault.list_foods("").unwrap().into_iter().find(|f| f.id == food.id).unwrap();
        (stored.use_count, stored.last_used)
    };
    let day = Date::constant(2026, 11, 10);

    let at_noon = meal(at(day, 12, 0), vec![eaten(&apple, 52.0), eaten(&oats, 380.0)]);
    let lunch = vault.save_meal(&at_noon).unwrap();
    assert_eq!(used(&apple), (1, Some(at(day, 12, 0))));
    assert_eq!(used(&oats), (1, Some(at(day, 12, 0))));

    // An earlier meal counts, but the last use stays the later one.
    vault.save_meal(&meal(at(day, 7, 0), vec![eaten(&apple, 52.0)])).unwrap();
    assert_eq!(used(&apple), (2, Some(at(day, 12, 0))));

    // Fixing a typo in lunch is not eating it again.
    let mut typo = lunch.clone();
    typo.note = "big one".into();
    vault.save_meal(&typo).unwrap();
    assert_eq!((used(&apple).0, used(&oats).0), (2, 1));

    // Adding a food to it is eating that food, and only that one.
    let mut more = typo.clone();
    more.items.push(eaten(&nuts, 600.0));
    vault.save_meal(&more).unwrap();
    assert_eq!((used(&apple).0, used(&oats).0, used(&nuts).0), (2, 1, 1));

    // Searching is case-folded; editing a food keeps how it has been used.
    let found = vault.list_foods("APP").unwrap();
    assert_eq!(found.len(), 1);
    let mut renamed = found[0].clone();
    renamed.name = "Green apple".into();
    renamed.use_count = 0;
    renamed.last_used = None;
    let renamed = vault.save_food(&renamed).unwrap();
    assert_eq!((renamed.use_count, renamed.last_used), (2, Some(at(day, 12, 0))));
}

#[test]
fn a_days_nutrition_is_what_was_logged_in_it() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let apple = vault.save_food(&food("Apple")).unwrap();
    let day = Date::constant(2026, 11, 10);
    let lunch = meal(at(day, 12, 0), vec![eaten(&apple, 52.0), eaten(&apple, 100.0)]);
    vault.save_meal(&lunch).unwrap();

    let days = vault.health_nutrition(day, day, "UTC").unwrap();
    assert_eq!(days.len(), 1, "{days:?}");
    assert_eq!(days[0].date, day);
    assert_eq!(days[0].meals, 1);
    assert_eq!(days[0].logged.kcal, 152.0);

    let listed = vault.list_meals(at(day, 0, 0), at(day, 23, 59)).unwrap();
    assert_eq!(listed.len(), 1);
}

#[test]
fn a_meal_without_glucose_beside_it_answers_with_nothing_to_say() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let lunch = vault.save_meal(&meal(at(Date::constant(2026, 11, 10), 12, 0), vec![])).unwrap();
    let response = vault.meal_response(lunch.id).unwrap();
    assert_eq!(response.meal_id, lunch.id);
    assert!(response.baseline.is_none() && response.peak.is_none());
    assert!(response.points.is_empty());
}

// ---- what is checked -------------------------------------------------------

#[test]
fn what_is_saved_is_checked_and_tidied() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let refused = |m: Medication| vault.save_medication(&m).unwrap_err().code();

    assert_eq!(refused(medication("   ")), "invalid", "a medication needs a name");
    assert_eq!(refused(medication(&"x".repeat(201))), "invalid", "and not a long one");
    let mut none = medication("Aspirin");
    none.dose = 0.0;
    assert_eq!(refused(none), "invalid", "a dose is above zero");
    let mut nan = medication("Aspirin");
    nan.dose = f64::NAN;
    assert_eq!(refused(nan), "invalid", "and a number");
    let mut crowded = medication("Aspirin");
    crowded.schedule =
        MedSchedule::Daily { times: (0..13).map(|h| Time::constant(h, 0, 0, 0)).collect() };
    assert_eq!(refused(crowded), "invalid", "thirteen times a day is too many");
    let mut orphan = medication("Aspirin");
    orphan.condition_ids = vec![ConditionId::new()];
    assert_eq!(refused(orphan), "invalid", "a condition that is not there");

    let mut twelve = medication("Vitamin C");
    twelve.schedule =
        MedSchedule::Daily { times: (0..12).map(|h| Time::constant(h, 0, 0, 0)).collect() };
    vault.save_medication(&twelve).unwrap();

    let mut calcium = medication("  Calcium ");
    calcium.tags = vec![" Calcium ".into(), "IRON".into()];
    let saved = vault.save_medication(&calcium).unwrap();
    assert_eq!(saved.name, "Calcium");
    assert_eq!(saved.tags, ["calcium", "iron"]);

    let mut sour = food("Lemon");
    sour.per_100g.carbs_g = -1.0;
    assert_eq!(vault.save_food(&sour).unwrap_err().code(), "invalid", "a nutrient is not negative");
    let mut photo = meal(at(Date::constant(2026, 11, 10), 12, 0), vec![]);
    photo.photo = Some(FileId::new());
    assert_eq!(vault.save_meal(&photo).unwrap_err().code(), "invalid", "a photo the vault lacks");
    let mut broken = lab("3016-3", "TSH", f64::INFINITY, Date::constant(2026, 1, 1), "");
    assert_eq!(vault.save_lab(&broken).unwrap_err().code(), "invalid");
    broken.value = Some(2.0);
    broken.document_id = Some(jatayu_core::HealthDocumentId::new());
    assert_eq!(vault.save_lab(&broken).unwrap_err().code(), "invalid", "a document not there");
}

#[test]
fn an_allergy_is_kept_edited_and_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let now = Timestamp::now();
    let penicillin = Allergy {
        id: AllergyId::new(),
        substance: " Penicillin ".into(),
        kind: AllergyKind::Drug,
        reaction: "hives".into(),
        severity: Severity::Moderate,
        noted: None,
        notes: String::new(),
        created_at: now,
        updated_at: now,
    };
    let saved = vault.save_allergy(&penicillin).unwrap();
    assert_eq!(saved.substance, "Penicillin");
    let stored = vault.list_allergies().unwrap().remove(0);

    // An edit keeps when it was first written down.
    let mut worse = saved.clone();
    worse.severity = Severity::Severe;
    let again = vault.save_allergy(&worse).unwrap();
    assert_eq!(again.created_at, stored.created_at);
    assert_eq!(vault.list_allergies().unwrap().len(), 1);

    let mut blank = saved.clone();
    blank.substance = "  ".into();
    assert_eq!(vault.save_allergy(&blank).unwrap_err().code(), "invalid");

    vault.delete_allergy(saved.id).unwrap();
    assert!(vault.list_allergies().unwrap().is_empty());
}

// ---- a visit ---------------------------------------------------------------

#[test]
fn a_visit_is_summed_up_from_what_fell_inside_it() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let day = |m: i8, d: i8| Date::constant(2026, m, d);
    let change = |on: Date, dose: f64, strength: &str| DoseChange {
        on,
        dose,
        strength: strength.into(),
        note: String::new(),
    };

    let mut thyroid = medication("Levothyroxine");
    thyroid.dose = 75.0;
    thyroid.history = vec![change(day(9, 1), 50.0, "50 mcg"), change(day(10, 5), 75.0, "75 mcg")];
    let mut old = medication("Amoxicillin");
    old.status = MedStatus::Stopped;
    old.history = vec![change(day(10, 20), 500.0, "500 mg")];
    vault.save_medication(&thyroid).unwrap();
    vault.save_medication(&old).unwrap();
    vault.save_lab(&lab("3016-3", "TSH", 2.0, day(9, 15), "mIU/L")).unwrap();
    vault.save_lab(&lab("3016-3", "TSH", 1.5, day(10, 10), "mIU/L")).unwrap();
    let now = Timestamp::now();
    vault
        .save_allergy(&Allergy {
            id: AllergyId::new(),
            substance: "Penicillin".into(),
            kind: AllergyKind::Drug,
            reaction: String::new(),
            severity: Severity::Mild,
            noted: None,
            notes: String::new(),
            created_at: now,
            updated_at: now,
        })
        .unwrap();

    let facts = vault.visit_facts(None, day(10, 1), day(10, 31), "UTC").unwrap();
    assert_eq!((facts.since, facts.until), (day(10, 1), day(10, 31)));
    let active: Vec<&str> = facts.medications.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(active, ["Levothyroxine"], "only what is being taken");
    let changes: Vec<(&str, Date)> =
        facts.medication_changes.iter().map(|(name, c)| (name.as_str(), c.on)).collect();
    assert_eq!(changes, [("Levothyroxine", day(10, 5)), ("Amoxicillin", day(10, 20))]);
    assert_eq!(facts.labs.len(), 1);
    assert_eq!(facts.labs[0].collected, day(10, 10));
    assert_eq!(facts.allergies.len(), 1);
    assert!(facts.conditions.is_empty());
    assert!(facts.glucose.is_none(), "no readings, no glucose report");
    assert_eq!(facts.weight_change_kg, None);
    assert_eq!(facts.mean_sleep_min, None);
    assert_eq!(facts.mean_steps, None);

    let backwards = vault.visit_facts(None, day(10, 31), day(10, 1), "UTC");
    assert_eq!(backwards.unwrap_err().code(), "invalid");
}

// ---- the files catalog -------------------------------------------------------

#[test]
fn a_documents_pages_are_used_in_it_and_go_to_the_trash_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let page = uploaded(&vault, b"%PDF-1.4 page one", "page-1.pdf");
    let shared = uploaded(&vault, b"%PDF-1.4 a page two documents share", "shared.pdf");
    let report =
        vault.add_health_document("Labs", DocKind::LabReport, None, &[page, shared, page]).unwrap();
    assert_eq!(report.files.len(), 2, "a page named twice is one page");
    let other = vault.add_health_document("Copy", DocKind::Other, None, &[shared]).unwrap();

    // The Files app says which document each page belongs to.
    let uses = vault.file_uses(page).unwrap();
    assert_eq!(uses.len(), 1);
    assert_eq!(uses[0].owner.kind, RefKind::HealthDocument);
    assert_eq!(uses[0].title, "Labs");
    assert_eq!(vault.file_uses(shared).unwrap().len(), 2);

    // Deleted, a document's own pages go to the trash; one another
    // document still holds stays.
    vault.delete_health_document(report.id, false).unwrap();
    assert!(vault.file(page).unwrap().status.is_trashed(), "its own page is in the trash");
    assert_eq!(vault.file(shared).unwrap().status, FileStatus::Present, "a shared one is not");
    assert!(vault.file_uses(page).unwrap().is_empty());

    vault.delete_health_document(other.id, false).unwrap();
    assert!(vault.file(shared).unwrap().status.is_trashed(), "and goes once nothing holds it");

    // A file in the trash is not one a new document can be made of.
    let refused = vault.add_health_document("Again", DocKind::Other, None, &[page]);
    assert_eq!(refused.unwrap_err().code(), "invalid");
}

#[test]
fn a_meals_photo_is_used_in_it_and_a_replaced_one_goes_to_the_trash() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let first = uploaded(&vault, b"a plate of rice", "plate.jpg");
    let second = uploaded(&vault, b"a better plate of rice", "plate-2.jpg");
    let mut lunch = meal(at(Date::constant(2026, 11, 10), 12, 0), vec![]);
    lunch.photo = Some(first);
    let lunch = vault.save_meal(&lunch).unwrap();
    let uses = vault.file_uses(first).unwrap();
    assert_eq!(uses.len(), 1);
    assert_eq!(uses[0].owner.kind, RefKind::Meal);

    let mut retaken = lunch.clone();
    retaken.photo = Some(second);
    vault.save_meal(&retaken).unwrap();
    assert!(vault.file(first).unwrap().status.is_trashed(), "the photo it replaced");
    assert_eq!(vault.file(second).unwrap().status, FileStatus::Present);

    // A plain file somebody wrote out of the vault is theirs, and stays.
    vault.set_file_encrypted(second, false).unwrap();
    vault.delete_meal(lunch.id).unwrap();
    assert_eq!(vault.file(second).unwrap().status, FileStatus::Present);
    assert!(vault.file_uses(second).unwrap().is_empty());
}

#[test]
fn rebuilding_the_references_finds_health_documents_and_meals() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let page = uploaded(&vault, b"%PDF-1.4 page", "page.pdf");
    let plate = uploaded(&vault, b"a plate", "plate.jpg");
    vault.add_health_document("Labs", DocKind::LabReport, None, &[page]).unwrap();
    let mut dinner = meal(at(Date::constant(2026, 11, 10), 19, 0), vec![]);
    dinner.photo = Some(plate);
    vault.save_meal(&dinner).unwrap();

    assert_eq!(vault.rebuild_file_refs().unwrap(), 2);
    assert_eq!(vault.file_uses(page).unwrap()[0].owner.kind, RefKind::HealthDocument);
    assert_eq!(vault.file_uses(plate).unwrap()[0].owner.kind, RefKind::Meal);
}

/// Only Health's own files can be a page or a photo: otherwise a connection
/// allowed Health and not Files could make a document of any file somebody
/// keeps and have the model read it back.
#[test]
fn a_file_health_did_not_add_is_neither_a_page_nor_a_photo() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let theirs = vault
        .import_bytes(b"somebody's diary", "diary.txt", &ImportOptions::new(FileOrigin::Files))
        .unwrap()
        .id;
    let refused = vault.add_health_document("Diary", DocKind::Other, None, &[theirs]);
    assert_eq!(refused.unwrap_err().code(), "invalid");
    let mut lunch = meal(at(Date::constant(2026, 11, 10), 12, 0), vec![]);
    lunch.photo = Some(theirs);
    assert_eq!(vault.save_meal(&lunch).unwrap_err().code(), "invalid");
    assert_eq!(vault.health_file_bytes(theirs).unwrap_err().code(), "invalid");

    // A meal keeps a photo it already has even once that is in the trash:
    // fixing its name is no reason to refuse it.
    let plate = uploaded(&vault, b"a plate", "plate.jpg");
    lunch.photo = Some(plate);
    let saved = vault.save_meal(&lunch).unwrap();
    vault.trash_files(&[plate]).unwrap();
    let mut renamed = saved.clone();
    renamed.name = "Rice bowl".into();
    assert_eq!(vault.save_meal(&renamed).unwrap().name, "Rice bowl");
}

// ---- body check-ins ----------------------------------------------------------

#[test]
fn body_checkins_save_list_by_range_and_clamp_their_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let photo = uploaded(&vault, b"a front photo", "front.jpg");
    let day1 = at(Date::constant(2026, 11, 10), 9, 0);
    let day2 = at(Date::constant(2026, 11, 20), 9, 0);
    let mut first = checkin(day1, vec![CheckinPhoto { file: photo, view: PhotoView::Front }]);
    first.sizes.insert(SizeGroup::Chest, 3.0);
    first.sizes.insert(SizeGroup::Waist, f64::NAN);
    first.body_fat_pct = Some(99.0);
    let first = vault.save_body_checkin(&first).unwrap();
    assert_eq!(first.sizes.get(&SizeGroup::Chest), Some(&1.0));
    assert!(!first.sizes.contains_key(&SizeGroup::Waist));
    assert_eq!(first.body_fat_pct, Some(70.0));
    let second = vault.save_body_checkin(&checkin(day2, Vec::new())).unwrap();

    assert_eq!(vault.list_body_checkins(None, None).unwrap(), vec![first.clone(), second.clone()]);
    assert_eq!(
        vault.list_body_checkins(Some(day1), Some(day2)).unwrap(),
        vec![first.clone()],
        "from <= at < to"
    );
    assert_eq!(vault.list_body_checkins(Some(day2), None).unwrap(), vec![second]);
}

#[test]
fn a_body_checkin_photo_dropped_on_resave_or_delete_is_released() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let first = uploaded(&vault, b"first photo", "first.jpg");
    let second = uploaded(&vault, b"second photo", "second.jpg");
    let mut saved = vault
        .save_body_checkin(&checkin(
            at(Date::constant(2026, 11, 10), 9, 0),
            vec![
                CheckinPhoto { file: first, view: PhotoView::Front },
                CheckinPhoto { file: second, view: PhotoView::Side },
            ],
        ))
        .unwrap();
    assert_eq!(vault.file_uses(first).unwrap()[0].owner.kind, RefKind::BodyCheckin);

    saved.photos.truncate(1);
    saved.photos[0].file = second;
    let saved = vault.save_body_checkin(&saved).unwrap();
    assert!(vault.file(first).unwrap().status.is_trashed(), "the photo it dropped");
    assert_eq!(vault.file(second).unwrap().status, FileStatus::Present);
    assert!(vault.file_uses(first).unwrap().is_empty());

    // Deleting keeps the check-in in Recently deleted and holds its photo
    // while it can come back; putting it back keeps the photo.
    vault.delete_body_checkin(saved.id).unwrap();
    assert_eq!(vault.file(second).unwrap().status, FileStatus::Present, "held while restorable");
    let entry = vault.trashed().unwrap().remove(0);
    assert_eq!(entry.kind, TrashKind::BodyCheckin);
    vault.restore_trashed(entry.id).unwrap();
    assert_eq!(vault.file(second).unwrap().status, FileStatus::Present);
    assert_eq!(vault.file_uses(second).unwrap()[0].owner.kind, RefKind::BodyCheckin);

    // Once its Recently deleted entry goes for good, the photo goes too.
    vault.delete_body_checkin(saved.id).unwrap();
    let entry = vault.trashed().unwrap().remove(0);
    vault.delete_trashed(entry.id).unwrap();
    assert!(vault.file(second).unwrap().status.is_trashed(), "released with the entry");
    assert!(vault.file_uses(second).unwrap().is_empty());
}

#[test]
fn a_file_health_did_not_add_is_refused_as_a_checkin_photo() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let theirs = vault
        .import_bytes(b"somebody's diary", "diary.txt", &ImportOptions::new(FileOrigin::Files))
        .unwrap()
        .id;
    let mut c = checkin(
        at(Date::constant(2026, 11, 10), 9, 0),
        vec![CheckinPhoto { file: theirs, view: PhotoView::Front }],
    );
    assert_eq!(vault.save_body_checkin(&c).unwrap_err().code(), "invalid");
    // A duplicate file is refused too.
    let mine = uploaded(&vault, b"a photo", "front.jpg");
    c.photos = vec![
        CheckinPhoto { file: mine, view: PhotoView::Front },
        CheckinPhoto { file: mine, view: PhotoView::Side },
    ];
    assert_eq!(vault.save_body_checkin(&c).unwrap_err().code(), "invalid");
}

// ---- mind --------------------------------------------------------------------

fn mind_entry(kind: EntryKind, at: Timestamp) -> HealthEntry {
    HealthEntry {
        id: HealthEntryId::new(),
        at,
        offset_min: 0,
        kind,
        note: String::new(),
        created_at: at,
        updated_at: at,
    }
}

#[test]
fn a_health_entry_is_checked_and_a_checkins_score_is_recomputed() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let now = Timestamp::now();

    let mut mood = mind_entry(
        EntryKind::Mood { valence: 4, feelings: vec![], about: vec![], momentary: false },
        now,
    );
    assert_eq!(vault.save_health_entry(&mood).unwrap_err().code(), "invalid");
    mood.kind = EntryKind::Mood {
        valence: -2,
        feelings: vec!["Drained".into(), "drained".into()],
        about: vec!["Work".into()],
        momentary: true,
    };
    let saved = vault.save_health_entry(&mood).unwrap();
    match &saved.kind {
        EntryKind::Mood { feelings, about, .. } => {
            assert_eq!(feelings, &vec!["drained".to_string()]);
            assert_eq!(about, &vec!["work".to_string()]);
        }
        other => panic!("wrong kind: {other:?}"),
    }

    let bad_pain = mind_entry(
        EntryKind::Pain {
            region: BodyRegion::Knee,
            side: Side::Left,
            intensity: 11,
            quality: String::new(),
        },
        now,
    );
    assert_eq!(vault.save_health_entry(&bad_pain).unwrap_err().code(), "invalid");

    let too_few = mind_entry(
        EntryKind::Checkin {
            instrument: Instrument::Gad7,
            answers: vec![0; 9],
            score: 0,
            needs_support: false,
        },
        now,
    );
    assert_eq!(vault.save_health_entry(&too_few).unwrap_err().code(), "invalid");

    let mut checkin = mind_entry(
        EntryKind::Checkin {
            instrument: Instrument::Phq9,
            answers: vec![1, 0, 0, 0, 0, 0, 0, 0, 1],
            score: 0,
            needs_support: false,
        },
        now,
    );
    checkin.note = "a hard week".into();
    let saved = vault.save_health_entry(&checkin).unwrap();
    assert!(saved.needs_support());
    match &saved.kind {
        EntryKind::Checkin { score, needs_support, .. } => {
            assert_eq!(*score, 2, "the score is recomputed");
            assert!(*needs_support, "the ninth answer flags support");
        }
        other => panic!("wrong kind: {other:?}"),
    }

    assert_eq!(vault.list_health_entries(Timestamp::MIN, Timestamp::MAX).unwrap().len(), 2);
}

#[test]
fn meditation_is_a_mindful_minutes_interval_and_the_summary_adds_it_up() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let now = Timestamp::now();
    let today = jiff::Zoned::now().date();
    let sessions = [days_ago(2), days_ago(1), today];
    for (i, date) in sessions.iter().enumerate() {
        vault.log_meditation(at(*date, 10 + i as i8, 0), 15.0).unwrap();
    }
    let points =
        vault.health_samples(Metric::MindfulMinutes, at(today, 11, 30), at(today, 13, 0)).unwrap();
    assert_eq!(points.len(), 1);
    assert_eq!(points[0].value, 15.0);
    assert_eq!(points[0].source, "Jatayu");
    assert_eq!(
        points[0].end.as_second() - points[0].start.as_second(),
        900,
        "a session is an interval of its minutes"
    );

    let mut settings = vault.health_settings().unwrap();
    settings.mind = MindSettings { checkins: true };
    vault.save_health_settings(&settings).unwrap();
    let summary = vault.mind_summary(days_ago(29), today).unwrap();
    assert_eq!(summary.sessions, 3);
    assert_eq!(summary.streak, 3, "three days ending today");
    assert!(summary.mindful_by_day.iter().any(|d| d.date == today && d.minutes >= 15.0));
    assert_eq!(summary.due, vec![Instrument::Phq9, Instrument::Gad7]);

    vault
        .save_health_entry(&mind_entry(
            EntryKind::Checkin {
                instrument: Instrument::Phq9,
                answers: vec![0; 9],
                score: 0,
                needs_support: false,
            },
            now,
        ))
        .unwrap();
    let summary = vault.mind_summary(days_ago(29), today).unwrap();
    assert_eq!(summary.due, vec![Instrument::Gad7]);
    let latest = summary.latest_checkins.iter().find(|c| c.instrument == Instrument::Phq9).unwrap();
    assert_eq!(latest.band, "minimal");
    assert!(!latest.needs_support);

    settings.mind = MindSettings { checkins: false };
    vault.save_health_settings(&settings).unwrap();
    assert!(vault.mind_summary(days_ago(29), today).unwrap().due.is_empty());
}

// ---- dose steps and the dose in force ---------------------------------------

#[test]
fn dose_on_reads_history_and_planned_steps_by_their_date() {
    let mut med = medication("Levothyroxine");
    med.dose = 50.0;
    med.strength = "50 mcg".into();
    med.history = vec![DoseChange {
        on: Date::constant(2026, 1, 10),
        dose: 75.0,
        strength: "75 mcg".into(),
        note: String::new(),
    }];
    med.dose_steps = vec![
        DoseChange {
            on: Date::constant(2026, 1, 20),
            dose: 100.0,
            strength: "100 mcg".into(),
            note: String::new(),
        },
        DoseChange {
            on: Date::constant(2026, 2, 1),
            dose: 50.0,
            strength: "50 mcg".into(),
            note: String::new(),
        },
    ];
    let dose_on = jatayu_core::health::schedule::dose_on;
    assert_eq!(dose_on(&med, Date::constant(2026, 1, 9)), (50.0, "50 mcg".to_string()));
    assert_eq!(dose_on(&med, Date::constant(2026, 1, 10)), (75.0, "75 mcg".to_string()));
    assert_eq!(dose_on(&med, Date::constant(2026, 1, 19)), (75.0, "75 mcg".to_string()));
    assert_eq!(dose_on(&med, Date::constant(2026, 1, 20)), (100.0, "100 mcg".to_string()));
    assert_eq!(dose_on(&med, Date::constant(2026, 2, 1)), (50.0, "50 mcg".to_string()));
}

#[test]
fn dose_steps_are_checked_and_kept_in_date_order() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());

    let mut zero = medication("Zero");
    zero.dose_steps = vec![DoseChange {
        on: Date::constant(2026, 3, 1),
        dose: 0.0,
        strength: String::new(),
        note: String::new(),
    }];
    assert_eq!(vault.save_medication(&zero).unwrap_err().code(), "invalid");

    let mut negative = medication("Negative");
    negative.dose_steps = vec![DoseChange {
        on: Date::constant(2026, 3, 1),
        dose: -1.0,
        strength: String::new(),
        note: String::new(),
    }];
    assert_eq!(vault.save_medication(&negative).unwrap_err().code(), "invalid");

    let mut duplicate = medication("Duplicate");
    duplicate.dose_steps = vec![
        DoseChange {
            on: Date::constant(2026, 3, 1),
            dose: 1.0,
            strength: String::new(),
            note: String::new(),
        },
        DoseChange {
            on: Date::constant(2026, 3, 1),
            dose: 2.0,
            strength: String::new(),
            note: String::new(),
        },
    ];
    assert_eq!(vault.save_medication(&duplicate).unwrap_err().code(), "invalid");

    let mut too_many = medication("Too many");
    too_many.dose_steps = (0..61)
        .map(|i| DoseChange {
            on: Date::constant(2026, 1, 1).checked_add(Span::new().days(i)).unwrap(),
            dose: 1.0,
            strength: String::new(),
            note: String::new(),
        })
        .collect();
    assert_eq!(vault.save_medication(&too_many).unwrap_err().code(), "invalid");

    let mut unsorted = medication("Sorted");
    unsorted.dose_steps = vec![
        DoseChange {
            on: Date::constant(2026, 3, 4),
            dose: 2.0,
            strength: "10 mg".into(),
            note: String::new(),
        },
        DoseChange {
            on: Date::constant(2026, 3, 2),
            dose: 3.0,
            strength: "15 mg".into(),
            note: String::new(),
        },
    ];
    let saved = vault.save_medication(&unsorted).unwrap();
    let dates: Vec<Date> = saved.dose_steps.iter().map(|step| step.on).collect();
    assert_eq!(dates, [Date::constant(2026, 3, 2), Date::constant(2026, 3, 4)]);
}

#[test]
fn applying_dose_steps_moves_due_steps_into_the_dose_and_history() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let mut med = medication("Prednisone");
    med.dose = 4.0;
    med.strength = "20 mg".into();
    med.dose_steps = vec![
        DoseChange {
            on: Date::constant(2026, 3, 2),
            dose: 3.0,
            strength: "15 mg".into(),
            note: "first taper".into(),
        },
        DoseChange {
            on: Date::constant(2026, 3, 4),
            dose: 2.0,
            strength: "10 mg".into(),
            note: "second taper".into(),
        },
    ];
    vault.save_medication(&med).unwrap();
    let mut other = medication("Statin");
    other.dose = 1.0;
    vault.save_medication(&other).unwrap();

    assert_eq!(vault.apply_dose_steps(Date::constant(2026, 3, 1)).unwrap(), 0);
    assert_eq!(vault.apply_dose_steps(Date::constant(2026, 3, 2)).unwrap(), 1);
    let held = vault.get_medication(med.id).unwrap();
    assert_eq!((held.dose, held.strength.as_str()), (3.0, "15 mg"));
    assert_eq!(held.history.len(), 1);
    assert_eq!(held.history[0].on, Date::constant(2026, 3, 2));
    assert_eq!(held.history[0].note, "first taper");
    assert_eq!(held.dose_steps.len(), 1);
    assert_eq!(vault.apply_dose_steps(Date::constant(2026, 3, 2)).unwrap(), 0);

    assert_eq!(vault.apply_dose_steps(Date::constant(2026, 3, 5)).unwrap(), 1);
    let held = vault.get_medication(med.id).unwrap();
    assert_eq!((held.dose, held.strength.as_str()), (2.0, "10 mg"));
    let history: Vec<Date> = held.history.iter().map(|change| change.on).collect();
    assert_eq!(history, [Date::constant(2026, 3, 2), Date::constant(2026, 3, 4)]);
    assert!(held.dose_steps.is_empty());
    assert_eq!(vault.get_medication(other.id).unwrap().dose, 1.0);
}

#[test]
fn a_logged_dose_with_no_amount_uses_the_dose_in_force_that_day() {
    let dir = tempfile::tempdir().unwrap();
    let vault = vault(dir.path());
    let mut med = medication("Levothyroxine");
    med.dose = 3.0;
    med.strength = "300 mcg".into();
    med.supply = Some(Supply { remaining: 10.0, refill_days: 7, last_refill: None });
    med.history = vec![
        DoseChange {
            on: Date::constant(2026, 1, 10),
            dose: 1.0,
            strength: "100 mcg".into(),
            note: String::new(),
        },
        DoseChange {
            on: Date::constant(2026, 1, 20),
            dose: 2.0,
            strength: "200 mcg".into(),
            note: String::new(),
        },
    ];
    vault.save_medication(&med).unwrap();
    let zone = vault.zone();
    let at = zone.to_timestamp(Date::constant(2026, 1, 15).at(12, 0, 0, 0)).unwrap();
    vault.log_dose(&dose(&med, at, DoseStatus::Taken, None)).unwrap();
    let held = vault.get_medication(med.id).unwrap();
    let left = held.supply.unwrap().remaining;
    assert!((left - 9.0).abs() < 1e-9, "one dose came off, not three: {left}");
}
