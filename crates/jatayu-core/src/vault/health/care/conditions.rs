//! Conditions, their care plans and templates, and allergies.

use super::*;
use crate::error::{Error, Result};
use crate::health::{
    Allergy, CarePlan, CareTarget, Condition, ConditionReport, ConditionStatus, LabResult, Measure,
    MedRule, Medication, RuleAlert, TargetStanding, TemplateChoice, TemplateInfo, TemplateKey,
    templates,
};
use crate::id::{AllergyId, ConditionId, HealthDocumentId, MedicationId, TrackerId};
use crate::record::RecordKind;
use crate::store::JournalStore;
use crate::tracker::{TRACKER_COLORS, Tracker, TrackerKind};
use crate::trash::Trashed;
use crate::trash::health::{TrashedAllergy, TrashedCondition};
use crate::vault::Vault;
use crate::vault::session::{Domain, pick_domain};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use std::collections::{BTreeMap, HashSet};

impl Vault {
    // ---- allergies ------------------------------------------------------

    pub fn list_allergies(&self) -> Result<Vec<Allergy>> {
        self.with_health(|h| h.list_allergies())
    }

    pub fn save_allergy(&self, allergy: &Allergy) -> Result<Allergy> {
        self.writable()?;
        let mut allergy = allergy.clone();
        allergy.substance = name_text("an allergy’s substance", &allergy.substance)?;
        allergy.reaction = person_text("a reaction", &allergy.reaction, MAX_NAME)?;
        allergy.notes = person_text("a note", &allergy.notes, MAX_NOTES)?;
        let saved = self.write_in(&self.gates.health, |u| {
            let health = health_of(u.store.as_ref())?;
            let now = Timestamp::now();
            allergy.created_at =
                existing(health.get_allergy(allergy.id))?.map_or(now, |stored| stored.created_at);
            allergy.updated_at = now;
            health.put_allergy(&allergy)?;
            Ok(allergy.clone())
        })?;
        self.wrote(RecordKind::Allergy, saved.id);
        Ok(saved)
    }

    pub fn delete_allergy(&self, id: AllergyId) -> Result<()> {
        self.writable()?;
        if let Some(allergy) = self.with_health(|h| existing(h.get_allergy(id)))? {
            self.keep_deleted(
                id.to_string(),
                allergy.substance.clone(),
                None,
                Trashed::Allergy(TrashedAllergy { allergy }),
            )?;
        }
        self.write_in(&self.gates.health, |u| health_of(u.store.as_ref())?.delete_allergy(id))?;
        self.wrote(RecordKind::Allergy, id);
        Ok(())
    }

    // ---- conditions -----------------------------------------------------

    pub fn list_conditions(&self) -> Result<Vec<Condition>> {
        self.with_health(|h| h.list_conditions())
    }

    pub fn get_condition(&self, id: ConditionId) -> Result<Condition> {
        self.with_health(|h| h.get_condition(id))
    }

    pub fn save_condition(&self, condition: &Condition) -> Result<Condition> {
        self.writable()?;
        let mut condition = condition.clone();
        condition.name = name_text("a condition’s name", &condition.name)?;
        condition.notes = person_text("a note", &condition.notes, MAX_NOTES)?;
        clean_codes(&mut condition.codes)?;
        clean_plan(&mut condition.plan)?;
        let saved = self.write_in(&self.gates.health, |u| {
            let health = health_of(u.store.as_ref())?;
            let now = Timestamp::now();
            condition.created_at = existing(health.get_condition(condition.id))?
                .map_or(now, |stored| stored.created_at);
            condition.updated_at = now;
            health.put_condition(&condition)?;
            Ok(condition.clone())
        })?;
        self.wrote(RecordKind::Condition, saved.id);
        Ok(saved)
    }

    /// Delete it; with `remove_trackers`, the trackers its plan created
    /// too. Medications and documents naming it lose the reference.
    ///
    /// A tracker another condition's plan still lists is kept: removing
    /// the tracker of one plan must not empty another's dashboard. The
    /// trackers go through the tracker API after the write, one at a time,
    /// ones already gone are not an error, and if one fails for another
    /// reason the rest are still tried and the first failure is answered.
    ///
    /// Kept in Recently deleted first, with which medications and documents
    /// named it. Its trackers, when removed, each go to Recently deleted as
    /// the trackers they are.
    pub fn delete_condition(&self, id: ConditionId, remove_trackers: bool) -> Result<()> {
        self.writable()?;
        if let Some(condition) = self.with_health(|h| existing(h.get_condition(id)))? {
            let (medications, documents) = self.with_health(|h| {
                let medications: Vec<MedicationId> = h
                    .list_medications()?
                    .into_iter()
                    .filter(|m| m.condition_ids.contains(&id))
                    .map(|m| m.id)
                    .collect();
                let documents: Vec<HealthDocumentId> = h
                    .list_documents()?
                    .into_iter()
                    .filter(|d| d.condition_ids.contains(&id))
                    .map(|d| d.id)
                    .collect();
                Ok((medications, documents))
            })?;
            let mut parts = Vec::new();
            if !medications.is_empty() {
                parts.push(format!("{} medications", medications.len()));
            }
            if !documents.is_empty() {
                parts.push(format!("{} documents", documents.len()));
            }
            self.keep_deleted(
                id.to_string(),
                condition.name.clone(),
                (!parts.is_empty()).then(|| format!("linked to {}", parts.join(" and "))),
                Trashed::Condition(TrashedCondition { condition, medications, documents }),
            )?;
        }
        let (medications, documents, trackers) = self.write_in(&self.gates.health, |u| {
            let health = health_of(u.store.as_ref())?;
            let condition = health.get_condition(id)?;
            let now = Timestamp::now();
            let mut medications = Vec::new();
            for mut medication in health.list_medications()? {
                if medication.condition_ids.contains(&id) {
                    medication.condition_ids.retain(|c| *c != id);
                    medication.updated_at = now;
                    health.put_medication(&medication)?;
                    medications.push(medication.id);
                }
            }
            let mut documents = Vec::new();
            for mut document in health.list_documents()? {
                if document.condition_ids.contains(&id) {
                    document.condition_ids.retain(|c| *c != id);
                    document.updated_at = now;
                    health.put_document(&document)?;
                    documents.push(document.id);
                }
            }
            health.delete_condition(id)?;
            let mut trackers = Vec::new();
            if remove_trackers {
                let kept: HashSet<TrackerId> = health
                    .list_conditions()?
                    .into_iter()
                    .flat_map(|c| c.plan.tracker_ids)
                    .collect();
                trackers =
                    condition.plan.tracker_ids.into_iter().filter(|t| !kept.contains(t)).collect();
            }
            Ok((medications, documents, trackers))
        })?;
        self.wrote(RecordKind::Condition, id);
        for medication in &medications {
            self.wrote(RecordKind::Medication, medication);
        }
        for document in &documents {
            self.wrote(RecordKind::HealthDocument, document);
        }
        let mut failure = None;
        for tracker in trackers {
            match self.delete_tracker(tracker) {
                Ok(_) | Err(Error::NotFound { .. }) => {}
                Err(e) => {
                    failure.get_or_insert(e);
                }
            }
        }
        failure.map_or(Ok(()), Err)
    }

    pub fn condition_templates(&self) -> Vec<TemplateInfo> {
        crate::health::templates::all()
    }

    /// Create a condition from a template as the person ticked it: the
    /// plan copied, the symptom trackers created (0-10 scales) and their
    /// ids kept on the plan.
    ///
    /// The trackers and the condition are written together: if the
    /// condition cannot be saved the trackers made for it are taken back,
    /// so a failed attempt leaves nothing on the Overview. The plan's own
    /// `tracker_ids` are replaced by the ones just made, since a plan being
    /// copied has no trackers of its own and an id it carried would be one
    /// somebody else's condition could end up deleting.
    pub fn apply_condition_template(
        &self,
        key: TemplateKey,
        choice: &TemplateChoice,
    ) -> Result<Condition> {
        self.writable()?;
        let template = templates::get(key);
        let mut plan = choice.plan.clone().unwrap_or_else(|| template.plan.clone());
        clean_plan(&mut plan)?;
        plan.template_version = template.version;
        let names = symptom_names(&choice.symptoms)?;
        let now = Timestamp::now();
        let mut condition = Condition {
            id: ConditionId::new(),
            name: template.name,
            template: Some(key),
            status: ConditionStatus::Active,
            diagnosed: choice.diagnosed,
            codes: template.codes,
            plan,
            notes: String::new(),
            created_at: now,
            updated_at: now,
        };
        let (condition, made) = self.write_in(&self.gates.health, |u| {
            let mut made = Vec::new();
            if let Err(e) = create_condition(u.store.as_ref(), &mut condition, &names, &mut made) {
                discard_trackers(u.store.as_ref(), &made);
                return Err(e);
            }
            Ok((condition.clone(), made))
        })?;
        self.wrote(RecordKind::Condition, condition.id);
        for tracker in &made {
            self.wrote(RecordKind::Tracker, tracker);
        }
        Ok(condition)
    }

    /// The condition's dashboard on `date`.
    ///
    /// A target on a metric is the mean of its daily values over the
    /// `window_days` ending on `date` (a time-in-range target's daily
    /// values are shares, and are compared to `low` and `high` as shares);
    /// with no window it is the latest day that has one in the fortnight
    /// before. A target on a lab is [`templates::lab_standing`]. A target
    /// with nothing to judge by, or no bound to judge against, is
    /// `unknown`. Adherence is over the last 30 days and alerts the last
    /// seven, for this condition's medications.
    pub fn condition_report(
        &self,
        id: ConditionId,
        date: Date,
        tz: &str,
    ) -> Result<ConditionReport> {
        let zone = zone_of(tz, &self.zone())?;
        let now = Timestamp::now();
        let (condition, all, labs) = self
            .with_health(|h| Ok((h.get_condition(id)?, h.list_medications()?, h.list_labs()?)))?;
        let mut targets = Vec::with_capacity(condition.plan.targets.len());
        for target in &condition.plan.targets {
            targets.push(self.target_standing(target, &labs, date, tz, &zone)?);
        }
        let labs_due = templates::labs_due(&condition.plan, &labs, &all, date);
        let mine: Vec<Medication> =
            all.iter().filter(|m| m.condition_ids.contains(&id)).cloned().collect();
        let (adherence, alerts) = self.with_health(|h| {
            let adherence =
                adherence_in(h, &mine, days_before(date, ADHERENCE_DAYS - 1), date, &zone, now)?;
            // The rules compare a medication with the others it is kept
            // apart from, so every medication is checked; only the alerts
            // about this condition's own are reported.
            let ids: HashSet<MedicationId> = mine.iter().map(|m| m.id).collect();
            let alerts: Vec<RuleAlert> =
                alerts_in(h, &all, days_before(date, ALERT_DAYS - 1), date, &zone)?
                    .into_iter()
                    .filter(|a| ids.contains(&a.medication_id))
                    .collect();
            Ok((adherence, alerts))
        })?;
        Ok(ConditionReport { condition, targets, labs_due, medications: mine, adherence, alerts })
    }

    fn target_standing(
        &self,
        target: &CareTarget,
        labs: &[LabResult],
        date: Date,
        tz: &str,
        zone: &TimeZone,
    ) -> Result<TargetStanding> {
        let (metric, stat) = match &target.measure {
            Measure::Lab { .. } => return Ok(templates::lab_standing(target, labs)),
            Measure::Metric { metric, stat } => (*metric, *stat),
        };
        let latest_only = target.window_days == 0;
        let window = if latest_only { LATEST_LOOKBACK_DAYS } else { i64::from(target.window_days) };
        let daily = self.health_daily(metric, stat, days_before(date, window - 1), date, tz)?;
        let value = if latest_only {
            daily.values().next_back().copied()
        } else {
            mean(daily.values().copied())
        };
        let at =
            daily.keys().next_back().and_then(|day| zone.to_timestamp(day.at(0, 0, 0, 0)).ok());
        let state = match value {
            Some(v) => judge(v, target),
            None => "unknown",
        };
        Ok(TargetStanding { target: target.clone(), value, at, state: state.into() })
    }

    pub(in crate::vault) fn restore_allergy(&self, kept: TrashedAllergy) -> Result<()> {
        self.writable()?;
        self.write_in(&self.gates.health, |u| {
            health_of(u.store.as_ref())?.put_allergy(&kept.allergy)
        })?;
        self.wrote(RecordKind::Allergy, kept.allergy.id);
        Ok(())
    }

    /// The condition, and its name put back on the medications and documents
    /// that lost it (each only if it is still there and still lacks it).
    pub(in crate::vault) fn restore_condition(&self, kept: TrashedCondition) -> Result<()> {
        self.writable()?;
        let id = kept.condition.id;
        let (medications, documents) = self.write_in(&self.gates.health, |u| {
            let health = health_of(u.store.as_ref())?;
            health.put_condition(&kept.condition)?;
            let now = Timestamp::now();
            let mut medications = Vec::new();
            for med in &kept.medications {
                if let Some(mut m) = existing(health.get_medication(*med))?
                    && !m.condition_ids.contains(&id)
                {
                    m.condition_ids.push(id);
                    m.updated_at = now;
                    health.put_medication(&m)?;
                    medications.push(m.id);
                }
            }
            let mut documents = Vec::new();
            for doc in &kept.documents {
                if let Some(mut d) = existing(health.get_document(*doc))?
                    && !d.condition_ids.contains(&id)
                {
                    d.condition_ids.push(id);
                    d.updated_at = now;
                    health.put_document(&d)?;
                    documents.push(d.id);
                }
            }
            Ok((medications, documents))
        })?;
        self.wrote(RecordKind::Condition, id);
        for m in &medications {
            self.wrote(RecordKind::Medication, m);
        }
        for d in &documents {
            self.wrote(RecordKind::HealthDocument, d);
        }
        Ok(())
    }
}

/// Where a value stands against a target's bounds.
fn judge(value: f64, target: &CareTarget) -> &'static str {
    if target.low.is_none() && target.high.is_none() {
        return "unknown";
    }
    if target.low.is_some_and(|low| value < low) || target.high.is_some_and(|high| value > high) {
        "notMet"
    } else {
        "met"
    }
}

pub(super) fn mean(values: impl IntoIterator<Item = f64>) -> Option<f64> {
    let (sum, count) =
        values.into_iter().filter(|v| v.is_finite()).fold((0.0, 0u32), |(s, n), v| (s + v, n + 1));
    (count > 0).then(|| sum / f64::from(count))
}

// ---- conditions and templates ---------------------------------------------

/// The symptom names a person ticked: trimmed, each once (case-folded), at
/// most [`MAX_ITEMS`].
fn symptom_names(names: &[String]) -> Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        let name = person_text("a symptom’s name", name, MAX_NAME)?;
        if !name.is_empty() && !out.iter().any(|o| o.to_lowercase() == name.to_lowercase()) {
            out.push(name);
        }
    }
    if out.len() > MAX_ITEMS {
        return Err(Error::Invalid(format!("at most {MAX_ITEMS} symptoms can be tracked at once")));
    }
    Ok(out)
}

/// Make the symptom trackers -- a 0-10 scale each -- and save the
/// condition with their ids on its plan. `made` names every tracker created
/// so far, so a caller whose condition could not be saved can take them back.
fn create_condition(
    store: &dyn JournalStore,
    condition: &mut Condition,
    names: &[String],
    made: &mut Vec<TrackerId>,
) -> Result<()> {
    let health = health_of(store)?;
    if !names.is_empty() {
        let trackers = pick_domain(store, Domain::Trackers, |s| s.trackers())?;
        for (n, name) in names.iter().enumerate() {
            let mut tracker = Tracker::new(name.clone(), TrackerKind::Scale);
            tracker.icon = "pulse".into();
            tracker.color = TRACKER_COLORS[n % TRACKER_COLORS.len()].to_string();
            tracker.normalize();
            trackers.put_tracker(&tracker)?;
            made.push(tracker.id);
        }
    }
    condition.plan.tracker_ids = made.clone();
    health.put_condition(condition)
}

/// Best effort: trackers that were made for a condition that was not.
fn discard_trackers(store: &dyn JournalStore, made: &[TrackerId]) {
    if let Ok(trackers) = pick_domain(store, Domain::Trackers, |s| s.trackers()) {
        for id in made {
            let _ = trackers.delete_tracker(*id);
        }
    }
}

fn clean_plan(plan: &mut CarePlan) -> Result<()> {
    if plan.watch.len() > MAX_ITEMS
        || plan.targets.len() > MAX_ITEMS
        || plan.labs.len() > MAX_ITEMS
        || plan.tracker_ids.len() > MAX_ITEMS
    {
        return Err(Error::Invalid(format!(
            "a care plan can hold at most {MAX_ITEMS} of each part"
        )));
    }
    for target in &mut plan.targets {
        target.label = name_text("a target’s label", &target.label)?;
        target.note = person_text("a target’s note", &target.note, MAX_NOTES)?;
        target.low = opt_number("a target’s low end", target.low)?;
        target.high = opt_number("a target’s high end", target.high)?;
        if target.window_days > MAX_WINDOW_DAYS {
            return Err(Error::Invalid(format!(
                "a target can be averaged over at most {MAX_WINDOW_DAYS} days"
            )));
        }
        if let Measure::Lab { code } = &mut target.measure {
            *code = person_text("a test’s code", code, MAX_SHORT)?;
        }
    }
    for lab in &mut plan.labs {
        lab.code = person_text("a test’s code", &lab.code, MAX_SHORT)?;
        if lab.code.is_empty() {
            return Err(Error::Invalid("a scheduled test needs a code".into()));
        }
        lab.name = name_text("a test’s name", &lab.name)?;
        lab.after_change_tag =
            person_text("a medication tag", &lab.after_change_tag, MAX_SHORT)?.to_lowercase();
    }
    let mut by_tag: BTreeMap<String, Vec<MedRule>> = BTreeMap::new();
    for (tag, mut list) in std::mem::take(&mut plan.med_rules) {
        let tag = person_text("a medication tag", &tag, MAX_SHORT)?.to_lowercase();
        if tag.is_empty() {
            continue;
        }
        clean_rules(&mut list)?;
        by_tag.insert(tag, list);
    }
    plan.med_rules = by_tag;
    dedupe(&mut plan.tracker_ids);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_is_judged_by_its_bounds_and_unknown_without_any() {
        let target = |low: Option<f64>, high: Option<f64>| CareTarget {
            label: "x".into(),
            measure: Measure::Lab { code: "4548-4".into() },
            low,
            high,
            use_reference_range: false,
            window_days: 0,
            note: String::new(),
        };
        assert_eq!(judge(6.4, &target(None, Some(7.0))), "met");
        assert_eq!(judge(7.1, &target(None, Some(7.0))), "notMet");
        assert_eq!(judge(0.6, &target(Some(0.7), None)), "notMet");
        assert_eq!(judge(0.7, &target(Some(0.7), None)), "met");
        assert_eq!(judge(5.0, &target(None, None)), "unknown");
    }
}
