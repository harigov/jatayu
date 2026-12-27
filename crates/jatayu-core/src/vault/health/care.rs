//! Medications and doses, allergies, conditions, labs, documents, foods
//! and meals. See the module docs one level up.
//!
//! # What is checked here
//!
//! Every save goes through a `clean_*` function first: names are trimmed and
//! one to 200 characters, numbers are finite (a dose above zero, a nutrient
//! not below it), a schedule has at most twelve times, tags are trimmed and
//! lower-cased so a rule's `calcium` finds a medication's ` Calcium `, and a
//! document has at most twenty files, each of which the blob store must
//! hold. A refusal is an [`Error::Invalid`] with a sentence a person can
//! read; it never quotes what was typed, since this is health data.
//!
//! # Choices worth knowing
//!
//! - A medication's `created_at` is the stored one on an edit and now on a
//!   new one, whatever the caller sent; `updated_at` is always now.
//! - A dose's `key` is the vault's to set: a person's dose has none, and an
//!   edit of a source's dose keeps the one it had.
//! - A food's use is counted when a meal names it for the first time -- a
//!   new meal, or an edit that adds the food -- not on every edit, so
//!   fixing a typo in lunch does not make lunch more popular.
//! - Documents and labs from a connector are an outsider's words: invisible
//!   and control characters are stripped and lengths capped, and a lab that
//!   fails the checks is left out rather than failing the whole import.

use crate::error::{Error, Result};
use crate::health::{
    Code, ConditionStatus, Dose, DoseChange, LabResult, MAX_RANGE_DAYS, MedStatus, Medication,
    Metric, Stat, VisitFacts,
};
use crate::id::ConditionId;
use crate::store::JournalStore;
use crate::store::health::HealthStore;
use crate::vault::Vault;
use crate::vault::session::{Domain, pick_domain};
use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Span, Timestamp};
use std::collections::HashSet;

mod checkins;
mod conditions;
mod documents;
mod labs;
mod meals;
mod medications;
use conditions::mean;
pub(crate) use documents::file_documents;
use labs::{clean_lab, refile_scan_readings, scan_days};
pub(crate) use medications::file_source_doses;
use medications::{adherence_in, alerts_in, clean_rules};

/// The longest name a person may give anything here, in characters after
/// trimming.
const MAX_NAME: usize = 200;
/// The longest note, reason or other free text.
const MAX_NOTES: usize = 5000;
/// The longest unit, code, barcode, tag or other short token.
const MAX_SHORT: usize = 64;
/// The longest file name or media type.
const MAX_FILE_NAME: usize = 255;
const MAX_MIME: usize = 127;
/// The most times a day a medication may be scheduled.
const MAX_TIMES: usize = 12;
const MAX_TAGS: usize = 20;
const MAX_RULES: usize = 10;
const MAX_CODES: usize = 20;
const MAX_SOURCE_NAMES: usize = 50;
/// The most dose steps one medication may have ahead of it.
const MAX_DOSE_STEPS: usize = 60;
/// The most files one document holds.
const MAX_FILES: usize = 20;
/// The most of one file read whole for the model: a photographed page or a
/// plate, which the model is shown at 2048 pixels anyway.
const MAX_PAGE_BYTES: u64 = 64 * 1024 * 1024;
/// The most results one document waits on, or one accept saves.
const MAX_LABS: usize = 500;
/// The most things of one sort a care plan, a food or a meal holds.
const MAX_ITEMS: usize = 200;
/// The longest a target's averaging window may be, in days.
const MAX_WINDOW_DAYS: u32 = 365;
/// The longest a rule may ask a person to wait, in minutes and in hours.
const MAX_RULE_MINUTES: u32 = 24 * 60;
const MAX_RULE_HOURS: f64 = 72.0;
/// How much of a document's text, or an outsider's free text, is kept.
const MAX_DOCUMENT_TEXT: usize = 1_000_000;
const MAX_FHIR_ENTRIES: usize = 1000;
/// A source's own id for a document.
const MAX_EXTERNAL_ID: usize = 256;
/// The widest UTC offset a meal may carry, in minutes.
const MAX_OFFSET_MIN: u16 = 18 * 60;
/// How far either side of a range doses and meals are read, so a due time
/// near its edge still finds the dose that answers it and a timing rule near
/// its edge still sees the meal beside it.
const MARGIN_SECS: i64 = 12 * 3600;
/// A target with no window reads the latest day with a value this far back.
const LATEST_LOOKBACK_DAYS: i64 = 14;
/// How much further doses are read than [`MARGIN_SECS`] when they are matched
/// with due times: a dose counts on the local day and time it had where it was
/// logged, which can be a day away from its instant in the zone asked about.
const ZONE_REACH_SECS: i64 = 26 * 3600;
/// How far back a condition's adherence and alerts look, in days.
const ADHERENCE_DAYS: i64 = 30;
const ALERT_DAYS: i64 = 7;

/// What a visit brief calls the latest vitals.
const VITALS: &[Metric] = &[
    Metric::Weight,
    Metric::Bmi,
    Metric::BloodPressureSystolic,
    Metric::BloodPressureDiastolic,
    Metric::RestingHeartRate,
    Metric::OxygenSaturation,
    Metric::BodyTemperature,
    Metric::BloodGlucose,
];

impl Vault {
    // ---- a visit --------------------------------------------------------

    /// The numbers a visit brief is written from, `since..=until`, for one
    /// condition or all of the active ones. Medications are the active ones;
    /// changes are every medication's, stopped or not, dated inside the
    /// range. Glucose is there only when there were readings; the weight
    /// change is the last day's weight less the first day's, and needs two
    /// days with one.
    pub fn visit_facts(
        &self,
        condition: Option<ConditionId>,
        since: Date,
        until: Date,
        tz: &str,
    ) -> Result<VisitFacts> {
        range_days(since, until)?;
        zone_of(tz, &self.zone())?;
        let ids: Vec<ConditionId> = match condition {
            Some(id) => vec![id],
            None => self
                .with_health(|h| h.list_conditions())?
                .into_iter()
                .filter(|c| c.status == ConditionStatus::Active)
                .map(|c| c.id)
                .collect(),
        };
        let mut conditions = Vec::with_capacity(ids.len());
        for id in ids {
            conditions.push(self.condition_report(id, until, tz)?);
        }
        let (medications, medication_changes, labs, allergies) = self.with_health(|h| {
            let all = h.list_medications()?;
            let mut changes: Vec<(String, DoseChange)> = Vec::new();
            for medication in &all {
                for change in &medication.history {
                    if change.on >= since && change.on <= until {
                        changes.push((medication.name.clone(), change.clone()));
                    }
                }
            }
            changes.sort_by(|a, b| a.1.on.cmp(&b.1.on).then_with(|| a.0.cmp(&b.0)));
            let active: Vec<Medication> =
                all.into_iter().filter(|m| m.status == MedStatus::Active).collect();
            let labs: Vec<LabResult> = h
                .list_labs()?
                .into_iter()
                .filter(|l| l.collected >= since && l.collected <= until)
                .collect();
            Ok((active, changes, labs, h.list_allergies()?))
        })?;
        let glucose = Some(self.health_glucose(since, until, tz)?).filter(|g| g.readings > 0);
        let latest = self.health_latest(VITALS, until)?;
        let weights = self.health_daily(Metric::Weight, Stat::Auto, since, until, tz)?;
        let weight_change_kg = match (weights.values().next(), weights.values().next_back()) {
            (Some(first), Some(last)) if weights.len() > 1 => Some(last - first),
            _ => None,
        };
        let nights = self.health_sleep(since, until, tz)?;
        let mean_sleep_min =
            mean(nights.iter().map(|n| n.asleep_min).filter(|minutes| *minutes > 0.0));
        let steps = self.health_daily(Metric::Steps, Stat::Sum, since, until, tz)?;
        let mean_steps = mean(steps.into_values());
        Ok(VisitFacts {
            since,
            until,
            conditions,
            medications,
            medication_changes,
            labs,
            allergies,
            glucose,
            latest,
            weight_change_kg,
            mean_sleep_min,
            mean_steps,
        })
    }
}

// ---- time ----------------------------------------------------------------

/// A time zone by IANA name; empty is `default`, the person's own zone.
fn zone_of(tz: &str, default: &TimeZone) -> Result<TimeZone> {
    let tz = tz.trim();
    if tz.is_empty() {
        return Ok(default.clone());
    }
    TimeZone::get(tz).map_err(|_| {
        Error::Invalid(format!("{tz:?} isn’t a time zone; name one like Europe/London"))
    })
}

/// The instants `from` begins and the day after `to` begins, in `zone`.
fn day_bounds(from: Date, to: Date, zone: &TimeZone) -> (Timestamp, Timestamp) {
    let start = zone.to_timestamp(from.at(0, 0, 0, 0)).unwrap_or(Timestamp::MIN);
    let end = to
        .tomorrow()
        .ok()
        .and_then(|day| zone.to_timestamp(day.at(0, 0, 0, 0)).ok())
        .unwrap_or(Timestamp::MAX);
    (start, end)
}

/// A range's bounds moved out by [`MARGIN_SECS`] each way.
fn padded(start: Timestamp, end: Timestamp) -> (Timestamp, Timestamp) {
    let margin = SignedDuration::from_secs(MARGIN_SECS);
    (start.checked_sub(margin).unwrap_or(start), end.checked_add(margin).unwrap_or(end))
}

/// The instants to read doses between for the due times of `start..end`.
fn dose_reach(start: Timestamp, end: Timestamp) -> (Timestamp, Timestamp) {
    let (a, b) = padded(start, end);
    let reach = SignedDuration::from_secs(ZONE_REACH_SECS);
    (a.checked_sub(reach).unwrap_or(a), b.checked_add(reach).unwrap_or(b))
}

fn days_before(date: Date, days: i64) -> Date {
    date.checked_sub(Span::new().days(days)).unwrap_or(date)
}

/// Refuses a range that runs backwards or is longer than a report reads.
fn range_days(from: Date, to: Date) -> Result<()> {
    if from > to {
        return Err(Error::Invalid("a range’s last day can’t be before its first".into()));
    }
    let days =
        from.until(to).map(|s| i64::from(s.get_days())).unwrap_or(i64::MAX).saturating_add(1);
    if days > MAX_RANGE_DAYS {
        return Err(Error::Invalid(format!(
            "a health report covers at most {MAX_RANGE_DAYS} days"
        )));
    }
    Ok(())
}

// ---- stores --------------------------------------------------------------

/// The health store, or the usual explanation that this backend has none.
/// Doses with the ones a person deleted (hidden source events) left out.
pub(super) fn shown(doses: Vec<Dose>) -> Vec<Dose> {
    doses.into_iter().filter(|d| !d.hidden).collect()
}

fn health_of(store: &dyn JournalStore) -> Result<&dyn HealthStore> {
    pick_domain(store, Domain::Health, |s| s.health())
}

/// `None` for a record that is not there, so a save can tell an edit from a
/// new one; any other failure is the answer.
fn existing<T>(found: Result<T>) -> Result<Option<T>> {
    match found {
        Ok(record) => Ok(Some(record)),
        Err(Error::NotFound { .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Every condition named must be there. One that is not is the caller's
/// mistake, not a missing page.
fn existing_conditions(health: &dyn HealthStore, ids: &[ConditionId]) -> Result<()> {
    for id in ids {
        if existing(health.get_condition(*id))?.is_none() {
            return Err(Error::Invalid(
                "that condition doesn’t exist; it may have been deleted".into(),
            ));
        }
    }
    Ok(())
}

// ---- checking what a person typed --------------------------------------------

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
        return Err(Error::Invalid(format!("{what} can’t be blank")));
    }
    Ok(name)
}

fn number(what: &str, value: f64) -> Result<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Error::Invalid(format!("{what} must be a number")))
    }
}

fn positive(what: &str, value: f64) -> Result<f64> {
    if number(what, value)? > 0.0 {
        Ok(value)
    } else {
        Err(Error::Invalid(format!("{what} must be above zero")))
    }
}

fn not_negative(what: &str, value: f64) -> Result<f64> {
    if number(what, value)? >= 0.0 {
        Ok(value)
    } else {
        Err(Error::Invalid(format!("{what} can’t be negative")))
    }
}

fn opt_number(what: &str, value: Option<f64>) -> Result<Option<f64>> {
    value.map(|v| number(what, v)).transpose()
}

fn opt_not_negative(what: &str, value: Option<f64>) -> Result<Option<f64>> {
    value.map(|v| not_negative(what, v)).transpose()
}

/// Each id once, in the order first seen.
fn dedupe<T: Copy + Eq + std::hash::Hash>(ids: &mut Vec<T>) {
    let mut seen = HashSet::new();
    ids.retain(|id| seen.insert(*id));
}

/// Tags as rules match them: trimmed and lower-cased, each once.
fn clean_tags(what: &str, tags: &[String]) -> Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for tag in tags {
        let tag = person_text(what, tag, MAX_SHORT)?.to_lowercase();
        if !tag.is_empty() && !out.contains(&tag) {
            out.push(tag);
        }
    }
    if out.len() > MAX_TAGS {
        return Err(Error::Invalid(format!("at most {MAX_TAGS} tags can be set")));
    }
    Ok(out)
}

fn clean_codes(codes: &mut Vec<Code>) -> Result<()> {
    for code in codes.iter_mut() {
        code.system = person_text("a code’s system", &code.system, MAX_NAME)?;
        code.code = person_text("a code", &code.code, MAX_SHORT)?;
        code.display = person_text("a code’s name", &code.display, MAX_NAME)?;
    }
    codes.retain(|c| !c.code.is_empty());
    if codes.len() > MAX_CODES {
        return Err(Error::Invalid(format!("at most {MAX_CODES} codes can be set")));
    }
    Ok(())
}

fn clean_times(times: &mut Vec<Time>) -> Result<()> {
    times.sort();
    times.dedup();
    if times.len() > MAX_TIMES {
        return Err(Error::Invalid(format!("a schedule can have at most {MAX_TIMES} times a day")));
    }
    Ok(())
}

// ---- an outsider's words ------------------------------------------------

/// Text from a connector, a file or a model: bidirectional and zero-width
/// characters gone (they make one name read as another), control characters
/// made spaces, trimmed and cut to `max` characters. Kept to a line --
/// see [`document_text`] for the one that keeps its paragraphs.
fn outside_text(text: &str, max: usize) -> String {
    let cleaned: String = text
        .chars()
        .filter(|c| !crate::money::text::is_invisible(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    cleaned.trim().chars().take(max).collect()
}

/// A document's text: as [`outside_text`], but a document's line breaks and
/// tabs stay, since a lab report read as one line is no longer a table.
fn document_text(text: &str, max: usize) -> String {
    let cleaned: String = text
        .chars()
        .filter(|c| !crate::money::text::is_invisible(*c))
        .map(|c| if c.is_control() && !matches!(c, '\n' | '\t') { ' ' } else { c })
        .collect();
    cleaned.trim().chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::MedRule;

    #[test]
    fn tags_are_lower_cased_and_a_rules_tags_with_them() {
        let typed = [" Calcium ".to_string(), "IRON".into(), "iron".into(), " ".into()];
        assert_eq!(clean_tags("a tag", &typed).unwrap(), ["calcium", "iron"]);
        let mut rules = vec![MedRule::ApartFrom { tags: vec![" Calcium".into()], hours: 4.0 }];
        clean_rules(&mut rules).unwrap();
        assert_eq!(rules, vec![MedRule::ApartFrom { tags: vec!["calcium".into()], hours: 4.0 }]);
        let mut empty = vec![MedRule::ApartFrom { tags: vec![], hours: 4.0 }];
        assert!(clean_rules(&mut empty).is_err());
    }

    #[test]
    fn outside_text_loses_what_hides_and_documents_keep_their_lines() {
        assert_eq!(outside_text("  Dr\u{202E} Who\u{200B}\n ", 100), "Dr Who");
        assert_eq!(outside_text("abcdef", 3), "abc");
        assert_eq!(document_text("TSH\t2.1\r\nT4\t1.0\u{7}", 100), "TSH\t2.1 \nT4\t1.0");
    }
}
