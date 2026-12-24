//! Reading arguments and shaping answers, for reads and writes alike.

use super::super::{Args, ToolContext, Window, one_of};
use super::*;
use jatayu_core::error::{Error, Result};
use jatayu_core::health::{
    Adherence, Allergy, Condition, DoseStatus, FoodSource, Meal, MealSlot, MedSchedule, Medication,
    Metric, SetKind,
};
use jatayu_core::id::{FoodId, MedicationId};
use jatayu_core::text::one_line_ellipsized;
use jiff::Timestamp;
use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashSet};

// ---- small helpers --------------------------------------------------------------

/// `value` to two significant figures: a microgram of selenium in a portion
/// still shows, and no more is known.
pub(super) fn two_sig(value: f64) -> f64 {
    if !value.is_finite() || value == 0.0 {
        return value;
    }
    let magnitude = value.abs().log10().floor() as i32;
    let scale = 10f64.powi(1 - magnitude);
    (value * scale).round() / scale
}

/// `value` to `places` decimal places, so a model never reads 0.1 + 0.2.
pub(super) fn round(value: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    (value * scale).round() / scale
}

/// What a nutrient set's energy is called in their unit.
pub(super) fn energy_key(unit: &str) -> &'static str {
    if unit.eq_ignore_ascii_case("kj") { "kj" } else { "kcal" }
}

/// Add `value` under `key` when there is one.
pub(super) fn put(m: &mut Map<String, Value>, key: &str, value: Option<impl Into<Value>>) {
    if let Some(v) = value {
        m.insert(key.to_string(), v.into());
    }
}

/// Add `words` under `key` when they say anything.
pub(super) fn put_text(m: &mut Map<String, Value>, key: &str, words: &str) {
    let words = words.trim();
    if !words.is_empty() {
        m.insert(key.to_string(), json!(words));
    }
}

/// A row's `untrusted_text`: each of these that says anything, capped and on
/// one line. `None` when none does.
pub(super) fn strangers(words: &[(&str, &str)]) -> Option<Value> {
    let mut m = Map::new();
    for (key, text) in words {
        if !text.trim().is_empty() {
            m.insert((*key).to_string(), json!(one_line_ellipsized(text, WORDS_CAP)));
        }
    }
    (!m.is_empty()).then_some(Value::Object(m))
}

/// A set's kind in a word.
pub(super) fn set_kind_word(kind: SetKind) -> &'static str {
    match kind {
        SetKind::Working => "working",
        SetKind::Warmup => "warmup",
        SetKind::Drop => "drop",
        SetKind::Failure => "failure",
    }
}

/// A dose's state in a word.
pub(super) fn dose_word(status: DoseStatus) -> &'static str {
    match status {
        DoseStatus::Taken => "taken",
        DoseStatus::Skipped => "skipped",
        DoseStatus::Missed => "missed",
    }
}

fn weekday_word(day: u8) -> &'static str {
    match day {
        1 => "Mon",
        2 => "Tue",
        3 => "Wed",
        4 => "Thu",
        5 => "Fri",
        6 => "Sat",
        7 => "Sun",
        _ => "?",
    }
}

/// A medication's schedule in words: "daily at 08:00, 20:00".
pub(super) fn schedule_words(schedule: &MedSchedule) -> String {
    let at = |times: &[Time]| {
        if times.is_empty() {
            "no set time".to_string()
        } else {
            times.iter().map(|t| t.strftime("%H:%M").to_string()).collect::<Vec<_>>().join(", ")
        }
    };
    match schedule {
        MedSchedule::Daily { times } => format!("daily at {}", at(times)),
        MedSchedule::Weekly { days, times } => {
            let days: Vec<&str> = days.iter().map(|d| weekday_word(*d)).collect();
            format!("{} at {}", days.join(", "), at(times))
        }
        MedSchedule::EveryNDays { n, from, times } => {
            format!("every {n} days from {from} at {}", at(times))
        }
        MedSchedule::AsNeeded => "as needed".to_string(),
    }
}

pub(super) fn adherence_json(a: &Adherence) -> Value {
    let mut m = Map::new();
    m.insert("due".into(), json!(a.due));
    m.insert("taken".into(), json!(a.taken));
    m.insert("skipped".into(), json!(a.skipped));
    m.insert("missed".into(), json!(a.missed));
    m.insert("taken_on_time".into(), json!(a.on_time));
    if a.due > 0 {
        m.insert(
            "taken_percent".into(),
            json!(round(f64::from(a.taken) * 100.0 / f64::from(a.due), 0)),
        );
    }
    Value::Object(m)
}

pub(super) fn allergy_json(a: &Allergy) -> Value {
    let mut m = Map::new();
    m.insert("substance".into(), json!(a.substance));
    m.insert("kind".into(), json!(a.kind));
    put_text(&mut m, "reaction", &a.reaction);
    m.insert("severity".into(), json!(a.severity));
    put(&mut m, "noted", a.noted.map(|d| d.to_string()));
    put_text(&mut m, "notes", &a.notes);
    Value::Object(m)
}

/// Every `n`th of `items`, so that no more than `most` remain: the shape of a
/// curve without every point of it.
pub(super) fn thinned<T: Clone>(items: &[T], most: usize) -> Vec<T> {
    if items.len() <= most {
        return items.to_vec();
    }
    items.iter().step_by(items.len().div_ceil(most)).cloned().collect()
}

pub(super) fn metric_schema(desc: &str) -> Value {
    let keys: Vec<&str> = Metric::ALL.iter().map(|m| m.key()).collect();
    one_of(desc, &keys)
}

/// The metric `key` names, as its catalogue key (`resting_heart_rate`), with
/// spaces and dashes forgiven.
pub(super) fn metric_arg(args: &Args<'_>, key: &str) -> Result<Metric> {
    let raw = args.str(key)?;
    let wanted = raw.trim().to_lowercase().replace([' ', '-'], "_");
    Metric::from_key(&wanted).ok_or_else(|| {
        let keys: Vec<&str> = Metric::ALL.iter().map(|m| m.key()).collect();
        args.bad(format!("`{key}` must be one of {}, got {raw:?}", keys.join(", ")))
    })
}

/// A moment the model named: an RFC 3339 instant (`2026-09-08T07:30:00Z`, or
/// with an offset), or a date and time in the person's own zone
/// (`2026-09-08 07:30`), or a date alone, which is the start of that day.
pub(super) fn opt_moment(args: &Args<'_>, key: &str, zone: &TimeZone) -> Result<Option<Timestamp>> {
    let Some(raw) = args.opt_str(key) else { return Ok(None) };
    let raw = raw.trim();
    let bad = || {
        args.bad(format!(
            "`{key}` must be a date and time like 2026-09-08 07:30 in their time zone, got {raw:?}"
        ))
    };
    let mut joined = raw.replacen(' ', "T", 1);
    // Minutes without seconds is how a person says it and how this tool
    // answers; the parser wants the seconds.
    if let Some((_, time)) = joined.split_once('T')
        && time.matches(':').count() == 1
        && !time.contains(['Z', 'z', '+', '-'])
    {
        joined.push_str(":00");
    }
    if let Ok(at) = joined.parse::<Timestamp>() {
        return Ok(Some(at));
    }
    if let Ok(local) = joined.parse::<jiff::civil::DateTime>() {
        return local.to_zoned(zone.clone()).map(|z| Some(z.timestamp())).map_err(|_| bad());
    }
    match raw.parse::<Date>() {
        Ok(date) => start_of(date, zone).map(Some),
        Err(_) => Err(bad()),
    }
}

fn out_of_range(e: jiff::Error) -> Error {
    Error::Invalid(format!("that date is out of range: {e}"))
}

/// The first instant of `date` in `zone`.
fn start_of(date: Date, zone: &TimeZone) -> Result<Timestamp> {
    date.at(0, 0, 0, 0).to_zoned(zone.clone()).map(|z| z.timestamp()).map_err(out_of_range)
}

/// The instants the local days `from..=to` cover: the start of `from` up to
/// the start of the day after `to`.
pub(super) fn instants(from: Date, to: Date, zone: &TimeZone) -> Result<(Timestamp, Timestamp)> {
    let after = to.tomorrow().map_err(out_of_range)?;
    Ok((start_of(from, zone)?, start_of(after, zone)?))
}

/// The `from`/`to` window, refused when it is longer than `max_days`.
pub(super) fn bounded(
    ctx: &ToolContext<'_>,
    args: &Args<'_>,
    back: u32,
    max_days: i64,
) -> Result<(Date, Date)> {
    let (from, to) = args.window(ctx, Window::Back(back))?;
    let days = i64::from((to - from).get_days()) + 1;
    if days > max_days {
        return Err(args.bad(format!("the window is {days} days; at most {max_days}")));
    }
    Ok((from, to))
}

/// Refuse a time that cannot be what was meant: further ahead than
/// `ahead_secs`, or further back than `back_days`.
pub(super) fn within(
    args: &Args<'_>,
    at: Timestamp,
    now: Timestamp,
    back_days: i64,
    ahead_secs: i64,
) -> Result<()> {
    let secs = at.as_second() - now.as_second();
    if secs > ahead_secs {
        return Err(args.bad("`at` is in the future"));
    }
    if secs < -back_days * 86_400 {
        return Err(args.bad(format!(
            "`at` is more than {back_days} days ago; older entries are for them to add in Health"
        )));
    }
    Ok(())
}

/// The slot a meal at local `hour` most likely was.
pub(super) fn slot_at(hour: i8) -> MealSlot {
    match hour {
        4..=10 => MealSlot::Breakfast,
        11..=14 => MealSlot::Lunch,
        17..=21 => MealSlot::Dinner,
        _ => MealSlot::Snack,
    }
}

// ---- finding things -------------------------------------------------------------

/// The medication `raw` names: an id, or a name -- exact first, else a name
/// holding it. Refused when it names none or several, with a way to tell.
pub(super) fn find_medication(
    ctx: &ToolContext<'_>,
    args: &Args<'_>,
    raw: &str,
) -> Result<Medication> {
    let all = ctx.vault.list_medications()?;
    let raw = raw.trim();
    if let Ok(id) = raw.parse::<MedicationId>() {
        return all.into_iter().find(|m| m.id == id).ok_or_else(|| {
            args.bad(format!(
                "no medication with id {id}. Call list_medications and use an id from it."
            ))
        });
    }
    let wanted = raw.to_lowercase();
    let exact: Vec<&Medication> =
        all.iter().filter(|m| m.name.trim().to_lowercase() == wanted).collect();
    let found: Vec<&Medication> = if exact.is_empty() {
        all.iter().filter(|m| m.name.to_lowercase().contains(&wanted)).collect()
    } else {
        exact
    };
    match found.as_slice() {
        [one] => Ok((*one).clone()),
        [] => {
            let names: Vec<&str> = all.iter().map(|m| m.name.as_str()).collect();
            Err(args.bad(format!(
                "no medication called {raw:?}. Their medications are: {}",
                if names.is_empty() { "none yet".to_string() } else { names.join(", ") }
            )))
        }
        several => {
            let listed: Vec<String> =
                several.iter().map(|m| format!("{} (id {})", m.name, m.id)).collect();
            Err(args.bad(format!(
                "{raw:?} matches more than one medication: {}. Use an id.",
                listed.join(", ")
            )))
        }
    }
}

/// The condition `raw` names, as [`find_medication`] finds a medication.
pub(super) fn find_condition(
    ctx: &ToolContext<'_>,
    args: &Args<'_>,
    raw: &str,
) -> Result<Condition> {
    let all = ctx.vault.list_conditions()?;
    let raw = raw.trim();
    if let Ok(id) = raw.parse::<jatayu_core::id::ConditionId>() {
        return all.into_iter().find(|c| c.id == id).ok_or_else(|| {
            args.bad(format!(
                "no condition with id {id}. Call list_conditions and use an id from it."
            ))
        });
    }
    let wanted = raw.to_lowercase();
    let exact: Vec<&Condition> =
        all.iter().filter(|c| c.name.trim().to_lowercase() == wanted).collect();
    let found: Vec<&Condition> = if exact.is_empty() {
        all.iter().filter(|c| c.name.to_lowercase().contains(&wanted)).collect()
    } else {
        exact
    };
    match found.as_slice() {
        [one] => Ok((*one).clone()),
        [] => Err(args.bad(format!("no condition called {raw:?}. Call list_conditions."))),
        several => {
            let listed: Vec<String> =
                several.iter().map(|c| format!("{} (id {})", c.name, c.id)).collect();
            Err(args.bad(format!(
                "{raw:?} matches more than one condition: {}. Use an id.",
                listed.join(", ")
            )))
        }
    }
}

/// The unit each test's latest result is in, by code: what a lab target's
/// number is measured in.
pub(super) fn lab_units(ctx: &ToolContext<'_>) -> Result<BTreeMap<String, String>> {
    let mut labs = ctx.vault.list_labs(None)?;
    labs.sort_by_key(|l| l.collected);
    Ok(labs
        .into_iter()
        .filter(|l| !l.code.is_empty() && !l.unit.is_empty())
        .map(|l| (l.code, l.unit))
        .collect())
}

/// Of the foods these meals name, the ones that came from a lookup service
/// rather than from the person -- read only when there is a food to ask about.
pub(super) fn lookup_foods(ctx: &ToolContext<'_>, meals: &[Meal]) -> Result<HashSet<FoodId>> {
    if !meals.iter().any(|m| m.items.iter().any(|i| i.food_id.is_some())) {
        return Ok(HashSet::new());
    }
    Ok(ctx
        .vault
        .list_foods("")?
        .into_iter()
        .filter(|f| !matches!(f.source, FoodSource::Own | FoodSource::Estimate))
        .map(|f| f.id)
        .collect())
}

#[cfg(test)]
mod tests {

    use super::*;

    fn zone() -> TimeZone {
        TimeZone::get("America/Los_Angeles").unwrap()
    }

    #[test]
    fn a_moment_is_an_instant_or_a_local_time_or_a_day() {
        let at = |raw: &str| {
            let v = json!({ "at": raw });
            opt_moment(&Args::new("health_readings", &v), "at", &zone())
        };
        let utc: Timestamp = "2026-09-08T14:30:00Z".parse().unwrap();
        assert_eq!(at("2026-09-08T14:30:00Z").unwrap(), Some(utc), "an instant is itself");
        assert_eq!(at("2026-09-08 07:30").unwrap(), Some(utc), "local, to the minute");
        assert_eq!(at("2026-09-08T07:30").unwrap(), Some(utc), "with a T as well");
        assert_eq!(at("2026-09-08 07:30:00").unwrap(), Some(utc), "or to the second");
        assert_eq!(
            at("2026-09-08").unwrap(),
            Some("2026-09-08T07:00:00Z".parse().unwrap()),
            "a day alone is the start of it"
        );
        let v = json!({});
        assert_eq!(opt_moment(&Args::new("t", &v), "at", &zone()).unwrap(), None);
        let err = at("next friday").unwrap_err().to_string();
        assert!(err.contains("2026-09-08 07:30") && err.contains("next friday"), "{err}");
    }

    #[test]
    fn words_from_a_stranger_are_cut_on_a_character_and_kept_on_one_line() {
        let marked = strangers(&[("name", " TSH \n panel"), ("code", "  "), ("unit", "")]).unwrap();
        assert_eq!(marked, json!({ "name": "TSH panel" }), "blank words are not there at all");
        assert!(strangers(&[("name", " ")]).is_none());
    }

    #[test]
    fn a_schedule_is_said_in_words() {
        let t = |h: i8| Time::constant(h, 0, 0, 0);
        assert_eq!(
            schedule_words(&MedSchedule::Daily { times: vec![t(8), t(20)] }),
            "daily at 08:00, 20:00"
        );
        assert_eq!(
            schedule_words(&MedSchedule::Weekly { days: vec![1, 4], times: vec![t(9)] }),
            "Mon, Thu at 09:00"
        );
        assert_eq!(schedule_words(&MedSchedule::AsNeeded), "as needed");
        assert_eq!(
            schedule_words(&MedSchedule::EveryNDays {
                n: 3,
                from: Date::constant(2026, 9, 1),
                times: vec![t(7)],
            }),
            "every 3 days from 2026-09-01 at 07:00"
        );
        assert_eq!(schedule_words(&MedSchedule::Daily { times: vec![] }), "daily at no set time");
    }

    #[test]
    fn a_meal_without_a_slot_is_filed_by_the_hour() {
        assert_eq!(slot_at(7), MealSlot::Breakfast);
        assert_eq!(slot_at(12), MealSlot::Lunch);
        assert_eq!(slot_at(19), MealSlot::Dinner);
        assert_eq!(slot_at(23), MealSlot::Snack);
        assert_eq!(slot_at(3), MealSlot::Snack);
    }

    #[test]
    fn a_long_curve_is_thinned_to_its_shape_and_a_short_one_is_whole() {
        let points: Vec<u32> = (0..100).collect();
        let thin = thinned(&points, 24);
        assert!(thin.len() <= 24, "{}", thin.len());
        assert_eq!(thin[0], 0, "it starts where the curve does");
        assert_eq!(thinned(&points[..10], 24), points[..10].to_vec());
    }

    #[test]
    fn numbers_are_rounded_so_nobody_reads_float_noise() {
        assert_eq!(round(0.1 + 0.2, 2), 0.3);
        assert_eq!(round(81.449_999, 1), 81.4);
        assert_eq!(round(5400.4, 0), 5400.0);
        assert_eq!(energy_key("kJ"), "kj");
        assert_eq!(energy_key("kcal"), "kcal");
    }
}
