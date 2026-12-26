//! Medications, supplements and the doses of them.

use super::*;
use crate::crypto::SecretKey;
use crate::error::{Error, Result};
use crate::health::{
    Adherence, Dose, DoseChange, DoseOrigin, DoseStatus, DueDose, MedRule, MedSchedule, Medication,
    Nutrients, RawDose, RuleAlert, rules, schedule,
};
use crate::id::{DoseId, MedicationId};
use crate::record::RecordKind;
use crate::store::health::HealthStore;
use crate::trash::Trashed;
use crate::trash::health::{TrashedDose, TrashedMedication};
use crate::vault::Vault;
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use std::collections::{BTreeSet, HashSet};

/// File a source's dose events inside an ingest's write: each matched to a
/// medication by code, then by a name it was seen under before
/// ([`Medication::source_names`]), then by name; deduplicated by a keyed
/// hash under `key` of what the *source* calls the event -- its first code
/// (or its name) and its time -- never of the status or the medication it
/// matched. A dose corrected on the phone from skipped to taken is then the
/// same event and is updated in place, and re-matching it after a
/// medication is re-added does not file it twice. One the person deleted
/// here stays hidden. Answers (added, unmatched). Unmatched events are not
/// stored -- the report says how many, and the medication screen offers to
/// add one.
///
/// A dose's offset is the source's own when it says, else `zone`'s at the time
/// it was due or taken.
pub(crate) fn file_source_doses(
    health: &dyn HealthStore,
    key: &SecretKey,
    zone: &TimeZone,
    doses: &[RawDose],
) -> Result<(u64, u64)> {
    if doses.is_empty() {
        return Ok((0, 0));
    }
    let mut medications = health.list_medications()?;
    let mut learned: BTreeSet<usize> = BTreeSet::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut fresh: Vec<Dose> = Vec::new();
    let mut unmatched = 0u64;
    let now = Timestamp::now();
    for raw in doses {
        let Some(at) = match_medication(&medications, raw) else {
            unmatched += 1;
            continue;
        };
        // The name this source used is remembered on a match however it was
        // reached, so the next event under it needs no code and no guess.
        let name = raw.name.trim();
        let medication = &mut medications[at];
        if !name.is_empty()
            && medication.source_names.len() < MAX_SOURCE_NAMES
            && name.chars().count() <= MAX_NAME
            && !is_own_name(medication, name)
            && !medication.source_names.iter().any(|n| n.trim().eq_ignore_ascii_case(name))
        {
            medication.source_names.push(name.to_string());
            learned.insert(at);
        }
        let medication_id = medication.id;
        let identity = match raw.codes.first() {
            Some(code) => format!("{}:{}", code.system.trim(), code.code.trim()),
            None => name.to_lowercase(),
        };
        let dedupe = key.keyed_id(&format!("source|{identity}|{}", raw.at.as_second()));
        if !seen.insert(dedupe.clone()) {
            continue;
        }
        if let Some(mut held) = health.dose_by_key(&dedupe)? {
            // The phone's word on what happened is the latest one, unless the
            // person deleted the dose here.
            let amount = raw.amount.filter(|a| a.is_finite() && *a > 0.0);
            if !held.hidden
                && (held.status != raw.status
                    || held.amount != amount
                    || held.scheduled_at != raw.scheduled_at)
            {
                // Times that have not moved keep the offset they were
                // filed with, or the lack of one.
                held.offset_min = match raw.offset_min.or(held.offset_min) {
                    None if held.scheduled_at != raw.scheduled_at => {
                        Some(schedule::offset_at(raw.scheduled_at.unwrap_or(held.at), zone))
                    }
                    kept => kept,
                };
                held.status = raw.status;
                held.amount = amount;
                held.scheduled_at = raw.scheduled_at;
                held.updated_at = now;
                fresh.push(held);
            }
            continue;
        }
        fresh.push(Dose {
            id: DoseId::new(),
            medication_id,
            scheduled_at: raw.scheduled_at,
            at: raw.at,
            offset_min: raw
                .offset_min
                .or_else(|| Some(schedule::offset_at(raw.scheduled_at.unwrap_or(raw.at), zone))),
            status: raw.status,
            amount: raw.amount.filter(|a| a.is_finite() && *a > 0.0),
            origin: DoseOrigin::Source,
            note: String::new(),
            key: dedupe,
            hidden: false,
            created_at: now,
            updated_at: now,
        });
    }
    // Doses first: if the batch is refused nothing was learned from it.
    let added = fresh.iter().filter(|d| d.created_at == now).count() as u64;
    if !fresh.is_empty() {
        health.put_doses(&fresh)?;
    }
    for at in learned {
        health.put_medication(&medications[at])?;
    }
    Ok((added, unmatched))
}

impl Vault {
    // ---- medications ----------------------------------------------------

    pub fn list_medications(&self) -> Result<Vec<Medication>> {
        self.with_health(|h| h.list_medications())
    }

    pub fn get_medication(&self, id: MedicationId) -> Result<Medication> {
        self.with_health(|h| h.get_medication(id))
    }

    /// Insert or update. A change of dose or strength on an existing one is
    /// recorded in its `history` (dated today) if the caller did not, and a
    /// change of status or schedule in its `terms`, which are the vault's
    /// alone: whatever the caller sent in them is not read.
    pub fn save_medication(&self, medication: &Medication) -> Result<Medication> {
        self.writable()?;
        let mut medication = medication.clone();
        clean_medication(&mut medication)?;
        let today = self.today();
        let zone = self.zone();
        let saved = self.write_in(&self.gates.health, |u| {
            let health = health_of(u.store.as_ref())?;
            existing_conditions(health, &medication.condition_ids)?;
            let now = Timestamp::now();
            match existing(health.get_medication(medication.id))? {
                Some(stored) => {
                    medication.created_at = stored.created_at;
                    // What a lab recheck is counted from: the day the dose
                    // or strength was changed, unless the person dated it.
                    let changed =
                        stored.dose != medication.dose || stored.strength != medication.strength;
                    if changed && !medication.history.iter().any(|c| c.on == today) {
                        medication.history.push(DoseChange {
                            on: today,
                            dose: medication.dose,
                            strength: medication.strength.clone(),
                            note: String::new(),
                        });
                        medication.history.sort_by_key(|c| c.on);
                    }
                    medication.terms = schedule::terms_after(&stored, &medication, today, &zone);
                }
                None => {
                    medication.created_at = now;
                    medication.terms = Vec::new();
                }
            }
            medication.updated_at = now;
            health.put_medication(&medication)?;
            Ok(medication.clone())
        })?;
        self.wrote(RecordKind::Medication, saved.id);
        Ok(saved)
    }

    /// Moves every dose step that has come due by `today` into its
    /// medication's dose and history. Returns how many medications changed.
    pub fn apply_dose_steps(&self, today: Date) -> Result<usize> {
        self.writable()?;
        let changed = self.write_in(&self.gates.health, |u| {
            let health = health_of(u.store.as_ref())?;
            let now = Timestamp::now();
            let mut changed: Vec<MedicationId> = Vec::new();
            for mut medication in health.list_medications()? {
                let mut due: Vec<DoseChange> =
                    medication.dose_steps.iter().filter(|step| step.on <= today).cloned().collect();
                if due.is_empty() {
                    continue;
                }
                due.sort_by_key(|step| step.on);
                medication.dose_steps.retain(|step| step.on > today);
                for step in due {
                    medication.dose = step.dose;
                    medication.strength = step.strength.clone();
                    medication.history.push(step);
                }
                medication.history.sort_by_key(|change| change.on);
                medication.updated_at = now;
                health.put_medication(&medication)?;
                changed.push(medication.id);
            }
            Ok(changed)
        })?;
        for id in &changed {
            self.wrote(RecordKind::Medication, *id);
        }
        Ok(changed.len())
    }

    /// Deletes its doses too.
    ///
    /// Kept in Recently deleted first, with every dose, hidden ones included.
    pub fn delete_medication(&self, id: MedicationId) -> Result<()> {
        self.writable()?;
        if let Some(medication) = self.with_health(|h| existing(h.get_medication(id)))? {
            let doses = self.with_health(|h| h.doses(Timestamp::MIN, Timestamp::MAX, Some(id)))?;
            let shown = doses.iter().filter(|d| !d.hidden).count();
            self.keep_deleted(
                id.to_string(),
                medication.name.clone(),
                (shown > 0).then(|| format!("with {shown} doses")),
                Trashed::Medication(TrashedMedication { medication, doses }),
            )?;
        }
        self.write_in(&self.gates.health, |u| health_of(u.store.as_ref())?.delete_medication(id))?;
        self.wrote(RecordKind::Medication, id);
        Ok(())
    }

    // ---- doses ----------------------------------------------------------

    pub fn list_doses(
        &self,
        from: Timestamp,
        to: Timestamp,
        medication: Option<MedicationId>,
    ) -> Result<Vec<Dose>> {
        self.with_health(|h| Ok(shown(h.doses(from, to, medication)?)))
    }

    /// Log (or edit) a dose. A new taken dose comes off the supply.
    ///
    /// Only a new one: editing a dose (its note, its time) or turning a
    /// skipped one into a taken one leaves the count alone, because the
    /// count is of pills handed over and an edit hands over none. The
    /// supply never goes below nothing.
    pub fn log_dose(&self, dose: &Dose) -> Result<Dose> {
        self.writable()?;
        let mut dose = dose.clone();
        dose.note = person_text("a note", &dose.note, MAX_NOTES)?;
        // A skipped dose took nothing, so whatever amount came with it is
        // dropped rather than believed.
        dose.amount = match (dose.status, dose.amount) {
            (DoseStatus::Taken, Some(amount)) => Some(positive("a dose", amount)?),
            _ => None,
        };
        if dose.offset_min.is_some_and(|m| m.unsigned_abs() > MAX_OFFSET_MIN) {
            return Err(Error::Invalid("a time zone is at most 18 hours from UTC".into()));
        }
        let zone = self.zone();
        let dose_day = dose.at.to_zoned(zone.clone()).date();
        let (saved, drew) = self.write_in(&self.gates.health, |u| {
            let health = health_of(u.store.as_ref())?;
            let Some(mut medication) = existing(health.get_medication(dose.medication_id))? else {
                return Err(Error::Invalid(
                    "that medication doesn’t exist; it may have been deleted".into(),
                ));
            };
            let now = Timestamp::now();
            let default_amount = schedule::dose_on(&medication, dose_day).0;
            let stored = existing(health.get_dose(dose.id))?;
            if let Some(stored) = &stored {
                dose.created_at = stored.created_at;
                dose.key = stored.key.clone();
                dose.origin = stored.origin;
            } else {
                dose.created_at = now;
                dose.key = String::new();
            }
            // A save that names no offset keeps the stored answer while the
            // times are the same; otherwise it is the person's zone then.
            if dose.offset_min.is_none() {
                dose.offset_min = match &stored {
                    Some(s) if s.at == dose.at && s.scheduled_at == dose.scheduled_at => {
                        s.offset_min
                    }
                    _ => Some(schedule::offset_at(dose.scheduled_at.unwrap_or(dose.at), &zone)),
                };
            }
            dose.updated_at = now;
            health.put_doses(std::slice::from_ref(&dose))?;
            let mut drew = false;
            if stored.is_none()
                && dose.status == DoseStatus::Taken
                && let Some(supply) = medication.supply.as_mut()
            {
                let amount = dose.amount.unwrap_or(default_amount);
                supply.remaining = (supply.remaining - amount).max(0.0);
                medication.updated_at = now;
                health.put_medication(&medication)?;
                drew = true;
            }
            Ok((dose.clone(), drew))
        })?;
        self.wrote(RecordKind::Dose, saved.id);
        if drew {
            self.wrote(RecordKind::Medication, saved.medication_id);
        }
        Ok(saved)
    }

    /// A dose a source brought is hidden rather than deleted, so its key
    /// still matches when the phone sends the week again; one logged here
    /// goes for good.
    ///
    /// Only the one logged here is kept in Recently deleted: a hidden one is
    /// already a row that stays.
    pub fn delete_dose(&self, id: DoseId) -> Result<()> {
        self.writable()?;
        if let Some(dose) = self.with_health(|h| existing(h.get_dose(id)))?
            && dose.key.is_empty()
        {
            let medication =
                self.with_health(|h| existing(h.get_medication(dose.medication_id)))?;
            let title = match medication {
                Some(m) => format!("Dose of {}", m.name),
                None => "Dose".to_string(),
            };
            self.keep_deleted(
                id.to_string(),
                title,
                Some(dose.at.to_string()),
                Trashed::Dose(TrashedDose { dose }),
            )?;
        }
        self.write_in(&self.gates.health, |u| {
            let health = health_of(u.store.as_ref())?;
            let mut dose = health.get_dose(id)?;
            if dose.key.is_empty() {
                health.delete_dose(id)
            } else {
                dose.hidden = true;
                dose.updated_at = Timestamp::now();
                health.put_doses(&[dose])
            }
        })?;
        self.wrote(RecordKind::Dose, id);
        Ok(())
    }

    /// Every due time on `date` (`tz` empty is the person's own zone).
    pub fn doses_due(&self, date: Date, tz: &str) -> Result<Vec<DueDose>> {
        let zone = zone_of(tz, &self.zone())?;
        let now = Timestamp::now();
        let (start, end) = day_bounds(date, date, &zone);
        let (from, to) = dose_reach(start, end);
        self.with_health(|h| {
            let medications = h.list_medications()?;
            let doses = shown(h.doses(from, to, None)?);
            Ok(schedule::day_doses(&medications, &doses, date, &zone, now))
        })
    }

    pub fn medication_alerts(&self, from: Date, to: Date, tz: &str) -> Result<Vec<RuleAlert>> {
        range_days(from, to)?;
        let zone = zone_of(tz, &self.zone())?;
        self.with_health(|h| {
            let medications = h.list_medications()?;
            alerts_in(h, &medications, from, to, &zone)
        })
    }

    pub fn medication_adherence(
        &self,
        medication: Option<MedicationId>,
        from: Date,
        to: Date,
        tz: &str,
    ) -> Result<Adherence> {
        range_days(from, to)?;
        let zone = zone_of(tz, &self.zone())?;
        let now = Timestamp::now();
        self.with_health(|h| {
            let medications = match medication {
                Some(id) => vec![h.get_medication(id)?],
                None => h.list_medications()?,
            };
            adherence_in(h, &medications, from, to, &zone, now)
        })
    }

    // ---- putting back from Recently deleted -----------------------------
    //
    // Straight to the store, under the old ids and with the old timestamps:
    // a save would stamp the time and re-check what was valid when it was
    // first written. Each one tells search and the other apps, as a save does.

    pub(in crate::vault) fn restore_medication(&self, kept: TrashedMedication) -> Result<()> {
        self.writable()?;
        self.write_in(&self.gates.health, |u| {
            let health = health_of(u.store.as_ref())?;
            health.put_medication(&kept.medication)?;
            if !kept.doses.is_empty() {
                health.put_doses(&kept.doses)?;
            }
            Ok(())
        })?;
        self.wrote(RecordKind::Medication, kept.medication.id);
        for dose in kept.doses.iter().filter(|d| !d.hidden) {
            self.wrote(RecordKind::Dose, dose.id);
        }
        Ok(())
    }

    pub(in crate::vault) fn restore_dose(&self, kept: TrashedDose) -> Result<()> {
        self.writable()?;
        self.write_in(&self.gates.health, |u| {
            health_of(u.store.as_ref())?.put_doses(std::slice::from_ref(&kept.dose))
        })?;
        self.wrote(RecordKind::Dose, kept.dose.id);
        Ok(())
    }
}

// ---- reading around a range ----------------------------------------------

/// The doses a range's medications were answered by, and how steadily.
pub(super) fn adherence_in(
    health: &dyn HealthStore,
    medications: &[Medication],
    from: Date,
    to: Date,
    zone: &TimeZone,
    now: Timestamp,
) -> Result<Adherence> {
    if medications.is_empty() {
        return Ok(Adherence::default());
    }
    let (start, end) = day_bounds(from, to, zone);
    let (a, b) = dose_reach(start, end);
    let ids: HashSet<MedicationId> = medications.iter().map(|m| m.id).collect();
    let doses: Vec<Dose> = shown(health.doses(a, b, None)?)
        .into_iter()
        .filter(|d| ids.contains(&d.medication_id))
        .collect();
    Ok(schedule::adherence(medications, &doses, from, to, zone, now))
}

/// The timing rules broken in `from..=to`. The doses and meals are read a
/// little wider than the range, so a rule across midnight is seen, and the
/// alerts cut back to the range afterwards.
pub(super) fn alerts_in(
    health: &dyn HealthStore,
    medications: &[Medication],
    from: Date,
    to: Date,
    zone: &TimeZone,
) -> Result<Vec<RuleAlert>> {
    // Only a medication's own rules raise an alert, so with none there is
    // nothing to read doses and meals for.
    if medications.iter().all(|m| m.rules.is_empty()) {
        return Ok(Vec::new());
    }
    let (start, end) = day_bounds(from, to, zone);
    let (a, b) = padded(start, end);
    let doses = shown(health.doses(a, b, None)?);
    let meals = health.meals(a, b)?;
    Ok(rules::check(medications, &doses, &meals)
        .into_iter()
        .filter(|alert| alert.at >= start && alert.at < end)
        .collect())
}

// ---- matching a source's doses ---------------------------------------------

/// The medication a source's dose event is about, by any code equal (system
/// and code), then by a name this source used before, then by the
/// medication's own name -- alone or with its strength -- all
/// case-insensitive.
fn match_medication(medications: &[Medication], raw: &RawDose) -> Option<usize> {
    for code in &raw.codes {
        let (system, value) = (code.system.trim(), code.code.trim());
        if value.is_empty() {
            continue;
        }
        let found = medications.iter().position(|m| {
            m.codes
                .iter()
                .any(|c| c.system.trim().eq_ignore_ascii_case(system) && c.code.trim() == value)
        });
        if found.is_some() {
            return found;
        }
    }
    let names = std::iter::once(raw.name.as_str())
        .chain(raw.aliases.iter().map(String::as_str))
        .map(|n| n.trim().to_lowercase())
        .filter(|n| !n.is_empty());
    for name in names {
        if let Some(found) = medications
            .iter()
            .position(|m| m.source_names.iter().any(|n| n.trim().to_lowercase() == name))
        {
            return Some(found);
        }
        if let Some(found) = medications.iter().position(|m| is_own_name(m, &name)) {
            return Some(found);
        }
    }
    None
}

/// Whether `name` is what the medication is called itself: its name, or its
/// name and strength ("Metformin 500 mg"), in any case.
fn is_own_name(medication: &Medication, name: &str) -> bool {
    let name = name.trim().to_lowercase();
    let own = medication.name.trim().to_lowercase();
    let strength = medication.strength.trim().to_lowercase();
    own == name || (!strength.is_empty() && format!("{own} {strength}") == name)
}

fn clean_schedule(schedule: &mut MedSchedule) -> Result<()> {
    match schedule {
        MedSchedule::Daily { times } => clean_times(times),
        MedSchedule::Weekly { days, times } => {
            if days.is_empty() || days.iter().any(|d| !(1..=7).contains(d)) {
                return Err(Error::Invalid(
                    "a weekly schedule needs weekdays from 1 (Monday) to 7 (Sunday)".into(),
                ));
            }
            days.sort_unstable();
            days.dedup();
            clean_times(times)
        }
        MedSchedule::EveryNDays { n, times, .. } => {
            if *n == 0 {
                return Err(Error::Invalid(
                    "a schedule every few days needs at least one day between doses".into(),
                ));
            }
            clean_times(times)
        }
        MedSchedule::AsNeeded => Ok(()),
    }
}

pub(super) fn clean_rules(rules: &mut [MedRule]) -> Result<()> {
    if rules.len() > MAX_RULES {
        return Err(Error::Invalid(format!("at most {MAX_RULES} timing rules can be set")));
    }
    for rule in rules.iter_mut() {
        match rule {
            MedRule::EmptyStomach { minutes } | MedRule::WithFood { minutes } => {
                if *minutes > MAX_RULE_MINUTES {
                    return Err(Error::Invalid("a timing rule can’t be longer than a day".into()));
                }
            }
            MedRule::ApartFrom { tags: wanted, hours } => {
                *wanted = clean_tags("a rule’s tag", wanted)?;
                if wanted.is_empty() {
                    return Err(Error::Invalid(
                        "a rule about keeping apart needs at least one tag".into(),
                    ));
                }
                number("the hours between doses", *hours)?;
                if *hours < 0.0 || *hours > MAX_RULE_HOURS {
                    return Err(Error::Invalid(format!(
                        "a rule can keep doses apart by up to {MAX_RULE_HOURS} hours"
                    )));
                }
            }
        }
    }
    Ok(())
}

fn clean_medication(medication: &mut Medication) -> Result<()> {
    medication.name = name_text("a medication’s name", &medication.name)?;
    medication.form = person_text("a form", &medication.form, MAX_NAME)?;
    medication.strength = person_text("a strength", &medication.strength, MAX_NAME)?;
    medication.dose = positive("a dose", medication.dose)?;
    medication.dose_unit = person_text("a dose’s unit", &medication.dose_unit, MAX_SHORT)?;
    clean_schedule(&mut medication.schedule)?;
    clean_rules(&mut medication.rules)?;
    medication.tags = clean_tags("a tag", &medication.tags)?;
    if let Some(contents) = &mut medication.contents {
        clean_contents(contents)?;
    }
    medication.stop_reason =
        person_text("a reason for stopping", &medication.stop_reason, MAX_NOTES)?;
    medication.prescriber = person_text("a prescriber", &medication.prescriber, MAX_NAME)?;
    medication.pharmacy = person_text("a pharmacy", &medication.pharmacy, MAX_NAME)?;
    medication.notes = person_text("a note", &medication.notes, MAX_NOTES)?;
    for change in &mut medication.history {
        change.dose = not_negative("a dose", change.dose)?;
        change.strength = person_text("a strength", &change.strength, MAX_NAME)?;
        change.note = person_text("a note", &change.note, MAX_NOTES)?;
    }
    medication.history.sort_by_key(|c| c.on);
    if medication.dose_steps.len() > MAX_DOSE_STEPS {
        return Err(Error::Invalid(format!(
            "a medication can have at most {MAX_DOSE_STEPS} dose steps"
        )));
    }
    for step in &mut medication.dose_steps {
        step.dose = positive("a dose step", step.dose)?;
        step.strength = person_text("a strength", &step.strength, MAX_NAME)?;
        step.note = person_text("a note", &step.note, MAX_NOTES)?;
    }
    medication.dose_steps.sort_by_key(|c| c.on);
    if medication.dose_steps.windows(2).any(|pair| pair[0].on >= pair[1].on) {
        return Err(Error::Invalid(
            "dose steps need dates strictly increasing, one step a day at most".into(),
        ));
    }
    if let Some(supply) = &mut medication.supply {
        supply.remaining = not_negative("a supply", supply.remaining)?;
    }
    clean_codes(&mut medication.codes)?;
    let mut names: Vec<String> = Vec::new();
    for name in &medication.source_names {
        let name = person_text("a name", name, MAX_NAME)?;
        if !name.is_empty() && !names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
            names.push(name);
        }
    }
    if names.len() > MAX_SOURCE_NAMES {
        return Err(Error::Invalid(format!("at most {MAX_SOURCE_NAMES} source names can be kept")));
    }
    medication.source_names = names;
    dedupe(&mut medication.condition_ids);
    Ok(())
}

/// What one dose of a medication or supplement holds: known nutrient names
/// and amounts that are not negative.
fn clean_contents(contents: &mut Nutrients) -> Result<()> {
    contents.kcal = not_negative("an energy amount", contents.kcal)?;
    contents.protein_g = not_negative("a protein amount", contents.protein_g)?;
    contents.carbs_g = not_negative("a carbohydrate amount", contents.carbs_g)?;
    contents.fat_g = not_negative("a fat amount", contents.fat_g)?;
    let fields = [
        ("fiber_g", contents.fiber_g),
        ("sugar_g", contents.sugar_g),
        ("sat_fat_g", contents.sat_fat_g),
        ("sodium_mg", contents.sodium_mg),
    ];
    for (name, value) in fields {
        if let Some(value) = value
            && !(value.is_finite() && value >= 0.0)
        {
            return Err(Error::Invalid(format!("{name} must be a number above or equal to zero")));
        }
    }
    for (key, value) in contents.extra.iter_mut() {
        if crate::health::micros::find(key).is_none() {
            let known: Vec<&str> = crate::health::micros::MICROS.iter().map(|m| m.key).collect();
            return Err(Error::Invalid(format!(
                "unknown nutrient {key:?}; known keys are kcal, protein_g, carbs_g, fat_g, \
                 fiber_g, sugar_g, sat_fat_g, sodium_mg, {}",
                known.join(", ")
            )));
        }
        *value = not_negative("a nutrient amount", *value)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::MedKind;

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
            schedule: MedSchedule::default(),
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

    fn raw(name: &str, codes: Vec<Code>) -> RawDose {
        RawDose {
            name: name.into(),
            aliases: Vec::new(),
            codes,
            at: "2026-11-10T08:00:00Z".parse().unwrap(),
            offset_min: None,
            scheduled_at: None,
            status: DoseStatus::Taken,
            amount: None,
            unit: String::new(),
            source: String::new(),
        }
    }

    fn code(system: &str, value: &str) -> Code {
        Code { system: system.into(), code: value.into(), display: String::new() }
    }

    #[test]
    fn a_source_dose_matches_by_code_before_name() {
        let mut thyroid = medication("Levothyroxine");
        thyroid.codes = vec![code("rxnorm", "10582")];
        let mut other = medication("Synthroid");
        other.codes = vec![code("rxnorm", "999")];
        let all = [other, thyroid];
        // The name says the second; the code says the first, and wins.
        let found = match_medication(&all, &raw("Synthroid", vec![code("RxNorm", "10582")]));
        assert_eq!(found, Some(1));
    }

    #[test]
    fn a_source_dose_matches_a_remembered_name_then_the_name_with_or_without_strength() {
        let mut metformin = medication("Metformin");
        metformin.strength = "500 mg".into();
        let mut thyroid = medication("Levothyroxine");
        thyroid.source_names = vec!["Synthroid".into()];
        let all = [metformin, thyroid];
        assert_eq!(match_medication(&all, &raw("SYNTHROID", vec![])), Some(1));
        assert_eq!(match_medication(&all, &raw("metformin", vec![])), Some(0));
        assert_eq!(match_medication(&all, &raw("Metformin 500 MG", vec![])), Some(0));
        assert_eq!(match_medication(&all, &raw("Aspirin", vec![])), None);
        assert_eq!(match_medication(&all, &raw("  ", vec![])), None);
    }

    #[test]
    fn a_dose_key_is_thirty_two_hex_characters_and_depends_on_the_key() {
        let a = SecretKey::from_bytes([1; 32]).keyed_id("source|m|1|taken");
        let b = SecretKey::from_bytes([2; 32]).keyed_id("source|m|1|taken");
        assert_eq!(a.len(), 32);
        assert!(a.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')));
        assert_ne!(a, b);
        assert_eq!(a, SecretKey::from_bytes([1; 32]).keyed_id("source|m|1|taken"));
    }

    #[test]
    fn a_schedule_is_limited_sorted_and_tidied() {
        let at = |h: i8| Time::constant(h, 0, 0, 0);
        let mut daily = MedSchedule::Daily { times: vec![at(20), at(8), at(8)] };
        clean_schedule(&mut daily).unwrap();
        assert_eq!(daily, MedSchedule::Daily { times: vec![at(8), at(20)] });

        let mut crowded = MedSchedule::Daily { times: (0..13).map(at).collect() };
        assert_eq!(clean_schedule(&mut crowded).unwrap_err().code(), "invalid");
        let mut twelve = MedSchedule::Daily { times: (0..12).map(at).collect() };
        clean_schedule(&mut twelve).unwrap();

        let mut weekly = MedSchedule::Weekly { days: vec![5, 1, 5], times: vec![at(8)] };
        clean_schedule(&mut weekly).unwrap();
        assert_eq!(weekly, MedSchedule::Weekly { days: vec![1, 5], times: vec![at(8)] });
        let mut bad_day = MedSchedule::Weekly { days: vec![0], times: vec![at(8)] };
        assert!(clean_schedule(&mut bad_day).is_err());
        let mut never =
            MedSchedule::EveryNDays { n: 0, from: Date::constant(2026, 1, 1), times: vec![] };
        assert!(clean_schedule(&mut never).is_err());
    }

    #[test]
    fn a_medication_needs_a_name_and_a_dose_above_zero() {
        let mut nameless = medication("   ");
        assert_eq!(clean_medication(&mut nameless).unwrap_err().code(), "invalid");
        let mut none = medication("Aspirin");
        none.dose = 0.0;
        assert!(clean_medication(&mut none).is_err());
        let mut nan = medication("Aspirin");
        nan.dose = f64::NAN;
        assert!(clean_medication(&mut nan).is_err());
        let mut long = medication(&"x".repeat(201));
        assert!(clean_medication(&mut long).is_err());
        let mut fine = medication("  Aspirin ");
        clean_medication(&mut fine).unwrap();
        assert_eq!(fine.name, "Aspirin");
    }
}
