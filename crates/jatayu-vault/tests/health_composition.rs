//! Body composition over a real SQLite backend: a body scan's results
//! accepted from a document are filed as readings under "Body scan", the
//! composition prefers a scan to an estimate taken near it, and a reading
//! follows its result through edits and deletes.

mod support;
use support::vault;

use jatayu_core::files::{FileOrigin, ImportOptions};
use jatayu_core::health::{
    BodyCheckin, CheckinSource, DocKind, ExtractionState, FigureSource, HealthDocument, LabFlag,
    LabOrigin, LabResult, ManualReading, Metric, SCAN_SOURCE,
};
use jatayu_core::trash::TrashKind;
use jatayu_core::{BodyCheckinId, FileId, LabResultId, Vault};
use jiff::Span;
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use std::collections::BTreeMap;

fn utc_vault(dir: &std::path::Path) -> Vault {
    let vault = vault(dir);
    let mut settings = vault.agent_settings().unwrap();
    settings.timezone = Some("UTC".into());
    vault.save_agent_settings(&settings).unwrap();
    vault
}

fn at(date: Date, hour: i8) -> Timestamp {
    TimeZone::UTC.to_timestamp(date.at(hour, 0, 0, 0)).unwrap()
}

fn after(date: Date, days: i64) -> Date {
    date.checked_add(Span::new().days(days)).unwrap()
}

fn uploaded(vault: &Vault, bytes: &[u8], name: &str) -> FileId {
    let opts = ImportOptions { encrypted: Some(true), ..ImportOptions::new(FileOrigin::Health) };
    vault.import_bytes(bytes, name, &opts).unwrap().id
}

fn lab(name: &str, value: f64, collected: Date, unit: &str) -> LabResult {
    let now = Timestamp::now();
    LabResult {
        id: LabResultId::new(),
        code: String::new(),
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
        panel: "Body composition".into(),
        document_id: None,
        origin: LabOrigin::Manual,
        note: String::new(),
        created_at: now,
        updated_at: now,
    }
}

fn typed(vault: &Vault, metric: Metric, at: Timestamp, value: f64) {
    vault
        .add_health_reading(&ManualReading {
            metric,
            at,
            value,
            unit: String::new(),
            second: None,
            tz: "UTC".into(),
        })
        .unwrap();
}

fn checkin(at: Timestamp, body_fat_pct: f64) -> BodyCheckin {
    let now = Timestamp::now();
    BodyCheckin {
        id: BodyCheckinId::new(),
        at,
        offset_min: 0,
        source: CheckinSource::Hand,
        photos: Vec::new(),
        body_fat_pct: Some(body_fat_pct),
        body_fat_from: None,
        sizes: BTreeMap::new(),
        summary: String::new(),
        note: String::new(),
        created_at: now,
        updated_at: now,
    }
}

fn scan_document(vault: &Vault, title: &str, day: Date, labs: Vec<LabResult>) -> HealthDocument {
    let file = uploaded(vault, title.as_bytes(), "scan.pdf");
    let doc = vault.add_health_document(title, DocKind::LabReport, Some(day), &[file]).unwrap();
    vault
        .set_document_extraction(doc.id, ExtractionState::Proposed, Some(title.into()), labs, "")
        .unwrap()
}

fn accept_all(vault: &Vault, doc: &HealthDocument) -> Vec<LabResult> {
    let pending = vault.get_health_document(doc.id).unwrap().pending_labs;
    vault.accept_document_labs(doc.id, &pending).unwrap()
}

fn scan_latest(vault: &Vault, metric: Metric, on: Date) -> Option<jatayu_core::health::Latest> {
    vault.health_latest_from(&[metric], on, SCAN_SOURCE).unwrap().into_iter().next()
}

#[test]
fn accepting_scan_results_files_the_whole_body_figures_under_body_scan() {
    let dir = tempfile::tempdir().unwrap();
    let vault = utc_vault(dir.path());
    let day = Date::constant(2026, 6, 10);
    let doc = scan_document(
        &vault,
        "DEXA scan",
        day,
        vec![
            lab("Total Body Fat", 22.5, day, "%"),
            lab("Body Fat Percent", 30.0, day, "%"),
            lab("Visceral Fat", 2.61, day, "lbs"),
            lab("Lean Mass", 140.0, day, "lb"),
            lab("Bone Density", 1.10, day, "g/cm2"),
            lab("Left Arm Lean Mass", 7.5, day, "lb"),
            lab("Android Fat", 30.0, day, "%"),
        ],
    );
    assert!(vault.health_latest(&[Metric::BodyFat], day).unwrap().is_empty());
    accept_all(&vault, &doc);

    let latest = vault
        .health_latest_from(
            &[Metric::BodyFat, Metric::VisceralFat, Metric::LeanBodyMass, Metric::BoneDensity],
            day,
            SCAN_SOURCE,
        )
        .unwrap();
    assert_eq!(latest.len(), 4);
    let value = |metric: Metric| latest.iter().find(|l| l.metric == metric).map(|l| l.value);
    assert_eq!(value(Metric::BodyFat), Some(22.5), "the first result for a metric wins");
    assert!((value(Metric::VisceralFat).unwrap() - 1.183_876_085_7).abs() < 1e-6);
    assert!((value(Metric::LeanBodyMass).unwrap() - 63.502_931_8).abs() < 1e-4);
    assert!((value(Metric::BoneDensity).unwrap() - 1.10).abs() < 1e-9);
    for l in &latest {
        assert_eq!(l.source, SCAN_SOURCE);
        assert_eq!(l.at, at(day, 12));
    }

    // A regional row is not filed as a body figure, nor is a duplicate
    // metric's second result.
    let next = after(day, 1);
    let lean = vault.health_samples(Metric::LeanBodyMass, at(day, 0), at(next, 0)).unwrap();
    assert_eq!(lean.len(), 1);
    assert_eq!(lean[0].source, SCAN_SOURCE);
    assert!((lean[0].value - 63.502_931_8).abs() < 1e-4);
    let fat = vault.health_samples(Metric::BodyFat, at(day, 0), at(next, 0)).unwrap();
    assert_eq!(fat.len(), 1);
    assert_eq!(fat[0].value, 22.5);

    // health_latest_from sees only the scan's source, not a scale's later
    // reading of the same metric.
    typed(&vault, Metric::BodyFat, at(next, 9), 30.0);
    let from_scan = vault
        .health_latest_from(&[Metric::BodyFat], next, SCAN_SOURCE)
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    assert_eq!((from_scan.value, from_scan.source.as_str()), (22.5, SCAN_SOURCE));
    let from_any = vault.health_latest(&[Metric::BodyFat], next).unwrap();
    assert_eq!(from_any[0].value, 30.0);
}

#[test]
fn body_composition_prefers_a_scan_over_a_scale_reading_three_hours_later() {
    let dir = tempfile::tempdir().unwrap();
    let vault = utc_vault(dir.path());
    let day = Date::constant(2026, 6, 10);
    let doc = scan_document(&vault, "DEXA", day, vec![lab("Total Body Fat", 22.5, day, "%")]);
    accept_all(&vault, &doc);

    typed(&vault, Metric::BodyFat, at(day, 15), 30.0);
    let composition = vault.body_composition(day).unwrap();
    let fat = composition.body_fat.expect("body fat");
    assert_eq!((fat.value, fat.source), (22.5, FigureSource::Scan));

    let later = after(day, 3);
    typed(&vault, Metric::BodyFat, at(later, 12), 25.0);
    let composition = vault.body_composition(later).unwrap();
    let fat = composition.body_fat.unwrap();
    assert_eq!((fat.value, fat.source), (25.0, FigureSource::Reading));
}

#[test]
fn body_composition_uses_a_checkin_when_its_body_fat_is_newest() {
    let dir = tempfile::tempdir().unwrap();
    let vault = utc_vault(dir.path());
    let day = Date::constant(2026, 6, 10);
    let doc = scan_document(&vault, "DEXA", day, vec![lab("Total Body Fat", 22.5, day, "%")]);
    accept_all(&vault, &doc);
    typed(&vault, Metric::BodyFat, at(after(day, 3), 12), 25.0);
    let checkin_day = after(day, 5);
    vault.save_body_checkin(&checkin(at(checkin_day, 9), 19.5)).unwrap();

    let composition = vault.body_composition(checkin_day).unwrap();
    let fat = composition.body_fat.unwrap();
    assert_eq!((fat.value, fat.source), (19.5, FigureSource::Checkin));
}

#[test]
fn editing_an_accepted_scan_result_moves_its_reading() {
    let dir = tempfile::tempdir().unwrap();
    let vault = utc_vault(dir.path());
    let day = Date::constant(2026, 6, 10);
    let doc = scan_document(&vault, "DEXA", day, vec![lab("Total Body Fat", 22.5, day, "%")]);
    let accepted = accept_all(&vault, &doc);

    let mut edited = accepted[0].clone();
    edited.value = Some(24.0);
    vault.save_lab(&edited).unwrap();
    assert_eq!(scan_latest(&vault, Metric::BodyFat, day).unwrap().value, 24.0);
    let next = after(day, 1);
    let samples = vault.health_samples(Metric::BodyFat, at(day, 0), at(next, 0)).unwrap();
    assert_eq!(samples.len(), 1, "the old reading went");

    let moved = next;
    edited.collected = moved;
    vault.save_lab(&edited).unwrap();
    assert!(scan_latest(&vault, Metric::BodyFat, day).is_none());
    let latest = scan_latest(&vault, Metric::BodyFat, moved).unwrap();
    assert_eq!((latest.value, latest.at), (24.0, at(moved, 12)));
}

#[test]
fn a_scan_value_corrected_and_corrected_back_is_filed_again() {
    let dir = tempfile::tempdir().unwrap();
    let vault = utc_vault(dir.path());
    let day = Date::constant(2026, 6, 10);
    let doc = scan_document(&vault, "DEXA", day, vec![lab("Total Body Fat", 22.5, day, "%")]);
    let accepted = accept_all(&vault, &doc);

    let mut corrected = accepted[0].clone();
    corrected.value = Some(24.0);
    vault.save_lab(&corrected).unwrap();
    assert_eq!(scan_latest(&vault, Metric::BodyFat, day).unwrap().value, 24.0);

    corrected.value = Some(22.5);
    vault.save_lab(&corrected).unwrap();
    assert_eq!(
        scan_latest(&vault, Metric::BodyFat, day).unwrap().value,
        22.5,
        "no tombstone buried it"
    );
    let next = after(day, 1);
    let samples = vault.health_samples(Metric::BodyFat, at(day, 0), at(next, 0)).unwrap();
    assert_eq!(samples.len(), 1);
}

#[test]
fn deleting_a_scan_result_removes_its_reading_and_restoring_it_brings_it_back() {
    let dir = tempfile::tempdir().unwrap();
    let vault = utc_vault(dir.path());
    let day = Date::constant(2026, 6, 10);
    let doc = scan_document(&vault, "DEXA", day, vec![lab("Bone Density", 1.10, day, "g/cm2")]);
    let accepted = accept_all(&vault, &doc);
    assert!(scan_latest(&vault, Metric::BoneDensity, day).is_some());

    vault.delete_lab(accepted[0].id).unwrap();
    assert!(scan_latest(&vault, Metric::BoneDensity, day).is_none());

    // Restored from Recently deleted, the result brings its reading back.
    let entry = vault
        .trashed()
        .unwrap()
        .into_iter()
        .find(|e| e.kind == TrashKind::Lab)
        .expect("the result is in the trash");
    vault.restore_trashed(entry.id).unwrap();
    let back = scan_latest(&vault, Metric::BoneDensity, day).expect("the reading is back");
    assert!((back.value - 1.10).abs() < 1e-9, "{back:?}");
}

#[test]
fn deleting_a_document_removes_or_keeps_its_scan_readings_with_its_results() {
    let dir = tempfile::tempdir().unwrap();
    let vault = utc_vault(dir.path());
    let day = Date::constant(2026, 6, 10);
    let day2 = after(day, 1);
    let drop = scan_document(&vault, "drop", day, vec![lab("Total Body Fat", 22.5, day, "%")]);
    let keep = scan_document(&vault, "keep", day2, vec![lab("Total Body Fat", 23.5, day2, "%")]);
    accept_all(&vault, &drop);
    accept_all(&vault, &keep);

    vault.delete_health_document(drop.id, true).unwrap();
    assert!(scan_latest(&vault, Metric::BodyFat, day).is_none());
    assert_eq!(vault.list_labs(None).unwrap().len(), 1);

    vault.delete_health_document(keep.id, false).unwrap();
    let labs = vault.list_labs(None).unwrap();
    assert_eq!(labs.len(), 1, "the result stays");
    assert_eq!(labs[0].document_id, None);
    let kept = scan_latest(&vault, Metric::BodyFat, day2).unwrap();
    assert_eq!(kept.value, 23.5);
}

#[test]
fn a_figure_the_report_lists_twice_is_filed_once_and_kept_when_either_copy_goes() {
    let dir = tempfile::tempdir().unwrap();
    let vault = utc_vault(dir.path());
    let day = Date::constant(2026, 6, 10);
    let doc = scan_document(
        &vault,
        "DEXA",
        day,
        vec![lab("Total Body Fat", 22.5, day, "%"), lab("Body Fat Percent", 22.5, day, "%")],
    );
    let accepted = accept_all(&vault, &doc);
    let next = after(day, 1);
    let readings = || vault.health_samples(Metric::BodyFat, at(day, 0), at(next, 0)).unwrap();
    let values = || readings().iter().map(|s| s.value).collect::<Vec<_>>();
    assert_eq!(values(), [22.5], "one reading for the figure");
    let (first, mut copy) = (accepted[0].clone(), accepted[1].clone());
    assert!(first.id < copy.id, "results keep the order they were read in");

    // The copy is not the one filed, so editing it changes nothing.
    copy.value = Some(30.0);
    vault.save_lab(&copy).unwrap();
    assert_eq!(values(), [22.5]);

    // Nor does deleting and restoring it.
    vault.delete_lab(copy.id).unwrap();
    assert_eq!(values(), [22.5], "deleting the copy leaves the first result's reading");
    let entry = vault.trashed().unwrap().into_iter().find(|e| e.kind == TrashKind::Lab).unwrap();
    vault.restore_trashed(entry.id).unwrap();
    assert_eq!(values(), [22.5], "restoring the copy files no second reading");

    // With the first gone, the copy's figure is the one left.
    vault.delete_lab(first.id).unwrap();
    assert_eq!(values(), [30.0]);
    vault.delete_lab(copy.id).unwrap();
    assert!(readings().is_empty());
}

#[test]
fn a_report_with_earlier_scans_files_each_on_its_own_day() {
    let dir = tempfile::tempdir().unwrap();
    let vault = utc_vault(dir.path());
    let earlier = Date::constant(2025, 6, 1);
    let day = Date::constant(2026, 6, 10);
    // The history table comes first, as DEXA reports often print it.
    let doc = scan_document(
        &vault,
        "DEXA",
        day,
        vec![lab("Total Body Fat", 26.1, earlier, "%"), lab("Total Body Fat", 24.6, day, "%")],
    );
    accept_all(&vault, &doc);
    assert_eq!(scan_latest(&vault, Metric::BodyFat, day).unwrap().value, 24.6);
    assert_eq!(scan_latest(&vault, Metric::BodyFat, after(earlier, 1)).unwrap().value, 26.1);
    assert_eq!(vault.body_composition(day).unwrap().last_scan, Some(at(day, 12)));
}

#[test]
fn results_accepted_in_two_goes_still_give_one_reading_a_day() {
    let dir = tempfile::tempdir().unwrap();
    let vault = utc_vault(dir.path());
    let day = Date::constant(2026, 6, 10);
    let doc = scan_document(
        &vault,
        "DEXA",
        day,
        vec![lab("Total Body Fat", 22.5, day, "%"), lab("Body Fat Percent", 30.0, day, "%")],
    );
    let pending = vault.get_health_document(doc.id).unwrap().pending_labs;
    vault.accept_document_labs(doc.id, &pending[..1]).unwrap();
    vault.accept_document_labs(doc.id, &pending[1..]).unwrap();
    let next = after(day, 1);
    let samples = vault.health_samples(Metric::BodyFat, at(day, 0), at(next, 0)).unwrap();
    assert_eq!(samples.iter().map(|s| s.value).collect::<Vec<_>>(), [22.5]);
}

#[test]
fn a_reading_filed_before_the_zone_changed_still_follows_its_result() {
    let dir = tempfile::tempdir().unwrap();
    let vault = utc_vault(dir.path());
    let zone = |name: &str| {
        let mut settings = vault.agent_settings().unwrap();
        settings.timezone = Some(name.into());
        vault.save_agent_settings(&settings).unwrap();
    };
    zone("America/Los_Angeles");
    let day = Date::constant(2026, 6, 10);
    let doc = scan_document(&vault, "DEXA", day, vec![lab("Total Body Fat", 22.5, day, "%")]);
    let accepted = accept_all(&vault, &doc);
    let (from, to) = (at(after(day, -1), 0), at(after(day, 2), 0));
    assert_eq!(vault.health_samples(Metric::BodyFat, from, to).unwrap().len(), 1);

    zone("Asia/Kolkata");
    let mut edited = accepted[0].clone();
    edited.value = Some(23.0);
    vault.save_lab(&edited).unwrap();
    let samples = vault.health_samples(Metric::BodyFat, from, to).unwrap();
    assert_eq!(samples.iter().map(|s| s.value).collect::<Vec<_>>(), [23.0], "moved, not doubled");

    vault.delete_lab(edited.id).unwrap();
    assert!(vault.health_samples(Metric::BodyFat, from, to).unwrap().is_empty());
}

#[test]
fn a_result_kept_after_its_report_is_deleted_still_moves_its_reading() {
    let dir = tempfile::tempdir().unwrap();
    let vault = utc_vault(dir.path());
    let day = Date::constant(2026, 6, 10);
    let doc = scan_document(&vault, "DEXA", day, vec![lab("Total Body Fat", 22.5, day, "%")]);
    accept_all(&vault, &doc);
    vault.delete_health_document(doc.id, false).unwrap();

    let mut kept = vault.list_labs(None).unwrap().remove(0);
    assert_eq!(kept.document_id, None);
    kept.value = Some(23.0);
    vault.save_lab(&kept).unwrap();
    assert_eq!(scan_latest(&vault, Metric::BodyFat, day).unwrap().value, 23.0);
    vault.delete_lab(kept.id).unwrap();
    assert!(scan_latest(&vault, Metric::BodyFat, day).is_none());
}

#[test]
fn a_result_typed_by_hand_files_no_scan_reading() {
    let dir = tempfile::tempdir().unwrap();
    let vault = utc_vault(dir.path());
    let day = Date::constant(2026, 6, 10);
    vault.save_lab(&lab("Total Body Fat", 22.5, day, "%")).unwrap();
    assert!(scan_latest(&vault, Metric::BodyFat, day).is_none());
}
