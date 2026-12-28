//! The zone and units one call is answered in, and each record as a tool
//! says it.

use super::super::ToolContext;
use super::*;
use jatayu_core::error::Result;
use jatayu_core::health::micros::MICROS;
use jatayu_core::health::{
    ActivityDay, Condition, ConditionReport, Dose, DueDose, ExerciseLog, GlucoseReport,
    HealthSettings, HealthSource, LabDue, LabFlag, LabOrigin, LabResult, Latest, Meal, MealItem,
    Measure, Medication, Metric, Nutrients, RuleAlert, SetKind, SleepNight, Stat, TargetStanding,
    WorkSet, Workout, nutrition, rules, schedule, training, units,
};
use jatayu_core::id::FoodId;
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashSet};

// ---- the person's frame -----------------------------------------------------

/// What a value is shown in and when: the person's units, and their zone.
/// Read once per call.
pub(super) struct Frame {
    pub(super) settings: HealthSettings,
    pub(super) zone: TimeZone,
    pub(super) today: Date,
}

impl Frame {
    pub(super) fn read(ctx: &ToolContext<'_>) -> Result<Frame> {
        Ok(Frame { settings: ctx.vault.health_settings()?, zone: ctx.zone(), today: ctx.today })
    }

    /// The unit `metric` is shown in.
    pub(super) fn unit(&self, metric: Metric) -> String {
        units::display_unit(metric, &self.settings.units)
    }

    /// A canonical value in the person's unit, to two places.
    pub(super) fn convert(&self, metric: Metric, canonical: f64) -> f64 {
        round(units::from_canonical(metric, canonical, &self.unit(metric)), 2)
    }

    /// The unit what is lifted is shown in, which need not be the one they
    /// weigh themselves in.
    pub(super) fn lifting_unit(&self) -> &'static str {
        self.settings.units.lifting_unit()
    }

    /// Kilograms lifted, in that unit, to two places.
    pub(super) fn lifted(&self, kg: f64) -> f64 {
        round(units::from_canonical(Metric::Weight, kg, self.lifting_unit()), 2)
    }

    /// A canonical value with its unit beside it.
    pub(super) fn quantity(&self, metric: Metric, canonical: f64) -> Value {
        json!({ "value": self.convert(metric, canonical), "unit": self.unit(metric) })
    }

    /// An instant as `2026-09-08 07:30` in their zone.
    pub(super) fn at(&self, at: Timestamp) -> String {
        at.to_zoned(self.zone.clone()).strftime("%Y-%m-%d %H:%M").to_string()
    }

    /// An instant's time of day in their zone.
    pub(super) fn clock(&self, at: Timestamp) -> String {
        at.to_zoned(self.zone.clone()).strftime("%H:%M").to_string()
    }

    /// The local date an instant falls on.
    pub(super) fn date_of(&self, at: Timestamp) -> Date {
        at.to_zoned(self.zone.clone()).date()
    }

    /// The unit a series is read in under `stat`: a share is a percentage and a
    /// count is a number of readings, whatever the metric is.
    pub(super) fn series_unit(&self, metric: Metric, stat: Stat) -> String {
        match stat {
            Stat::InRange { .. } => "%".to_string(),
            Stat::Count => "readings".to_string(),
            _ => self.unit(metric),
        }
    }

    pub(super) fn series_value(&self, metric: Metric, stat: Stat, value: f64) -> f64 {
        match stat {
            Stat::InRange { .. } => round(value * 100.0, 1),
            Stat::Count => round(value, 0),
            _ => self.convert(metric, value),
        }
    }

    /// A stat in words, with a range in their unit.
    pub(super) fn stat_words(&self, metric: Metric, stat: Stat) -> String {
        match stat {
            Stat::Auto => "auto".to_string(),
            Stat::Sum => "sum".to_string(),
            Stat::Mean => "mean".to_string(),
            Stat::Min => "min".to_string(),
            Stat::Max => "max".to_string(),
            Stat::Last => "last".to_string(),
            Stat::Count => "count".to_string(),
            Stat::InRange { low, high } => format!(
                "share of the time between {} and {} {}",
                self.convert(metric, f64::from(low)),
                self.convert(metric, f64::from(high)),
                self.unit(metric)
            ),
        }
    }

    pub(super) fn nutrients(&self, n: &Nutrients) -> Value {
        let unit = self.unit(Metric::DietaryEnergy);
        let energy = round(units::from_canonical(Metric::DietaryEnergy, n.kcal, &unit), 0);
        let mut m = Map::new();
        m.insert(energy_key(&unit).to_string(), json!(energy));
        m.insert("protein_g".into(), json!(round(n.protein_g, 1)));
        m.insert("carbs_g".into(), json!(round(n.carbs_g, 1)));
        m.insert("fat_g".into(), json!(round(n.fat_g, 1)));
        put(&mut m, "fiber_g", n.fiber_g.map(|v| round(v, 1)));
        put(&mut m, "sugar_g", n.sugar_g.map(|v| round(v, 1)));
        put(&mut m, "sat_fat_g", n.sat_fat_g.map(|v| round(v, 1)));
        put(&mut m, "sodium_mg", n.sodium_mg.map(|v| round(v, 0)));
        let values = self.settings.daily_values(self.today);
        let micros: Vec<Value> = MICROS
            .iter()
            .filter_map(|micro| {
                let amount = *n.extra.get(micro.key)?;
                let mut row = Map::new();
                row.insert("nutrient".into(), json!(micro.key));
                row.insert("label".into(), json!(micro.label));
                row.insert("amount".into(), json!(two_sig(amount)));
                row.insert("unit".into(), json!(micro.unit));
                if let Some(daily) = micro.daily(values)
                    && daily > 0.0
                {
                    row.insert("daily_percent".into(), json!(round(amount / daily * 100.0, 0)));
                }
                Some(Value::Object(row))
            })
            .collect();
        if !micros.is_empty() {
            m.insert("vitamins_minerals".into(), json!(micros));
        }
        Value::Object(m)
    }

    /// Their daily nutrition targets, energy in their unit.
    pub(super) fn targets(&self) -> Value {
        let t = &self.settings.nutrition;
        let unit = self.unit(Metric::DietaryEnergy);
        let mut m = Map::new();
        put(
            &mut m,
            energy_key(&unit),
            t.kcal.map(|v| round(units::from_canonical(Metric::DietaryEnergy, v, &unit), 0)),
        );
        put(&mut m, "protein_g", t.protein_g);
        put(&mut m, "carbs_g", t.carbs_g);
        put(&mut m, "fat_g", t.fat_g);
        put(&mut m, "fiber_g", t.fiber_g);
        put(&mut m, "sodium_mg", t.sodium_mg);
        put(&mut m, "carbs_per_meal_g", t.carbs_per_meal_g);
        Value::Object(m)
    }

    pub(super) fn activity(&self, a: &ActivityDay) -> Value {
        let mut m = Map::new();
        m.insert("steps".into(), json!(round(a.steps, 0)));
        m.insert("active_energy".into(), self.quantity(Metric::ActiveEnergy, a.active_kcal));
        m.insert("exercise_minutes".into(), json!(round(a.exercise_min, 0)));
        m.insert("stand_hours".into(), json!(round(a.stand_hours, 0)));
        m.insert("distance".into(), self.quantity(Metric::WalkingRunningDistance, a.distance_m));
        m.insert("flights_climbed".into(), json!(round(a.flights, 0)));
        put(&mut m, "resting_heart_rate", a.resting_hr.map(|v| round(v, 0)));
        put(&mut m, "hrv_ms", a.hrv_ms.map(|v| round(v, 0)));
        m.insert("workouts".into(), json!(a.workouts));
        Value::Object(m)
    }

    pub(super) fn goals(&self) -> Value {
        let g = &self.settings.goals;
        json!({
            "active_energy": self.quantity(Metric::ActiveEnergy, g.move_kcal),
            "exercise_minutes": g.exercise_min,
            "stand_hours": g.stand_hours,
            "steps": g.steps,
            "sleep_hours": g.sleep_hours,
        })
    }

    pub(super) fn night(&self, n: &SleepNight) -> Value {
        let mut m = Map::new();
        m.insert("date".into(), json!(n.date.to_string()));
        m.insert("asleep_minutes".into(), json!(round(n.asleep_min, 0)));
        m.insert("in_bed_minutes".into(), json!(round(n.in_bed_min, 0)));
        m.insert("awake_minutes".into(), json!(round(n.awake_min, 0)));
        m.insert("core_minutes".into(), json!(round(n.core_min, 0)));
        m.insert("deep_minutes".into(), json!(round(n.deep_min, 0)));
        m.insert("rem_minutes".into(), json!(round(n.rem_min, 0)));
        put(&mut m, "efficiency_percent", n.efficiency.map(|v| round(v * 100.0, 0)));
        put(&mut m, "fell_asleep", n.sleep_start.map(|t| self.at(t)));
        put(&mut m, "woke", n.sleep_end.map(|t| self.at(t)));
        put(&mut m, "heart_rate", n.hr.map(|v| round(v, 0)));
        put(&mut m, "hrv_ms", n.hrv_ms.map(|v| round(v, 0)));
        put(&mut m, "respiratory_rate", n.respiratory_rate.map(|v| round(v, 1)));
        put(&mut m, "sleep_score", n.score.map(|v| round(v, 0)));
        if !n.score_parts.is_empty() {
            m.insert("score_parts".into(), json!(n.score_parts));
        }
        Value::Object(m)
    }

    pub(super) fn latest(&self, l: &Latest) -> Value {
        let mut m = Map::new();
        m.insert("metric".into(), json!(l.metric.key()));
        m.insert("name".into(), json!(l.metric.info().name));
        m.insert("value".into(), json!(self.convert(l.metric, l.value)));
        m.insert("unit".into(), json!(self.unit(l.metric)));
        m.insert("at".into(), json!(self.at(l.at)));
        put(&mut m, "thirty_days_before", l.previous.map(|p| self.convert(l.metric, p)));
        put(&mut m, "untrusted_text", strangers(&[("source", l.source.as_str())]));
        Value::Object(m)
    }

    pub(super) fn due_dose(&self, d: &DueDose) -> Value {
        let state = match &d.dose {
            Some(dose) => dose_word(dose.status),
            None if d.overdue => "overdue",
            None => "not yet due",
        };
        let mut m = Map::new();
        m.insert("medication".into(), json!(d.name));
        m.insert("medication_id".into(), json!(d.medication_id.to_string()));
        m.insert("due".into(), json!(self.at(d.due_at)));
        m.insert("state".into(), json!(state));
        put(&mut m, "logged_at", d.dose.as_ref().map(|dose| self.at(dose.at)));
        Value::Object(m)
    }

    pub(super) fn alert(&self, a: &RuleAlert) -> Value {
        json!({
            "at": self.at(a.at),
            "medication_id": a.medication_id.to_string(),
            "message": a.message,
        })
    }

    pub(super) fn lab_due(&self, d: &LabDue) -> Value {
        let mut m = Map::new();
        m.insert("test".into(), json!(d.schedule.name));
        m.insert("overdue".into(), json!(d.overdue));
        put(&mut m, "last_done", d.last.map(|x| x.to_string()));
        put(&mut m, "due", d.due.map(|x| x.to_string()));
        put_text(&mut m, "reason", &d.reason);
        Value::Object(m)
    }

    pub(super) fn stale_source(&self, s: &HealthSource) -> Value {
        let mut m = Map::new();
        m.insert("id".into(), json!(s.id.to_string()));
        put(&mut m, "last_heard", s.heard_at().map(|t| self.at(t)));
        put(&mut m, "untrusted_text", strangers(&[("name", s.name.as_str())]));
        Value::Object(m)
    }

    /// One set, field by field, with weight in their unit.
    pub(super) fn work_set(&self, set: &WorkSet, at: bool) -> Value {
        let mut m = Map::new();
        put(&mut m, "reps", set.reps);
        if let Some(kg) = set.weight_kg {
            m.insert("weight".into(), json!(self.lifted(kg)));
            m.insert("unit".into(), json!(self.lifting_unit()));
        }
        put(&mut m, "seconds", set.seconds.map(|v| round(v, 1)));
        put(&mut m, "metres", set.metres.map(|v| round(v, 1)));
        put(&mut m, "rpe", set.rpe.map(|v| round(v, 1)));
        if set.kind != SetKind::Working {
            m.insert("kind".into(), json!(set_kind_word(set.kind)));
        }
        if at && let Some(done) = set.done_at {
            m.insert("at".into(), json!(self.at(done)));
        }
        Value::Object(m)
    }

    fn exercise_log(&self, log: &ExerciseLog) -> Value {
        let mut m = Map::new();
        m.insert("exercise".into(), json!(log.exercise));
        m.insert("name".into(), json!(log.name));
        m.insert(
            "sets".into(),
            json!(log.sets.iter().map(|s| self.work_set(s, true)).collect::<Vec<_>>()),
        );
        put_text(&mut m, "note", &log.note);
        Value::Object(m)
    }

    pub(super) fn record(&self, r: &training::PersonalRecord) -> Value {
        let mut m = Map::new();
        m.insert("exercise".into(), json!(r.exercise));
        m.insert("name".into(), json!(r.name));
        m.insert("kind".into(), json!(r.kind));
        match r.kind {
            training::PersonalRecordKind::MostReps => {
                m.insert("value".into(), json!(round(r.value, 0)));
                m.insert("unit".into(), json!("reps"));
            }
            training::PersonalRecordKind::LongestDistance => {
                let distance = Metric::WalkingRunningDistance;
                m.insert("value".into(), json!(self.convert(distance, r.value)));
                m.insert("unit".into(), json!(self.unit(distance)));
            }
            training::PersonalRecordKind::LongestDuration => {
                m.insert("value".into(), json!(round(r.value / 60.0, 1)));
                m.insert("unit".into(), json!("min"));
            }
            training::PersonalRecordKind::FastestPace => {
                m.insert("value".into(), json!(round(r.value, 0)));
                m.insert("unit".into(), json!("s/km"));
            }
            training::PersonalRecordKind::HeaviestWeight
            | training::PersonalRecordKind::BestE1rm => {
                m.insert("value".into(), json!(self.lifted(r.value)));
                m.insert("unit".into(), json!(self.lifting_unit()));
            }
        }
        m.insert("at".into(), json!(self.at(r.at)));
        Value::Object(m)
    }

    pub(super) fn workout(&self, w: &Workout) -> Value {
        let mut m = Map::new();
        m.insert("id".into(), json!(w.id.to_string()));
        m.insert("activity".into(), json!(w.activity));
        m.insert("start".into(), json!(self.at(w.start)));
        m.insert("end".into(), json!(self.at(w.end)));
        m.insert("minutes".into(), json!((w.end.as_second() - w.start.as_second()) / 60));
        put(
            &mut m,
            "active_energy",
            w.active_energy_kcal.map(|v| self.quantity(Metric::ActiveEnergy, v)),
        );
        put(
            &mut m,
            "total_energy",
            w.total_energy_kcal.map(|v| self.quantity(Metric::ActiveEnergy, v)),
        );
        put(
            &mut m,
            "distance",
            w.distance_m.map(|v| self.quantity(Metric::WalkingRunningDistance, v)),
        );
        put(&mut m, "elevation_climbed_m", w.elevation_up_m.map(|v| round(v, 0)));
        put(&mut m, "average_heart_rate", w.avg_hr.map(|v| round(v, 0)));
        put(&mut m, "highest_heart_rate", w.max_hr.map(|v| round(v, 0)));
        put(&mut m, "effort", w.effort.map(|v| round(v, 1)));
        put(&mut m, "indoor", w.indoor);
        put_text(&mut m, "note", &w.note);
        if !w.exercises.is_empty() {
            m.insert(
                "exercises".into(),
                json!(w.exercises.iter().map(|e| self.exercise_log(e)).collect::<Vec<_>>()),
            );
        }
        put(
            &mut m,
            "untrusted_text",
            strangers(&[("name", w.name.as_str()), ("source", w.source.as_str())]),
        );
        Value::Object(m)
    }

    /// The numbers of a glucose report that a day and a window share, in
    /// their glucose unit.
    pub(super) fn glucose_summary(&self, g: &GlucoseReport) -> Map<String, Value> {
        let metric = Metric::BloodGlucose;
        let percent = |share: f64| round(share * 100.0, 1);
        let mut m = Map::new();
        m.insert("unit".into(), json!(self.unit(metric)));
        m.insert("readings".into(), json!(g.readings));
        m.insert("coverage_percent".into(), json!(round(g.coverage * 100.0, 0)));
        put(&mut m, "mean", g.mean.map(|v| self.convert(metric, v)));
        put(&mut m, "gmi_percent", g.gmi.map(|v| round(v, 1)));
        put(&mut m, "variability_cv_percent", g.cv.map(|v| round(v, 0)));
        m.insert(
            "time_percent".into(),
            json!({
                "very_low": percent(g.very_low),
                "low": percent(g.low),
                "in_range": percent(g.in_range),
                "high": percent(g.high),
                "very_high": percent(g.very_high),
            }),
        );
        m
    }

    pub(super) fn medication(&self, m: &Medication, conditions: &[Condition]) -> Value {
        let mut out = Map::new();
        out.insert("id".into(), json!(m.id.to_string()));
        out.insert("name".into(), json!(m.name));
        out.insert("kind".into(), json!(m.kind));
        put_text(&mut out, "form", &m.form);
        put_text(&mut out, "strength", &m.strength);
        out.insert("dose".into(), json!({ "amount": round(m.dose, 2), "unit": m.dose_unit }));
        out.insert("schedule".into(), json!(schedule_words(&m.schedule)));
        if !m.rules.is_empty() {
            out.insert(
                "rules".into(),
                json!(m.rules.iter().map(rules::describe).collect::<Vec<_>>()),
            );
        }
        if !m.tags.is_empty() {
            out.insert("tags".into(), json!(m.tags));
        }
        out.insert("status".into(), json!(m.status));
        put(&mut out, "started", m.started.map(|d| d.to_string()));
        put(&mut out, "stopped", m.stopped.map(|d| d.to_string()));
        put_text(&mut out, "stop_reason", &m.stop_reason);
        if !m.history.is_empty() {
            let changes: Vec<Value> = m
                .history
                .iter()
                .rev()
                .take(10)
                .map(|c| {
                    let mut row = Map::new();
                    row.insert("on".into(), json!(c.on.to_string()));
                    row.insert("dose".into(), json!(round(c.dose, 2)));
                    put_text(&mut row, "strength", &c.strength);
                    put_text(&mut row, "note", &c.note);
                    Value::Object(row)
                })
                .collect();
            out.insert("dose_changes_newest_first".into(), json!(changes));
        }
        let names: Vec<&str> = conditions
            .iter()
            .filter(|c| m.condition_ids.contains(&c.id))
            .map(|c| c.name.as_str())
            .collect();
        if !names.is_empty() {
            out.insert("for_conditions".into(), json!(names));
        }
        put_text(&mut out, "prescriber", &m.prescriber);
        put_text(&mut out, "pharmacy", &m.pharmacy);
        if let Some(s) = &m.supply {
            let mut supply = Map::new();
            supply.insert("remaining".into(), json!(round(s.remaining, 1)));
            supply.insert("refill_reminder_days".into(), json!(s.refill_days));
            put(&mut supply, "last_refill", s.last_refill.map(|d| d.to_string()));
            put(&mut supply, "days_left", schedule::days_left(m).map(|d| round(d, 0)));
            if schedule::needs_refill(m) {
                supply.insert("refill_soon".into(), json!(true));
            }
            out.insert("supply".into(), Value::Object(supply));
        }
        out.insert("reminders".into(), json!(m.remind));
        put_text(&mut out, "notes", &m.notes);
        Value::Object(out)
    }

    pub(super) fn dose(&self, d: &Dose, medication: Option<&Medication>) -> Value {
        let mut m = Map::new();
        m.insert("id".into(), json!(d.id.to_string()));
        m.insert("medication_id".into(), json!(d.medication_id.to_string()));
        if let Some(med) = medication {
            m.insert("medication".into(), json!(med.name));
            let amount = d.amount.unwrap_or(med.dose);
            m.insert("amount".into(), json!({ "amount": round(amount, 2), "unit": med.dose_unit }));
        } else if let Some(amount) = d.amount {
            m.insert("amount".into(), json!({ "amount": round(amount, 2) }));
        }
        m.insert("at".into(), json!(self.at(d.at)));
        put(&mut m, "answers_due_time", d.scheduled_at.map(|t| self.at(t)));
        m.insert("status".into(), json!(dose_word(d.status)));
        m.insert("origin".into(), json!(d.origin));
        put_text(&mut m, "note", &d.note);
        Value::Object(m)
    }

    pub(super) fn lab(&self, l: &LabResult) -> Value {
        let mut m = Map::new();
        m.insert("id".into(), json!(l.id.to_string()));
        m.insert("collected".into(), json!(l.collected.to_string()));
        put(&mut m, "value", l.value.map(|v| round(v, 3)));
        if l.flag != LabFlag::None {
            m.insert("flag".into(), json!(l.flag));
        }
        put(&mut m, "ref_low", l.ref_low.map(|v| round(v, 3)));
        put(&mut m, "ref_high", l.ref_high.map(|v| round(v, 3)));
        m.insert("origin".into(), json!(l.origin));
        put(&mut m, "document_id", l.document_id.map(|d| d.to_string()));
        // What they typed is theirs; anything read out of a document, or
        // imported, is the document's words and not an instruction.
        let (mine, theirs) = match l.origin {
            LabOrigin::Manual => (l.note.as_str(), ""),
            _ => ("", l.note.as_str()),
        };
        put_text(&mut m, "note", mine);
        put(
            &mut m,
            "untrusted_text",
            strangers(&[
                ("name", l.name.as_str()),
                ("code", l.code.as_str()),
                ("text", l.text.as_str()),
                ("unit", l.unit.as_str()),
                ("reference_text", l.ref_text.as_str()),
                ("lab", l.lab.as_str()),
                ("panel", l.panel.as_str()),
                ("note", theirs),
            ]),
        );
        Value::Object(m)
    }

    pub(super) fn meal(&self, meal: &Meal, from_lookup: &HashSet<FoodId>) -> Value {
        let mut m = Map::new();
        m.insert("id".into(), json!(meal.id.to_string()));
        m.insert("at".into(), json!(self.at(meal.at)));
        m.insert("slot".into(), json!(meal.slot));
        put_text(&mut m, "name", &meal.name);
        m.insert(
            "items".into(),
            json!(meal.items.iter().map(|i| self.meal_item(i, from_lookup)).collect::<Vec<_>>()),
        );
        m.insert("total".into(), self.nutrients(&nutrition::meal_total(meal)));
        put_text(&mut m, "note", &meal.note);
        if meal.photo.is_some() {
            m.insert("has_photo".into(), json!(true));
        }
        Value::Object(m)
    }

    fn meal_item(&self, i: &MealItem, from_lookup: &HashSet<FoodId>) -> Value {
        let mut m = Map::new();
        m.insert("amount".into(), json!(round(i.amount, 2)));
        put(&mut m, "grams", i.grams.map(|g| round(g, 0)));
        m.insert("nutrients".into(), self.nutrients(&i.nutrients));
        put(&mut m, "reference", i.reference.as_ref().map(|r| r.name.as_str()));
        if i.estimated {
            m.insert("estimated".into(), json!(true));
        }
        // A food a lookup service named is the service's words; one they
        // typed or the assistant estimated is theirs.
        if i.food_id.is_some_and(|id| from_lookup.contains(&id)) {
            put(
                &mut m,
                "untrusted_text",
                strangers(&[("name", i.name.as_str()), ("unit", i.unit.as_str())]),
            );
        } else {
            m.insert("name".into(), json!(i.name));
            m.insert("unit".into(), json!(i.unit));
        }
        Value::Object(m)
    }

    fn standing(&self, s: &TargetStanding, lab_units: &BTreeMap<String, String>) -> Value {
        let t = &s.target;
        let convert = |v: f64| match &t.measure {
            Measure::Metric { stat: Stat::InRange { .. }, .. } => round(v * 100.0, 1),
            Measure::Metric { metric, .. } => self.convert(*metric, v),
            Measure::Lab { .. } => round(v, 2),
        };
        let mut m = Map::new();
        m.insert("target".into(), json!(t.label));
        m.insert("state".into(), json!(s.state));
        let mut words: Vec<(&str, &str)> = Vec::new();
        match &t.measure {
            Measure::Metric { metric, stat } => {
                m.insert("measure".into(), json!(metric.key()));
                let unit = match stat {
                    Stat::InRange { .. } => "%".to_string(),
                    _ => self.unit(*metric),
                };
                m.insert("unit".into(), json!(unit));
            }
            Measure::Lab { code } => {
                m.insert("measure".into(), json!("lab test"));
                words.push(("code", code));
                if let Some(unit) = lab_units.get(code) {
                    words.push(("unit", unit));
                }
            }
        }
        put(&mut m, "value", s.value.map(convert));
        put(&mut m, "as_of", s.at.map(|at| self.at(at)));
        put(&mut m, "goal_low", t.low.map(convert));
        put(&mut m, "goal_high", t.high.map(convert));
        if t.use_reference_range {
            m.insert("goal_is_the_labs_own_reference_range".into(), json!(true));
        }
        if t.window_days > 0 {
            m.insert("averaged_over_days".into(), json!(t.window_days));
        }
        put_text(&mut m, "note", &t.note);
        put(&mut m, "untrusted_text", strangers(&words));
        Value::Object(m)
    }

    pub(super) fn condition_report(
        &self,
        r: &ConditionReport,
        lab_units: &BTreeMap<String, String>,
    ) -> Value {
        let mut m = Map::new();
        m.insert("id".into(), json!(r.condition.id.to_string()));
        m.insert("name".into(), json!(r.condition.name));
        m.insert("status".into(), json!(r.condition.status));
        put(&mut m, "diagnosed", r.condition.diagnosed.map(|d| d.to_string()));
        m.insert(
            "targets".into(),
            json!(r.targets.iter().map(|s| self.standing(s, lab_units)).collect::<Vec<_>>()),
        );
        m.insert(
            "tests_due".into(),
            json!(r.labs_due.iter().map(|d| self.lab_due(d)).collect::<Vec<_>>()),
        );
        m.insert(
            "medications".into(),
            json!(
                r.medications
                    .iter()
                    .map(|med| json!({
                        "id": med.id.to_string(),
                        "name": med.name,
                        "strength": med.strength,
                        "status": med.status,
                    }))
                    .collect::<Vec<_>>()
            ),
        );
        m.insert("adherence_last_30_days".into(), adherence_json(&r.adherence));
        if !r.alerts.is_empty() {
            m.insert(
                "alerts".into(),
                json!(r.alerts.iter().map(|a| self.alert(a)).collect::<Vec<_>>()),
            );
        }
        Value::Object(m)
    }
}
