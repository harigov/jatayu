//! Lab results and their trends.

use super::super::data::{file_scan_samples, remove_scan_samples};
use super::*;
use crate::crypto::SecretKey;
use crate::error::{Error, Result};
use crate::health::composition::scan_reading;
use crate::health::{
    HEALTH_KEY_LABEL, HealthSettings, LabOrigin, LabResult, LabTrend, Metric, RawSample,
    SCAN_SOURCE,
};
use crate::id::LabResultId;
use crate::record::RecordKind;
use crate::store::health::HealthStore;
use crate::trash::Trashed;
use crate::trash::health::TrashedLab;
use crate::vault::Vault;
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use std::collections::{BTreeMap, HashSet};

impl Vault {
    // ---- labs -----------------------------------------------------------

    /// Every result, or only one test's (by LOINC code, or `name:<name>`).
    pub fn list_labs(&self, key: Option<&str>) -> Result<Vec<LabResult>> {
        let wanted = key.map(canonical_key).filter(|k| !k.is_empty());
        self.with_health(|h| {
            let mut labs = h.list_labs()?;
            if let Some(wanted) = &wanted {
                labs.retain(|lab| lab_key(lab) == *wanted);
            }
            Ok(labs)
        })
    }

    pub fn save_lab(&self, lab: &LabResult) -> Result<LabResult> {
        self.writable()?;
        let mut lab = lab.clone();
        clean_lab(&mut lab)?;
        let zone = self.zone();
        let saved = self.write_in(&self.gates.health, |u| {
            let key = u.subkey(HEALTH_KEY_LABEL);
            let health = health_of(u.store.as_ref())?;
            let settings = health.health_settings()?;
            if let Some(document) = lab.document_id
                && existing(health.get_document(document))?.is_none()
            {
                return Err(Error::Invalid(
                    "that document does not exist; it may have been deleted".into(),
                ));
            }
            let now = Timestamp::now();
            let held = existing(health.get_lab(lab.id))?;
            lab.created_at = held.as_ref().map_or(now, |stored| stored.created_at);
            lab.updated_at = now;
            health.put_labs(std::slice::from_ref(&lab))?;
            let touched = scan_days(held.iter().chain([&lab]));
            refile_scan_readings(health, &key, &settings, &zone, &touched)?;
            Ok(lab.clone())
        })?;
        self.wrote(RecordKind::LabResult, saved.id);
        Ok(saved)
    }

    pub fn delete_lab(&self, id: LabResultId) -> Result<()> {
        self.writable()?;
        if let Some(lab) = self.with_health(|h| existing(h.get_lab(id)))? {
            self.keep_deleted(
                id.to_string(),
                lab.name.clone(),
                Some(lab.collected.to_string()),
                Trashed::Lab(TrashedLab { lab }),
            )?;
        }
        let zone = self.zone();
        self.write_in(&self.gates.health, |u| {
            let key = u.subkey(HEALTH_KEY_LABEL);
            let health = health_of(u.store.as_ref())?;
            let settings = health.health_settings()?;
            let held = existing(health.get_lab(id))?;
            health.delete_lab(id)?;
            refile_scan_readings(health, &key, &settings, &zone, &scan_days(held.iter()))
        })?;
        self.wrote(RecordKind::LabResult, id);
        Ok(())
    }

    /// Results grouped by test, most recently measured test first.
    pub fn lab_trends(&self) -> Result<Vec<LabTrend>> {
        Ok(trends(self.with_health(|h| h.list_labs())?))
    }

    /// The result, and, when it was read from a scan report, the body-scan
    /// reading its deletion took away.
    pub(in crate::vault) fn restore_lab(&self, kept: TrashedLab) -> Result<()> {
        self.writable()?;
        let zone = self.zone();
        self.write_in(&self.gates.health, |u| {
            let key = u.subkey(HEALTH_KEY_LABEL);
            let health = health_of(u.store.as_ref())?;
            let settings = health.health_settings()?;
            health.put_labs(std::slice::from_ref(&kept.lab))?;
            refile_scan_readings(health, &key, &settings, &zone, &scan_days([&kept.lab]))
        })?;
        self.wrote(RecordKind::LabResult, kept.lab.id);
        Ok(())
    }
}

// ---- labs ----------------------------------------------------------------

/// When a scan result was taken: `collected_at` when it falls on
/// `collected` in the person's zone, else noon that day, and the zone's
/// offset at that instant. Either way the reading is filed under
/// `collected`, which is how it is found again.
fn scan_instant(lab: &LabResult, zone: &TimeZone) -> (Timestamp, i16) {
    let at = lab.collected_at.filter(|at| at.to_zoned(zone.clone()).date() == lab.collected);
    let at = at.unwrap_or_else(|| {
        zone.to_timestamp(lab.collected.at(12, 0, 0, 0)).unwrap_or(Timestamp::MIN)
    });
    let offset_min = i16::try_from(zone.to_offset(at).seconds() / 60).unwrap_or(0);
    (at, offset_min)
}

/// The (metric, day) of each whole-body figure among `labs`: the readings
/// a change to them can touch.
pub(super) fn scan_days<'a>(
    labs: impl IntoIterator<Item = &'a LabResult>,
) -> HashSet<(Metric, Date)> {
    labs.into_iter()
        .filter_map(|lab| scan_reading(lab).map(|(metric, _)| (metric, lab.collected)))
        .collect()
}

/// Whether a result's whole-body figure is filed as a body-scan reading: it
/// was read out of a report, and stays filed if the report is deleted and
/// the result kept. One typed in by hand is not.
fn files_scan_reading(lab: &LabResult) -> bool {
    lab.document_id.is_some() || lab.origin == LabOrigin::Extracted
}

/// Bring the body-scan readings of each (metric, day) in `touched` in line
/// with the results that stand. The readings follow from those results and
/// nothing else: a day with results of a metric gets one reading, the first
/// result's in the order they were read (ids are time-ordered), and a day
/// with none gets none. So a report listing a figure twice, accepted in two
/// goes, read twice or with a history table, still gives one reading a day,
/// and deleting either copy leaves the other's. Readings are found by the
/// day they were filed under, not their exact instant, so one filed before
/// the zone changed is still found. Called inside the write that changes
/// the results, so the readings and the results cannot part company.
pub(super) fn refile_scan_readings(
    health: &dyn HealthStore,
    key: &SecretKey,
    settings: &HealthSettings,
    zone: &TimeZone,
    touched: &HashSet<(Metric, Date)>,
) -> Result<()> {
    if touched.is_empty() {
        return Ok(());
    }
    for &(metric, day) in touched {
        remove_scan_samples(health, key, settings, metric, day)?;
    }
    let mut labs: Vec<LabResult> = health
        .list_labs()?
        .into_iter()
        .filter(|lab| {
            files_scan_reading(lab) && scan_days([lab]).iter().any(|day| touched.contains(day))
        })
        .collect();
    labs.sort_by_key(|lab| lab.id);
    let mut filed = HashSet::new();
    let mut samples = Vec::new();
    for lab in &labs {
        let Some((metric, value)) = scan_reading(lab) else { continue };
        if !filed.insert((metric, lab.collected)) {
            continue;
        }
        let (at, offset_min) = scan_instant(lab, zone);
        samples.push(RawSample {
            metric,
            start: at,
            end: at,
            value,
            unit: String::new(),
            source: SCAN_SOURCE.to_string(),
            offset_min,
        });
    }
    if samples.is_empty() {
        return Ok(());
    }
    file_scan_samples(health, key, settings, samples)
}

/// What results are grouped by: the LOINC code, or `name:` and the name
/// lower-cased for one without.
fn lab_key(lab: &LabResult) -> String {
    let code = lab.code.trim();
    if code.is_empty() {
        format!("name:{}", lab.name.trim().to_lowercase())
    } else {
        code.to_string()
    }
}

/// A key a caller typed, in the form [`lab_key`] makes.
fn canonical_key(key: &str) -> String {
    let key = key.trim();
    match key.strip_prefix("name:") {
        Some(name) => format!("name:{}", name.trim().to_lowercase()),
        None => key.to_string(),
    }
}

/// Group results by test, each group oldest first, the groups ordered by
/// their latest result, newest first. A group's name and unit are its
/// latest result's: a lab that changes how it prints a test changes it for
/// the whole line.
fn trends(mut labs: Vec<LabResult>) -> Vec<LabTrend> {
    labs.sort_by(|a, b| {
        (a.collected, a.collected_at, a.id).cmp(&(b.collected, b.collected_at, b.id))
    });
    let mut groups: BTreeMap<String, Vec<LabResult>> = BTreeMap::new();
    for lab in labs {
        groups.entry(lab_key(&lab)).or_default().push(lab);
    }
    let mut trends: Vec<LabTrend> = groups
        .into_iter()
        .map(|(key, results)| {
            let (name, unit) =
                results.last().map(|l| (l.name.clone(), l.unit.clone())).unwrap_or_default();
            LabTrend { key, name, unit, results }
        })
        .collect();
    let latest = |t: &LabTrend| t.results.last().map(|l| (l.collected, l.collected_at, l.id));
    trends.sort_by(|a, b| latest(b).cmp(&latest(a)).then_with(|| a.key.cmp(&b.key)));
    trends
}

pub(super) fn clean_lab(lab: &mut LabResult) -> Result<()> {
    lab.name = name_text("a test's name", &lab.name)?;
    lab.code = person_text("a test's code", &lab.code, MAX_SHORT)?;
    lab.unit = person_text("a unit", &lab.unit, MAX_SHORT)?;
    lab.text = person_text("a result", &lab.text, MAX_NAME)?;
    lab.ref_text = person_text("a reference range", &lab.ref_text, MAX_NAME)?;
    lab.lab = person_text("a lab's name", &lab.lab, MAX_NAME)?;
    lab.panel = person_text("a panel", &lab.panel, MAX_NAME)?;
    lab.note = person_text("a note", &lab.note, MAX_NOTES)?;
    lab.value = opt_number("a result", lab.value)?;
    lab.ref_low = opt_number("a reference range's low end", lab.ref_low)?;
    lab.ref_high = opt_number("a reference range's high end", lab.ref_high)?;
    if lab.value.is_none() && lab.text.is_empty() {
        return Err(Error::Invalid("a result needs a value or some text".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::LabFlag;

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

    #[test]
    fn trends_group_by_code_or_name_and_put_the_newest_test_first() {
        let day = |m: i8, d: i8| Date::constant(2026, m, d);
        let trends = trends(vec![
            lab("4548-4", "A1c", 7.4, day(3, 1), "%"),
            lab("", "Ferritin", 30.0, day(5, 20), "ng/mL"),
            lab("4548-4", "Hemoglobin A1c", 6.8, day(5, 1), "% of Hb"),
            lab("3016-3", "TSH", 2.1, day(5, 10), "mIU/L"),
            lab("", " ferritin ", 41.0, day(6, 2), "ug/L"),
        ]);
        let keys: Vec<&str> = trends.iter().map(|t| t.key.as_str()).collect();
        assert_eq!(keys, ["name:ferritin", "3016-3", "4548-4"]);
        let a1c = &trends[2];
        let dates: Vec<Date> = a1c.results.iter().map(|r| r.collected).collect();
        assert_eq!(dates, [day(3, 1), day(5, 1)]);
        assert_eq!((a1c.name.as_str(), a1c.unit.as_str()), ("Hemoglobin A1c", "% of Hb"));
        assert_eq!(trends[0].unit, "ug/L");
    }

    #[test]
    fn a_scan_result_is_taken_at_its_collected_time_or_noon_in_the_persons_zone() {
        let day = Date::constant(2026, 1, 10);
        let zone = TimeZone::get("America/New_York").unwrap();
        let mut result = lab("", "Total Body Fat", 20.0, day, "%");
        let noon = zone.to_timestamp(day.at(12, 0, 0, 0)).unwrap();
        assert_eq!(scan_instant(&result, &zone), (noon, -300));
        let at: Timestamp = "2026-01-10T08:30:00Z".parse().unwrap();
        result.collected_at = Some(at);
        assert_eq!(scan_instant(&result, &zone), (at, -300));
        assert_eq!(scan_instant(&result, &TimeZone::UTC), (at, 0));
        // 02:00 UTC on the 11th is the evening of the 10th in New York, but
        // the next day in UTC: there the reading stays on the 10th, at noon.
        let late: Timestamp = "2026-01-11T02:00:00Z".parse().unwrap();
        result.collected_at = Some(late);
        assert_eq!(scan_instant(&result, &zone), (late, -300));
        let utc_noon = TimeZone::UTC.to_timestamp(day.at(12, 0, 0, 0)).unwrap();
        assert_eq!(scan_instant(&result, &TimeZone::UTC), (utc_noon, 0));
    }

    #[test]
    fn a_lab_key_typed_by_a_person_is_made_canonical() {
        assert_eq!(canonical_key(" name: TSH Total "), "name:tsh total");
        assert_eq!(canonical_key(" 4548-4 "), "4548-4");
    }

    #[test]
    fn a_lab_needs_a_value_or_text() {
        let mut empty = lab("3016-3", "TSH", 1.0, Date::constant(2026, 1, 1), "");
        empty.value = None;
        assert!(clean_lab(&mut empty).is_err());
        empty.text = "Negative".into();
        clean_lab(&mut empty).unwrap();
        let mut infinite = lab("3016-3", "TSH", f64::INFINITY, Date::constant(2026, 1, 1), "");
        assert!(clean_lab(&mut infinite).is_err());
    }
}
