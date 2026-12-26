//! The arguments of the writing tools, and what each does.

use super::super::{Args, ToolContext, done, one_line, truncate_chars};
use super::*;
use jatayu_core::error::Result;
use jatayu_core::files::{FileOrigin, ImportOptions};
use jatayu_core::health::{
    Activity, BodyCheckin, BodyFatFrom, BodyRegion, CheckinPhoto, CheckinSource, Dose, DoseOrigin,
    DoseStatus, EntryKind, ExerciseLog, HealthEntry, LabFlag, LabOrigin, LabResult,
    MAX_BODY_FAT_PCT, MIN_BODY_FAT_PCT, ManualReading, Meal, MealItem, MealSlot, Metric, Nutrients,
    OwnExercise, PhotoView, SetKind, Side, SizeGroup, WorkSet, Workout, carry_forward, estimate,
    nutrition, schedule, training, units,
};
use jatayu_core::id::{
    BodyCheckinId, DoseId, FileId, HealthEntryId, LabResultId, MealId, WorkoutId,
};
use jatayu_core::model::MediaKind;
use jiff::{SignedDuration, Timestamp};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashSet};

// ---- writes -----------------------------------------------------------------------

/// The `exercises` argument of `log_sets`.
pub(super) fn sets_schema() -> Value {
    let number = |desc: &str| json!({ "type": "number", "description": desc });
    json!({
        "type": "array",
        "description": "The exercises and their sets, one entry per exercise, at most 30.",
        "items": {
            "type": "object",
            "properties": {
                "exercise": {
                    "type": "string",
                    "description": "The exercise, by name or library id.",
                },
                "sets": {
                    "type": "array",
                    "description": "The sets done, in order, at most 200.",
                    "items": {
                        "type": "object",
                        "properties": {
                            "reps": number("Repetitions."),
                            "weight": number(
                                "Weight lifted, in `unit` (or in their own weight unit)."
                            ),
                            "unit": {
                                "type": "string",
                                "enum": ["kg", "lb"],
                                "description": "The weight's unit: kg or lb.",
                            },
                            "seconds": number("Seconds held or done."),
                            "metres": number("Distance in metres."),
                            "rpe": number("Rate of perceived exertion, from 1 to 10."),
                            "warmup": {
                                "type": "boolean",
                                "description": "True for a warm-up set."
                            },
                        },
                        "additionalProperties": false,
                    },
                },
            },
            "required": ["exercise", "sets"],
            "additionalProperties": false,
        },
    })
}

/// The `sizes` argument of `check_in_body`: the nine groups, each optional.
pub(super) fn body_sizes_schema() -> Value {
    let mut properties = Map::new();
    for group in SizeGroup::ALL {
        properties.insert(
            group.key().to_string(),
            json!({
                "type": "number",
                "minimum": -1,
                "maximum": 1,
                "description": format!("{} size from -1 to 1; leave out if unknown.", group.label()),
            }),
        );
    }
    json!({
        "type": "object",
        "description": "The nine size groups, each from -1 to 1; leave out what you cannot see.",
        "properties": properties,
        "additionalProperties": false,
    })
}

/// The `items` argument of `log_meal`.
pub(super) fn meal_items_schema() -> Value {
    let number = |desc: &str| json!({ "type": "number", "description": desc });
    json!({
        "type": "array",
        "description": "What was eaten, one entry per food, at most 30.",
        "items": {
            "type": "object",
            "properties": {
                "name": {
                    "type": "string",
                    "description": "What it is, as they would say it: 'oatmeal', 'two eggs'.",
                },
                "lookup": {
                    "type": "string",
                    "description": "The food as USDA's FNDDS table would name it: the food \
                        first, then its form and how it was cooked -- 'Rice, white, cooked, no \
                        added fat', 'Chicken curry', 'Coffee, Cappuccino', 'Egg, whole, fried'.",
                },
                "doubt": {
                    "type": "string",
                    "description": "What else it might be, or the range its portion could be \
                        in; only when unsure.",
                },
                "grams": number("How much, in grams (millilitres for a drink)."),
                "kcal": number(
                    "Energy in kilocalories, whatever unit they read. Give it with protein_g, \
                     carbs_g and fat_g."
                ),
                "protein_g": number("Protein, in grams."),
                "carbs_g": number("Carbohydrate, in grams."),
                "fat_g": number("Fat, in grams."),
                "fiber_g": number("Fibre, in grams, when known."),
                "sugar_g": number("Sugars, in grams, when known."),
                "sat_fat_g": number("Saturated fat, in grams, when known."),
                "sodium_mg": number("Sodium, in milligrams, when known."),
                "estimated": {
                    "type": "boolean",
                    "description": "True when the nutrients are your own estimate rather than a \
                        label's or a weighed food's.",
                },
            },
            "required": ["name"],
            "additionalProperties": false,
        },
    })
}

/// One number of one meal item: absent is `None`, and anything that is not a
/// plausible amount is refused, naming the item.
fn item_number(
    args: &Args<'_>,
    entry: &Map<String, Value>,
    key: &str,
    n: usize,
    max: f64,
) -> Result<Option<f64>> {
    let value = match entry.get(key) {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Number(x)) => x.as_f64(),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
        Some(_) => None,
    };
    match value {
        Some(v) if v.is_finite() && (0.0..=max).contains(&v) => Ok(Some(v)),
        _ => Err(args.bad(format!("item {}: `{key}` must be a number from 0 to {max}", n + 1))),
    }
}

/// What `log_meal`'s items turned into, and how.
struct Items {
    items: Vec<MealItem>,
    matched: u32,
    estimated: u32,
}

/// Read, and resolve, the items of a meal: nutrients as given; else matched
/// by name to a food they saved; else refused, so that a guess is only ever
/// stored when the model says it is one.
fn meal_items(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Items> {
    let Some(Value::Array(raw)) = args.get("items") else {
        return Err(args.bad("`items` is required: what was eaten, one entry per food"));
    };
    if raw.is_empty() || raw.len() > MAX_ITEMS {
        return Err(args.bad(format!("`items` takes from 1 to {MAX_ITEMS} foods")));
    }
    let mut out = Items { items: Vec::with_capacity(raw.len()), matched: 0, estimated: 0 };
    for (n, entry) in raw.iter().enumerate() {
        let Some(entry) = entry.as_object() else {
            return Err(args.bad(format!("item {} must be an object with a `name`", n + 1)));
        };
        let name = entry
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| args.bad(format!("item {} needs a `name`", n + 1)))?;
        if name.chars().count() > NAME_CAP {
            return Err(
                args.bad(format!("item {}: `name` is longer than {NAME_CAP} characters", n + 1))
            );
        }
        let number = |key: &str, max: f64| item_number(args, entry, key, n, max);
        let grams = number("grams", MAX_GRAMS)?;
        let estimated = entry.get("estimated").and_then(Value::as_bool).unwrap_or(false);
        let lookup = entry
            .get("lookup")
            .and_then(Value::as_str)
            .map(one_line)
            .map(|s| truncate_chars(&s, NAME_CAP))
            .unwrap_or_default();
        let said_doubt = entry
            .get("doubt")
            .and_then(Value::as_str)
            .map(one_line)
            .map(|s| truncate_chars(&s, DOUBT_CAP))
            .unwrap_or_default();

        let mut item = if let Some(kcal) = number("kcal", MAX_NUTRIENT)? {
            MealItem {
                food_id: None,
                name: name.to_string(),
                amount: grams.unwrap_or(1.0),
                unit: if grams.is_some() { "g" } else { "serving" }.to_string(),
                grams,
                nutrients: Nutrients {
                    kcal,
                    protein_g: number("protein_g", MAX_NUTRIENT)?.unwrap_or(0.0),
                    carbs_g: number("carbs_g", MAX_NUTRIENT)?.unwrap_or(0.0),
                    fat_g: number("fat_g", MAX_NUTRIENT)?.unwrap_or(0.0),
                    fiber_g: number("fiber_g", MAX_NUTRIENT)?,
                    sugar_g: number("sugar_g", MAX_NUTRIENT)?,
                    sat_fat_g: number("sat_fat_g", MAX_NUTRIENT)?,
                    sodium_mg: number("sodium_mg", MAX_NUTRIENT)?,
                    ..Default::default()
                },
                estimated,
                doubt: String::new(),
                reference: None,
            }
        } else {
            let saved = ctx.vault.list_foods(name)?;
            let exact = saved.iter().find(|f| f.name.trim().eq_ignore_ascii_case(name));
            let food = match (exact, saved.as_slice()) {
                (Some(food), _) => food,
                (None, [only]) => only,
                (None, []) => {
                    return Err(args.bad(format!(
                        "item {} ({name:?}) has no nutrients and matches no food they have \
                         saved. Estimate it yourself: give kcal, protein_g, carbs_g and fat_g, \
                         with estimated true.",
                        n + 1
                    )));
                }
                (None, _) => {
                    return Err(args.bad(format!(
                        "item {} ({name:?}) matches {} saved foods. Give the exact name of one, \
                         or give its nutrients.",
                        n + 1,
                        saved.len()
                    )));
                }
            };
            let scaled = match grams {
                Some(g) => nutrition::item(food, g, "g"),
                None => food.servings.first().and_then(|s| nutrition::item(food, 1.0, &s.name)),
            };
            let Some(mut item) = scaled else {
                return Err(args.bad(format!(
                    "item {} ({name:?}) matches a saved food, but how much of it is unclear: \
                     give `grams`",
                    n + 1
                )));
            };
            item.estimated = estimated;
            out.matched += 1;
            item
        };
        if item.food_id.is_none() {
            let lookup = lookup.trim();
            nutrition::enrich(&mut item, (!lookup.is_empty()).then_some(lookup));
        }
        if item.estimated {
            item.doubt = estimate::doubt_for(said_doubt, &item.name, &item.nutrients);
        } else if !said_doubt.is_empty() {
            item.doubt = said_doubt;
        }
        if item.estimated {
            out.estimated += 1;
        }
        out.items.push(item);
    }
    Ok(out)
}

/// What happened to the picture the person sent with a meal.
struct KeptPicture {
    file: Option<FileId>,
    reason: Option<String>,
}

/// The newest picture in this conversation, sent by the person in the last
/// thirty minutes, imported as a sealed Health file. Never fails the meal:
/// what went wrong is said in `reason`.
fn keep_picture(ctx: &ToolContext<'_>, now: Timestamp) -> KeptPicture {
    let no = |reason: &str| KeptPicture { file: None, reason: Some(reason.to_string()) };
    let Some(conversation) = ctx.conversation else {
        return no("there is no conversation to take a picture from");
    };
    let messages = match ctx.vault.messages(conversation) {
        Ok(messages) => messages,
        Err(_) => return no("the conversation's pictures could not be read"),
    };
    let since = now.checked_sub(SignedDuration::from_mins(30)).unwrap_or(Timestamp::MIN);
    let picture = messages
        .iter()
        .filter(|m| {
            m.role == jatayu_core::MessageRole::User && m.created_at >= since && m.created_at <= now
        })
        .filter_map(|m| {
            m.attachments
                .iter()
                .rev()
                .find(|a| a.kind == MediaKind::Image)
                .map(|a| (m.created_at, a))
        })
        .max_by_key(|(at, _)| *at)
        .map(|(_, attachment)| attachment);
    let Some(attachment) = picture else {
        return no("no picture was sent in the last 30 minutes");
    };
    let bytes = match ctx.vault.blob(attachment.blob) {
        Ok(bytes) => bytes,
        Err(_) => return no("the picture could not be read"),
    };
    let filename = if attachment.filename.trim().is_empty() {
        "meal.jpg"
    } else {
        attachment.filename.as_str()
    };
    let options = ImportOptions { encrypted: Some(true), ..ImportOptions::new(FileOrigin::Health) };
    match ctx.vault.import_bytes(&bytes, filename, &options) {
        Ok(entry) => KeptPicture { file: Some(entry.id), reason: None },
        Err(_) => no("the picture could not be saved"),
    }
}

/// The pictures the person just sent for a body check-in: every image
/// attachment of the newest user message from the last thirty minutes, at
/// most three, imported as sealed Health files. A picture that fails is
/// reported and never fails the check-in.
fn keep_pictures(ctx: &ToolContext<'_>, now: Timestamp) -> (Vec<CheckinPhoto>, Vec<String>) {
    let mut photos = Vec::new();
    let mut problems = Vec::new();
    let Some(conversation) = ctx.conversation else {
        problems.push("there is no conversation to take photos from".to_string());
        return (photos, problems);
    };
    let messages = match ctx.vault.messages(conversation) {
        Ok(messages) => messages,
        Err(_) => {
            problems.push("the conversation's photos could not be read".to_string());
            return (photos, problems);
        }
    };
    let Some(message) = picture_message(&messages, now) else {
        problems.push("no picture was sent in the last 30 minutes".to_string());
        return (photos, problems);
    };
    let options = ImportOptions { encrypted: Some(true), ..ImportOptions::new(FileOrigin::Health) };
    for attachment in message.attachments.iter().filter(|a| a.kind == MediaKind::Image).take(3) {
        let bytes = match ctx.vault.blob(attachment.blob) {
            Ok(bytes) => bytes,
            Err(_) => {
                problems.push("a picture could not be read".to_string());
                continue;
            }
        };
        let filename = if attachment.filename.trim().is_empty() {
            "body.jpg"
        } else {
            attachment.filename.as_str()
        };
        match ctx.vault.import_bytes(&bytes, filename, &options) {
            Ok(entry) => {
                let view = match photos.len() {
                    0 => PhotoView::Front,
                    1 => PhotoView::Side,
                    _ => PhotoView::Back,
                };
                photos.push(CheckinPhoto { file: entry.id, view });
            }
            Err(_) => problems.push("a picture could not be saved".to_string()),
        }
    }
    (photos, problems)
}

/// The newest message of the last half hour in which the person sent a picture.
fn picture_message(
    messages: &[jatayu_core::Message],
    now: Timestamp,
) -> Option<&jatayu_core::Message> {
    let since = now.checked_sub(SignedDuration::from_mins(30)).unwrap_or(Timestamp::MIN);
    messages
        .iter()
        .filter(|m| {
            m.role == jatayu_core::MessageRole::User && m.created_at >= since && m.created_at <= now
        })
        .filter(|m| m.attachments.iter().any(|a| a.kind == MediaKind::Image))
        .max_by_key(|m| m.created_at)
}

fn compact_name(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn own_match(own: &[OwnExercise], query: &str) -> Option<OwnExercise> {
    let query = query.trim();
    let compact = compact_name(query);
    own.iter()
        .find(|e| {
            e.id == query
                || e.name.eq_ignore_ascii_case(query)
                || (!compact.is_empty() && compact_name(&e.name) == compact)
        })
        .cloned()
}

pub(super) fn exercise_key(own: &[OwnExercise], query: &str) -> String {
    if training::exercise(query).is_some() {
        query.to_string()
    } else if let Some(own) = own_match(own, query) {
        own.id
    } else if let Some(best) = training::best_exercise(query) {
        best.id
    } else {
        query.to_string()
    }
}

fn muscle_from_name(raw: &str) -> Option<training::Muscle> {
    let normalized = raw.trim().to_lowercase().replace([' ', '-'], "_");
    match normalized.as_str() {
        "abs" => Some(training::Muscle::Abdominals),
        "quads" => Some(training::Muscle::Quadriceps),
        "hams" => Some(training::Muscle::Hamstrings),
        "glute" => Some(training::Muscle::Glutes),
        "calf" => Some(training::Muscle::Calves),
        "shoulder" => Some(training::Muscle::Shoulders),
        "bicep" => Some(training::Muscle::Biceps),
        "tricep" => Some(training::Muscle::Triceps),
        "lat" => Some(training::Muscle::Lats),
        "trap" => Some(training::Muscle::Traps),
        "forearm" => Some(training::Muscle::Forearms),
        "pecs" => Some(training::Muscle::Chest),
        "abductor" => Some(training::Muscle::Abductors),
        "adductor" => Some(training::Muscle::Adductors),
        _ => serde_json::from_value(json!(normalized)).ok(),
    }
}

fn parse_muscles(args: &Args<'_>) -> Result<Vec<training::Muscle>> {
    let raw = args.strings("muscles");
    let mut out = Vec::new();
    for name in raw {
        let Some(muscle) = muscle_from_name(&name) else {
            let allowed: Vec<&str> = training::Muscle::ALL.iter().map(|m| m.key()).collect();
            return Err(args.bad(format!(
                "`muscles` named {name:?}, which is not a muscle. Use one of: {}",
                allowed.join(", ")
            )));
        };
        if !out.contains(&muscle) {
            out.push(muscle);
        }
    }
    Ok(out)
}

fn set_number(
    args: &Args<'_>,
    entry: &Map<String, Value>,
    key: &str,
    exercise: usize,
    set: usize,
    max: f64,
) -> Result<Option<f64>> {
    let value = match entry.get(key) {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Number(x)) => x.as_f64(),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
        Some(_) => None,
    };
    match value {
        Some(v) if v.is_finite() && (0.0..=max).contains(&v) => Ok(Some(v)),
        _ => Err(args.bad(format!(
            "exercise {exercise} set {set}: `{key}` must be a number from 0 to {max}"
        ))),
    }
}

fn set_reps(
    args: &Args<'_>,
    entry: &Map<String, Value>,
    exercise: usize,
    set: usize,
) -> Result<Option<u32>> {
    let Some(value) = set_number(args, entry, "reps", exercise, set, 100_000.0)? else {
        return Ok(None);
    };
    if value.fract() != 0.0 {
        return Err(
            args.bad(format!("exercise {exercise} set {set}: `reps` must be a whole number"))
        );
    }
    Ok(Some(value as u32))
}

fn measure_from_sets(sets: &[WorkSet]) -> training::Measure {
    if sets.iter().any(|s| s.metres.is_some()) {
        training::Measure::DistanceTime
    } else if sets.iter().all(|s| s.reps.is_none() && s.weight_kg.is_none())
        && sets.iter().any(|s| s.seconds.is_some())
    {
        training::Measure::Time
    } else if sets.iter().any(|s| s.weight_kg.is_some()) {
        training::Measure::WeightReps
    } else {
        training::Measure::Reps
    }
}

fn recompute_session_times(session: &mut Workout, fallback: Timestamp) {
    let times: Vec<Timestamp> =
        session.exercises.iter().flat_map(|e| e.sets.iter()).filter_map(|s| s.done_at).collect();
    if let Some(first) = times.iter().min().copied() {
        let last = times.iter().max().copied().unwrap_or(first);
        session.start = first;
        session.end = last;
    } else {
        session.start = fallback;
        session.end = fallback;
    }
}

fn describe_set(frame: &Frame, set: &WorkSet) -> String {
    let mut bits: Vec<String> = Vec::new();
    if let Some(reps) = set.reps {
        bits.push(format!("{reps} reps"));
    }
    if let Some(kg) = set.weight_kg {
        bits.push(format!(
            "{} {}",
            round(frame.convert(Metric::Weight, kg), 1),
            frame.unit(Metric::Weight)
        ));
    }
    if let Some(seconds) = set.seconds {
        bits.push(format!("{} s", round(seconds, 1)));
    }
    if let Some(metres) = set.metres {
        bits.push(format!("{} m", round(metres, 1)));
    }
    if let Some(rpe) = set.rpe {
        bits.push(format!("RPE {}", round(rpe, 1)));
    }
    if bits.is_empty() { "a set".to_string() } else { bits.join(" ") }
}

fn record_kind_key(kind: training::PersonalRecordKind) -> &'static str {
    match kind {
        training::PersonalRecordKind::HeaviestWeight => "heaviestWeight",
        training::PersonalRecordKind::BestE1rm => "bestE1rm",
        training::PersonalRecordKind::MostReps => "mostReps",
        training::PersonalRecordKind::LongestDistance => "longestDistance",
        training::PersonalRecordKind::LongestDuration => "longestDuration",
        training::PersonalRecordKind::FastestPace => "fastestPace",
    }
}

pub(super) fn run_log_sets(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let Some(Value::Array(raw_exercises)) = args.get("exercises") else {
        return Err(args.bad("`exercises` is required: what they did, one entry per exercise"));
    };
    if raw_exercises.is_empty() || raw_exercises.len() > 30 {
        return Err(args.bad("`exercises` takes from 1 to 30 exercises"));
    }
    let frame = Frame::read(ctx)?;
    let now = Timestamp::now();
    let at = opt_moment(args, "at", &frame.zone)?.unwrap_or(now);
    within(args, at, now, 366, 86_400)?;
    let muscles = parse_muscles(args)?;
    let before = ctx.vault.all_workouts()?;
    let mut own = ctx.vault.health_settings()?.exercises;
    let mut logs: Vec<ExerciseLog> = Vec::new();
    let mut new_sets: Vec<(String, String, WorkSet)> = Vec::new();

    for (i, raw_exercise) in raw_exercises.iter().enumerate() {
        let n = i + 1;
        let Some(entry) = raw_exercise.as_object() else {
            return Err(args.bad(format!("exercise {n} must be an object")));
        };
        let raw_name = entry
            .get("exercise")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| args.bad(format!("exercise {n} needs an `exercise` name")))?;
        if raw_name.chars().count() > NAME_CAP {
            return Err(args.bad(format!("exercise {n}'s name is too long")));
        }
        let Some(Value::Array(raw_sets)) = entry.get("sets") else {
            return Err(args.bad(format!("exercise {n} needs its `sets`")));
        };
        if raw_sets.is_empty() || raw_sets.len() > 200 {
            return Err(args.bad(format!("exercise {n} takes from 1 to 200 sets")));
        }
        let mut sets: Vec<WorkSet> = Vec::with_capacity(raw_sets.len());
        for (j, raw_set) in raw_sets.iter().enumerate() {
            let m = j + 1;
            let Some(set) = raw_set.as_object() else {
                return Err(args.bad(format!("exercise {n} set {m} must be an object")));
            };
            let reps = set_reps(args, set, n, m)?;
            let weight = set_number(args, set, "weight", n, m, 100_000.0)?;
            let default_unit = frame.unit(Metric::Weight);
            let unit_raw =
                set.get("unit").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
            let weight_kg = match weight {
                None => None,
                Some(w) => {
                    let unit = unit_raw.unwrap_or(default_unit.as_str());
                    if !matches!(unit.to_lowercase().as_str(), "kg" | "lb" | "lbs") {
                        return Err(args.bad(format!(
                            "exercise {n} set {m}: `unit` must be kg or lb, not {unit:?}"
                        )));
                    }
                    let kg = units::to_canonical(Metric::Weight, w, unit).ok_or_else(|| {
                        args.bad(format!("exercise {n} set {m}: weight could not be read"))
                    })?;
                    Some(kg)
                }
            };
            let seconds = set_number(args, set, "seconds", n, m, 1_000_000.0)?;
            let metres = set_number(args, set, "metres", n, m, 1_000_000.0)?;
            let rpe = match set_number(args, set, "rpe", n, m, 10.0)? {
                Some(r) if r >= 1.0 => Some(r),
                Some(_) => {
                    return Err(args.bad(format!("exercise {n} set {m}: `rpe` is from 1 to 10")));
                }
                None => None,
            };
            let warmup = set.get("warmup").and_then(Value::as_bool).unwrap_or(false);
            if reps.is_none() && weight_kg.is_none() && seconds.is_none() && metres.is_none() {
                return Err(
                    args.bad(format!("exercise {n} set {m}: give reps, weight, seconds or metres"))
                );
            }
            sets.push(WorkSet {
                reps,
                weight_kg,
                seconds,
                metres,
                rpe,
                kind: if warmup { SetKind::Warmup } else { SetKind::Working },
                done_at: Some(at),
            });
        }
        // The same order as reading their history back: a library id, then
        // their own exercise by name, then the closest library name. Their own
        // comes before a near-miss in the library.
        let (exercise_id, name) = if let Some(info) = training::exercise(raw_name) {
            (info.id, info.name)
        } else if let Some(matched) = own_match(&own, raw_name) {
            (matched.id, matched.name)
        } else if let Some(info) = training::best_exercise(raw_name) {
            (info.id, info.name)
        } else if !muscles.is_empty() {
            let created = ctx.vault.save_own_exercise(&OwnExercise {
                id: String::new(),
                name: raw_name.to_string(),
                primary: muscles.clone(),
                secondary: Vec::new(),
                measure: measure_from_sets(&sets),
                equipment: "other".to_string(),
            })?;
            own.push(created.clone());
            (created.id, created.name)
        } else {
            let allowed: Vec<&str> = training::Muscle::ALL.iter().map(|m| m.key()).collect();
            return Err(args.bad(format!(
                "exercise {n} ({raw_name:?}) is not in the exercise library. Give `muscles` \
                 (one or more of: {}) so it can be saved as their own exercise.",
                allowed.join(", ")
            )));
        };
        for set in &sets {
            new_sets.push((exercise_id.clone(), name.clone(), set.clone()));
        }
        if let Some(existing) = logs.iter_mut().find(|l| l.exercise == exercise_id) {
            existing.sets.extend(sets);
        } else {
            logs.push(ExerciseLog {
                exercise: exercise_id,
                name,
                sets,
                note: String::new(),
                plan: None,
            });
        }
    }

    let last_set_at = |w: &Workout| -> Option<Timestamp> {
        w.exercises.iter().flat_map(|e| e.sets.iter()).map(|s| s.done_at.unwrap_or(w.end)).max()
    };
    // A session already merged onto a watch's workout is still the open one:
    // its sets go on there rather than starting a second session beside it.
    let open = before
        .iter()
        .filter(|w| !w.hidden && !w.exercises.is_empty())
        .filter_map(|w| {
            let last = last_set_at(w)?;
            let ago = at.as_second() - last.as_second();
            (0..=90 * 60).contains(&ago).then_some((last, w))
        })
        .max_by_key(|(last, w)| (*last, w.updated_at, w.id));

    let saved = match open {
        Some((_, existing)) => {
            let mut session = existing.clone();
            for log in logs {
                if let Some(held) =
                    session.exercises.iter_mut().find(|e| e.exercise == log.exercise)
                {
                    held.sets.extend(log.sets);
                } else {
                    session.exercises.push(log);
                }
            }
            recompute_session_times(&mut session, at);
            ctx.vault.save_workout(&session)?
        }
        None => {
            let mut session = Workout {
                id: WorkoutId::new(),
                activity: Activity::StrengthTraining,
                name: String::new(),
                start: at,
                end: at,
                offset_min: (at.to_zoned(frame.zone.clone()).offset().seconds() / 60) as i16,
                active_energy_kcal: None,
                total_energy_kcal: None,
                distance_m: None,
                elevation_up_m: None,
                avg_hr: None,
                max_hr: None,
                effort: None,
                indoor: None,
                source: jatayu_core::health::chunk::MANUAL_SOURCE.to_string(),
                source_id: None,
                external_id: String::new(),
                route: None,
                note: String::new(),
                exercises: logs,
                key: String::new(),
                hidden: false,
                created_at: now,
                updated_at: now,
            };
            recompute_session_times(&mut session, at);
            ctx.vault.save_workout(&session)?
        }
    };

    let previous = training::records(&before);
    let previous_best = |exercise: &str, kind: training::PersonalRecordKind| -> f64 {
        previous
            .iter()
            .filter(|r| r.exercise == exercise && r.kind == kind)
            .map(|r| r.value)
            .fold(0.0_f64, f64::max)
    };
    let mut broken: BTreeMap<(String, &'static str), (String, training::PersonalRecordKind, f64)> =
        BTreeMap::new();
    let mut consider =
        |exercise: &str, name: &str, kind: training::PersonalRecordKind, value: f64| {
            if value <= previous_best(exercise, kind) {
                return;
            }
            let key = (exercise.to_string(), record_kind_key(kind));
            let entry = broken.entry(key).or_insert_with(|| (name.to_string(), kind, value));
            if value > entry.2 {
                entry.2 = value;
            }
        };
    for (exercise, name, set) in &new_sets {
        if set.kind == SetKind::Warmup {
            continue;
        }
        if let Some(weight) = set.weight_kg.filter(|w| *w > 0.0) {
            consider(exercise, name, training::PersonalRecordKind::HeaviestWeight, weight);
        }
        if let (Some(weight), Some(reps)) = (set.weight_kg, set.reps)
            && let Some(e1rm) = training::one_rep_max(weight, reps)
        {
            consider(exercise, name, training::PersonalRecordKind::BestE1rm, e1rm);
        }
        if let Some(reps) = set.reps.filter(|r| *r > 0) {
            consider(exercise, name, training::PersonalRecordKind::MostReps, f64::from(reps));
        }
    }
    let broken_rows: Vec<Value> = broken
        .iter()
        .map(|((exercise, _), (name, kind, value))| {
            let row = training::PersonalRecord {
                exercise: exercise.clone(),
                name: name.clone(),
                kind: *kind,
                value: *value,
                at,
                workout_id: saved.id,
            };
            frame.record(&row)
        })
        .collect();

    let after = ctx.vault.all_workouts()?;
    let day = frame.date_of(at);
    let mut seen: HashSet<String> = HashSet::new();
    let mut exercises: Vec<Value> = Vec::new();
    for (exercise, name, _) in &new_sets {
        if !seen.insert(exercise.clone()) {
            continue;
        }
        let mut sets_today = 0usize;
        for w in &after {
            for log in &w.exercises {
                if log.exercise != *exercise {
                    continue;
                }
                for set in &log.sets {
                    let when = set.done_at.unwrap_or(w.end);
                    if frame.date_of(when) == day {
                        sets_today += 1;
                    }
                }
            }
        }
        let last_set = saved
            .exercises
            .iter()
            .filter(|e| e.exercise == *exercise)
            .flat_map(|e| e.sets.iter())
            .last();
        let mut row = Map::new();
        row.insert("name".into(), json!(name));
        row.insert("exercise_id".into(), json!(exercise));
        row.insert("sets_today".into(), json!(sets_today));
        if let Some(set) = last_set {
            row.insert("last_set".into(), frame.work_set(set, true));
        }
        exercises.push(Value::Object(row));
    }

    let mut groups: Vec<(String, String, Vec<&WorkSet>)> = Vec::new();
    for (exercise, name, set) in &new_sets {
        if let Some(group) = groups.iter_mut().find(|g| g.0 == *exercise) {
            group.2.push(set);
        } else {
            groups.push((exercise.clone(), name.clone(), vec![set]));
        }
    }
    let parts: Vec<String> = groups
        .iter()
        .map(|(_, name, sets)| {
            let last = sets.last().map(|s| describe_set(&frame, s)).unwrap_or_default();
            format!(
                "{name} {} set{} (last {last})",
                sets.len(),
                if sets.len() == 1 { "" } else { "s" }
            )
        })
        .collect();
    let summary = truncate_chars(
        &one_line(&format!(
            "Logged {} set{}: {}.",
            new_sets.len(),
            if new_sets.len() == 1 { "" } else { "s" },
            parts.join("; ")
        )),
        300,
    );

    let mut out = done("logged", "exercise sets", &summary, saved.id.to_string())?;
    out["session_id"] = json!(saved.id.to_string());
    out["activity"] = json!(saved.activity);
    out["start"] = json!(frame.at(saved.start));
    out["end"] = json!(frame.at(saved.end));
    out["exercises"] = json!(exercises);
    out["records_broken"] = json!(broken_rows);
    out["summary"] = json!(summary);
    Ok(out)
}

pub(super) fn run_log_meal(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let frame = Frame::read(ctx)?;
    let now = Timestamp::now();
    let at = opt_moment(args, "at", &frame.zone)?.unwrap_or(now);
    within(args, at, now, 366, 86_400)?;
    let local = at.to_zoned(frame.zone.clone());
    let slot = args.opt_enum::<MealSlot>("slot", &SLOTS)?.unwrap_or_else(|| slot_at(local.hour()));
    let resolved = meal_items(ctx, args)?;
    let name = args.opt_str("name").map(one_line).unwrap_or_default();
    let note = args.opt_str("note").map(|n| n.trim().to_string()).unwrap_or_default();
    if name.chars().count() > NAME_CAP || note.chars().count() > NOTE_CAP {
        return Err(args.bad("`name` or `note` is too long"));
    }

    let kept = if args.bool_or("picture", false) {
        keep_picture(ctx, now)
    } else {
        KeptPicture { file: None, reason: None }
    };
    let meal = Meal {
        id: MealId::new(),
        at,
        offset_min: (local.offset().seconds() / 60) as i16,
        slot,
        name,
        items: resolved.items,
        photo: kept.file,
        note,
        created_at: now,
        updated_at: now,
    };
    let saved = match ctx.vault.save_meal(&meal) {
        Ok(saved) => saved,
        Err(e) => {
            if let Some(photo) = meal.photo {
                ctx.vault.release_health_files(&[photo]);
            }
            return Err(e);
        }
    };

    let label = format!("{} at {}", saved.slot.word(), local.strftime("%H:%M"));
    let mut out = done("logged", "meal", &label, saved.id.to_string())?;
    out["at"] = json!(frame.at(saved.at));
    out["items"] = json!(saved.items.len());
    out["total"] = frame.nutrients(&nutrition::meal_total(&saved));
    out["references"] = json!(
        saved
            .items
            .iter()
            .map(|i| i.reference.as_ref().map_or("no match", |r| r.name.as_str()))
            .collect::<Vec<_>>()
    );
    out["photo_kept"] = json!(saved.photo.is_some());
    if let Some(reason) = kept.reason {
        out["photo_reason"] = json!(reason);
    }
    if resolved.matched > 0 {
        out["matched_to_saved_foods"] = json!(resolved.matched);
    }
    if resolved.estimated > 0 {
        out["estimated_items"] = json!(resolved.estimated);
    }
    Ok(out)
}

pub(super) fn run_check_in_body(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let frame = Frame::read(ctx)?;
    let now = Timestamp::now();
    let local = now.to_zoned(frame.zone.clone());
    let body_fat_pct = match args.opt_f64("body_fat_pct") {
        None => None,
        Some(v) if (MIN_BODY_FAT_PCT..=MAX_BODY_FAT_PCT).contains(&v) => Some(v),
        Some(_) => {
            return Err(args.bad(format!(
                "`body_fat_pct` is a percentage from {MIN_BODY_FAT_PCT} to {MAX_BODY_FAT_PCT} \
                 (18 for 18 %, not 0.18)"
            )));
        }
    };
    let mut sizes = BTreeMap::new();
    match args.get("sizes") {
        None | Some(Value::Null) => {}
        Some(Value::Object(map)) => {
            for (key, value) in map {
                let group = size_group(key).ok_or_else(|| {
                    let allowed: Vec<&str> = SizeGroup::ALL.iter().map(|g| g.key()).collect();
                    args.bad(format!(
                        "`sizes` named {key:?}, which is not a size group. Use one of: {}",
                        allowed.join(", ")
                    ))
                })?;
                let n = match value {
                    Value::Number(n) => n.as_f64(),
                    Value::String(s) => s.trim().parse::<f64>().ok(),
                    _ => None,
                }
                .filter(|n| n.is_finite())
                .ok_or_else(|| args.bad(format!("size `{key}` must be a number from -1 to 1")))?;
                sizes.insert(group, n.clamp(-1.0, 1.0));
            }
        }
        Some(_) => return Err(args.bad("`sizes` must be an object of the nine size groups")),
    }
    let summary = args.opt_str("summary").map(one_line).unwrap_or_default();
    if summary.chars().count() > NOTE_CAP {
        return Err(args.bad(format!("`summary` is longer than {NOTE_CAP} characters")));
    }
    let note = note_arg(args)?;
    // A group the photos did not show keeps its last size, and the body fat
    // carries on, rather than either falling back to average.
    let mut body_fat_pct = body_fat_pct;
    // A number given where there were photos to look at is the model's own
    // judgement; with none it is what the person said.
    let looked = args.bool_or("pictures", false)
        || ctx
            .conversation
            .and_then(|conversation| ctx.vault.messages(conversation).ok())
            .is_some_and(|messages| picture_message(&messages, now).is_some());
    let mut body_fat_from = body_fat_pct.map(|_| {
        if looked { BodyFatFrom::Model { name: String::new() } } else { BodyFatFrom::Typed }
    });
    let carried =
        match ctx.vault.list_body_checkins(None, Some(now))?.into_iter().max_by_key(|c| c.at) {
            Some(last) => carry_forward(&mut sizes, &mut body_fat_pct, &mut body_fat_from, &last),
            None => Vec::new(),
        };

    let (photos, problems) = if args.bool_or("pictures", false) {
        keep_pictures(ctx, now)
    } else {
        (Vec::new(), Vec::new())
    };
    let source = if photos.is_empty() { CheckinSource::Hand } else { CheckinSource::Photos };
    let checkin = BodyCheckin {
        id: BodyCheckinId::new(),
        at: now,
        offset_min: (local.offset().seconds() / 60) as i16,
        source,
        photos,
        body_fat_pct,
        body_fat_from,
        sizes,
        summary,
        note,
        created_at: now,
        updated_at: now,
    };
    let saved = match ctx.vault.save_body_checkin(&checkin) {
        Ok(saved) => saved,
        Err(e) => {
            let files: Vec<FileId> = checkin.photos.iter().map(|p| p.file).collect();
            ctx.vault.release_health_files(&files);
            return Err(e);
        }
    };
    let label = format!("Body check-in at {}", frame.at(saved.at));
    let mut out = done("logged", "body check-in", &label, saved.id.to_string())?;
    out["at"] = json!(frame.at(saved.at));
    out["source"] = json!(saved.source);
    out["photos_kept"] = json!(saved.photos.len());
    if !problems.is_empty() {
        out["photo_problems"] = json!(problems);
    }
    if let Some(body_fat) = saved.body_fat_pct {
        out["body_fat_pct"] = json!(round(body_fat, 1));
    }
    out["sizes"] = json!(saved.sizes);
    if !carried.is_empty() {
        out["sizes_kept_from_last_check_in"] =
            json!(carried.iter().map(|g| g.key()).collect::<Vec<_>>());
    }
    Ok(out)
}

fn size_group(raw: &str) -> Option<SizeGroup> {
    let normalize = |s: &str| -> String {
        s.chars().filter(|c| c.is_ascii_alphanumeric()).flat_map(char::to_lowercase).collect()
    };
    let wanted = normalize(raw);
    SizeGroup::ALL
        .iter()
        .copied()
        .find(|g| normalize(g.key()) == wanted || normalize(g.label()) == wanted)
}

fn whole_number(args: &Args<'_>, key: &str, low: i64, high: i64) -> Result<i64> {
    let value = args
        .opt_f64(key)
        .filter(|v| v.is_finite() && (v - v.round()).abs() < 1e-9)
        .ok_or_else(|| args.bad(format!("`{key}` is required and must be a whole number")))?;
    let whole = value.round() as i64;
    if whole < low || whole > high {
        return Err(args.bad(format!("`{key}` must be from {low} to {high}")));
    }
    Ok(whole)
}

fn region_arg(args: &Args<'_>, key: &str, required: bool) -> Result<Option<BodyRegion>> {
    let Some(raw) = args.opt_str(key) else {
        if required {
            return Err(args.bad(format!("`{key}` is required")));
        }
        return Ok(None);
    };
    let normalize = |s: &str| -> String {
        s.chars().filter(|c| c.is_ascii_alphanumeric()).flat_map(char::to_lowercase).collect()
    };
    let wanted = normalize(raw);
    let found = BodyRegion::ALL
        .iter()
        .copied()
        .find(|r| normalize(r.key()) == wanted || normalize(r.label()) == wanted);
    match found {
        Some(region) => Ok(Some(region)),
        None => {
            let allowed: Vec<&str> = BodyRegion::ALL.iter().map(|r| r.key()).collect();
            Err(args.bad(format!(
                "`{key}` named {raw:?}, which is not a body region. Use one of: {}",
                allowed.join(", ")
            )))
        }
    }
}

fn note_arg(args: &Args<'_>) -> Result<String> {
    let note = args.opt_str("note").map(|n| n.trim().to_string()).unwrap_or_default();
    if note.chars().count() > NOTE_CAP {
        return Err(args.bad(format!("`note` is longer than {NOTE_CAP} characters")));
    }
    Ok(note)
}

pub(super) fn run_log_mood(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let valence = whole_number(args, "valence", -3, 3)? as i8;
    let frame = Frame::read(ctx)?;
    let now = Timestamp::now();
    let at = opt_moment(args, "at", &frame.zone)?.unwrap_or(now);
    within(args, at, now, 366, 300)?;
    let feelings = args.strings("feelings");
    let about = args.strings("about");
    if feelings.len() > 50 || about.len() > 50 {
        return Err(args.bad("at most 50 feelings and 50 things affecting them can be given"));
    }
    let note = note_arg(args)?;
    let entry = HealthEntry {
        id: HealthEntryId::new(),
        at,
        offset_min: (at.to_zoned(frame.zone.clone()).offset().seconds() / 60) as i16,
        kind: EntryKind::Mood {
            valence,
            feelings,
            about,
            momentary: args.bool_or("momentary", false),
        },
        note,
        created_at: now,
        updated_at: now,
    };
    let saved = ctx.vault.save_health_entry(&entry)?;
    let label = format!("Mood {valence} at {}", frame.at(saved.at));
    let mut out = done("logged", "mood", &label, saved.id.to_string())?;
    out["at"] = json!(frame.at(saved.at));
    out["valence"] = json!(valence);
    Ok(out)
}

pub(super) fn run_log_meditation(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let minutes = args
        .opt_f64("minutes")
        .filter(|m| m.is_finite() && *m > 0.0 && *m <= 1_440.0)
        .ok_or_else(|| args.bad("`minutes` is required and must be from 0 to 1440"))?;
    let frame = Frame::read(ctx)?;
    let now = Timestamp::now();
    let at = opt_moment(args, "at", &frame.zone)?.unwrap_or(now);
    within(args, at, now, 366, 300)?;
    ctx.vault.log_meditation(at, minutes)?;
    Ok(json!({
        "ok": true,
        "action": "logged",
        "kind": "meditation",
        "name": format!("{} min meditation", round(minutes, 1)),
        "minutes": round(minutes, 1),
        "at": frame.at(at),
    }))
}

pub(super) fn run_log_pain(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let region = region_arg(args, "region", true)?.expect("required");
    let side =
        args.opt_enum::<Side>("side", &["left", "right", "both", "centre"])?.unwrap_or_default();
    let intensity = whole_number(args, "intensity", 0, 10)? as u8;
    let quality = args.opt_str("quality").map(|q| q.trim().to_string()).unwrap_or_default();
    if quality.chars().count() > NAME_CAP {
        return Err(args.bad(format!("`quality` is longer than {NAME_CAP} characters")));
    }
    let frame = Frame::read(ctx)?;
    let now = Timestamp::now();
    let at = opt_moment(args, "at", &frame.zone)?.unwrap_or(now);
    within(args, at, now, 366, 300)?;
    let entry = HealthEntry {
        id: HealthEntryId::new(),
        at,
        offset_min: (at.to_zoned(frame.zone.clone()).offset().seconds() / 60) as i16,
        kind: EntryKind::Pain { region, side, intensity, quality },
        note: String::new(),
        created_at: now,
        updated_at: now,
    };
    let saved = ctx.vault.save_health_entry(&entry)?;
    let label = format!("{} pain at {}", region.label(), frame.at(saved.at));
    let mut out = done("logged", "pain", &label, saved.id.to_string())?;
    out["at"] = json!(frame.at(saved.at));
    out["region"] = json!(region.key());
    out["side"] = json!(side.key());
    out["intensity"] = json!(intensity);
    Ok(out)
}

pub(super) fn run_set_injury(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let region = region_arg(args, "region", true)?.expect("required");
    let side =
        args.opt_enum::<Side>("side", &["left", "right", "both", "centre"])?.unwrap_or_default();
    let name = args.str("name")?.trim().to_string();
    if name.chars().count() > NAME_CAP {
        return Err(args.bad(format!("`name` is longer than {NAME_CAP} characters")));
    }
    let given_since = args.opt_date("since")?;
    let given_healed = args.opt_date("healed")?;
    let given_avoid = args.opt_bool("avoid_loading");
    let frame = Frame::read(ctx)?;
    let now = Timestamp::now();
    // The injury this call is about: the newest one in that place that hasn't
    // healed, or, when they say when it healed and none is open, the newest
    // healed one (a correction). A new injury where an old one healed gets
    // its own record rather than overwriting the old one.
    let in_place: Vec<HealthEntry> = ctx
        .vault
        .list_health_entries(Timestamp::MIN, Timestamp::MAX)?
        .into_iter()
        .filter(|e| {
            matches!(
                e.kind,
                EntryKind::Injury { region: r, side: s, .. } if r == region && s == side
            )
        })
        .collect();
    let newest = |open: bool| {
        in_place
            .iter()
            .filter(
                |e| matches!(e.kind, EntryKind::Injury { healed, .. } if healed.is_none() == open),
            )
            .max_by_key(|e| (e.at, e.updated_at))
    };
    let existing = newest(true).or_else(|| given_healed.and_then(|_| newest(false)));
    // What they didn't say keeps what the record already holds.
    let (held_since, held_healed, held_avoid) = match existing.map(|e| &e.kind) {
        Some(EntryKind::Injury { since, healed, avoid_loading, .. }) => {
            (Some(*since), *healed, Some(*avoid_loading))
        }
        _ => (None, None, None),
    };
    let since = given_since.or(held_since).unwrap_or(ctx.today);
    let healed = given_healed.or(held_healed);
    if let Some(healed) = healed
        && healed < since
    {
        return Err(args.bad("`healed` is before `since`"));
    }
    let avoid_loading = given_avoid.or(held_avoid).unwrap_or(false);
    let action = if existing.is_some() { "updated" } else { "logged" };
    let entry = match existing {
        Some(old) => HealthEntry {
            kind: EntryKind::Injury {
                region,
                side,
                name: name.clone(),
                since,
                healed,
                avoid_loading,
            },
            updated_at: now,
            ..old.clone()
        },
        None => HealthEntry {
            id: HealthEntryId::new(),
            at: now,
            offset_min: (now.to_zoned(frame.zone.clone()).offset().seconds() / 60) as i16,
            kind: EntryKind::Injury {
                region,
                side,
                name: name.clone(),
                since,
                healed,
                avoid_loading,
            },
            note: String::new(),
            created_at: now,
            updated_at: now,
        },
    };
    let saved = ctx.vault.save_health_entry(&entry)?;
    let label = format!("{} ({} {})", name, side.key(), region.label());
    let mut out = done(action, "injury", &label, saved.id.to_string())?;
    out["region"] = json!(region.key());
    out["side"] = json!(side.key());
    out["since"] = json!(since.to_string());
    out["healed"] = json!(healed.map(|d| d.to_string()));
    out["avoid_loading"] = json!(avoid_loading);
    Ok(out)
}

pub(super) fn run_log_dose(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let medication = find_medication(ctx, args, args.str("medication")?)?;
    if medication.status == jatayu_core::health::MedStatus::Stopped {
        return Err(args.bad(format!(
            "{} is marked stopped. If they are taking it again, they restart it in Health first.",
            medication.name
        )));
    }
    let status = match args.opt_enum::<DoseStatus>("status", &["taken", "skipped"])? {
        None | Some(DoseStatus::Taken) => DoseStatus::Taken,
        Some(DoseStatus::Skipped) => DoseStatus::Skipped,
        Some(DoseStatus::Missed) => {
            return Err(
                args.bad("`status` must be taken or skipped; missed is only ever worked out")
            );
        }
    };
    let zone = ctx.zone();
    let now = Timestamp::now();
    let at = opt_moment(args, "at", &zone)?.unwrap_or(now);
    within(args, at, now, 30, 300)?;
    let amount = match args.opt_f64("amount") {
        None => None,
        Some(a) if a.is_finite() && a > 0.0 && a <= 1_000_000.0 => Some(a),
        Some(_) => return Err(args.bad("`amount` must be a positive number")),
    };
    let note = args.opt_str("note").map(|n| n.trim().to_string()).unwrap_or_default();
    if note.chars().count() > NOTE_CAP {
        return Err(args.bad(format!("`note` is longer than {NOTE_CAP} characters")));
    }

    // The same dose twice is a retried call, not two doses: a ten-minute
    // window either side is what "the same" means.
    let ten = SignedDuration::from_mins(10);
    let near = ctx.vault.list_doses(
        at.checked_sub(ten).unwrap_or(at),
        at.checked_add(ten).unwrap_or(at),
        Some(medication.id),
    )?;
    if let Some(same) = near.iter().find(|d| d.status == status) {
        return Err(args.bad(format!(
            "{} is already logged as {} at {} (id {}); nothing was added",
            medication.name,
            dose_word(status),
            Frame::read(ctx)?.at(same.at),
            same.id
        )));
    }

    // The due time this answers, when one is close: what makes a skipped
    // dose a skipped one and not a missing one.
    let date = at.to_zoned(zone.clone()).date();
    let due = ctx.vault.doses_due(date, ctx.tz).unwrap_or_default();
    let window = schedule::WINDOW_MINUTES * 60;
    let scheduled_at = due
        .iter()
        .filter(|d| d.medication_id == medication.id && d.dose.is_none())
        .min_by_key(|d| (d.due_at.as_second() - at.as_second()).abs())
        .filter(|d| (d.due_at.as_second() - at.as_second()).abs() <= window)
        .map(|d| d.due_at);

    let dose = Dose {
        id: DoseId::new(),
        medication_id: medication.id,
        scheduled_at,
        at,
        offset_min: Some(schedule::offset_at(scheduled_at.unwrap_or(at), &zone)),
        status,
        amount,
        origin: DoseOrigin::Assistant,
        note,
        key: String::new(),
        hidden: false,
        created_at: now,
        updated_at: now,
    };
    let saved = ctx.vault.log_dose(&dose)?;

    let local = at.to_zoned(zone);
    let label =
        format!("{}, {} at {}", medication.name, dose_word(status), local.strftime("%H:%M"));
    let mut out = done("logged", "dose", &label, saved.id.to_string())?;
    out["medication_id"] = json!(medication.id.to_string());
    out["status"] = json!(dose_word(status));
    out["at"] = json!(local.strftime("%Y-%m-%d %H:%M").to_string());
    out["answered_a_due_time"] = json!(scheduled_at.is_some());
    Ok(out)
}

pub(super) fn run_log_health_reading(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let raw = args.str("metric")?.trim().to_lowercase().replace([' ', '-'], "_");
    let metric = if raw == "blood_pressure" {
        Metric::BloodPressureSystolic
    } else {
        metric_arg(args, "metric")?
    };
    if !LOGGABLE.contains(&metric) {
        let allowed: Vec<&str> = LOGGABLE.iter().map(|m| m.key()).collect();
        return Err(args.bad(format!(
            "{} comes from their watch or phone and is not typed in. Readings that can be: {}",
            metric.info().name,
            allowed.join(", ")
        )));
    }
    let value = args
        .opt_f64("value")
        .filter(|v| v.is_finite() && *v > 0.0)
        .ok_or_else(|| args.bad("`value` is required and must be a positive number"))?;
    let second = args.opt_f64("second");
    match (metric, second) {
        (Metric::BloodPressureSystolic, None) => {
            return Err(args.bad("a blood pressure needs `second`: the bottom number"));
        }
        (Metric::BloodPressureSystolic, Some(s)) if !(s.is_finite() && s > 0.0) => {
            return Err(args.bad("`second` must be a positive number"));
        }
        (Metric::BloodPressureSystolic, Some(_)) => {}
        (_, Some(_)) => return Err(args.bad("`second` is only for blood pressure")),
        (_, None) => {}
    }

    let frame = Frame::read(ctx)?;
    let shown = frame.unit(metric);
    // Their own unit unless they said another one, which the vault converts
    // from: a model that heard "180 pounds" must not file it as kilograms.
    let unit = match args.opt_str("unit").map(str::trim) {
        Some(given) => {
            if units::to_canonical(metric, value, given).is_none() {
                return Err(args.bad(format!(
                    "{} cannot be given in {given:?}; use {shown}",
                    metric.info().name
                )));
            }
            given.to_string()
        }
        None => shown.clone(),
    };
    let now = Timestamp::now();
    let at = opt_moment(args, "at", &frame.zone)?.unwrap_or(now);
    within(args, at, now, 366, 300)?;

    ctx.vault.add_health_reading(&ManualReading {
        metric,
        at,
        value,
        unit: unit.clone(),
        second,
        tz: ctx.tz.to_string(),
    })?;

    let what = match second {
        Some(s) => format!("{}/{} {unit}", round(value, 2), round(s, 2)),
        None => format!("{} {unit}", round(value, 2)),
    };
    let name = if second.is_some() { "Blood pressure" } else { metric.info().name };
    // A sample has no id of its own, so there is none to name: the answer
    // carries what it was, and the interface reloads the section.
    Ok(json!({
        "ok": true,
        "action": "logged",
        "kind": "health reading",
        "name": format!("{name} {what}"),
        "metric": metric.key(),
        "at": frame.at(at),
    }))
}

pub(super) fn run_add_lab_result(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let name = one_line(args.str("name")?);
    if name.chars().count() > NAME_CAP {
        return Err(args.bad(format!("`name` is longer than {NAME_CAP} characters")));
    }
    let value = args.opt_f64("value");
    let result_text = args.opt_str("text").map(one_line).unwrap_or_default();
    if value.is_some() == !result_text.is_empty() {
        return Err(
            args.bad("give exactly one of `value` (a number) or `text` (a result in words)")
        );
    }
    if value.is_some_and(|v| !v.is_finite()) {
        return Err(args.bad("`value` must be a number"));
    }
    let (ref_low, ref_high) = (args.opt_f64("ref_low"), args.opt_f64("ref_high"));
    if let (Some(lo), Some(hi)) = (ref_low, ref_high)
        && lo > hi
    {
        return Err(args.bad("`ref_low` is above `ref_high`"));
    }
    let collected = args.opt_date("collected")?.unwrap_or(ctx.today);
    if collected > ctx.today {
        return Err(args.bad("`collected` is in the future"));
    }
    let document_id =
        args.opt_id::<jatayu_core::id::HealthDocumentId>("document_id", "health document")?;
    if let Some(id) = document_id {
        ctx.vault.get_health_document(id).map_err(|_| {
            args.bad(format!("no health document with id {id}. Call list_health_documents."))
        })?;
    }
    let short = |key: &str| -> Result<String> {
        let words = args.opt_str(key).map(one_line).unwrap_or_default();
        if words.chars().count() > NAME_CAP {
            return Err(args.bad(format!("`{key}` is longer than {NAME_CAP} characters")));
        }
        Ok(words)
    };
    let note = args.opt_str("note").map(|n| n.trim().to_string()).unwrap_or_default();
    if note.chars().count() > NOTE_CAP {
        return Err(args.bad(format!("`note` is longer than {NOTE_CAP} characters")));
    }

    // Flagged only by arithmetic against the lab's own range: no range, no
    // flag, and nothing here ever says a result is abnormal on its own.
    let flagged = match (value, ref_low, ref_high) {
        (Some(v), Some(lo), _) if v < lo => LabFlag::Low,
        (Some(v), _, Some(hi)) if v > hi => LabFlag::High,
        (Some(_), Some(_), _) | (Some(_), _, Some(_)) => LabFlag::Normal,
        _ => LabFlag::None,
    };
    let now = Timestamp::now();
    let lab = LabResult {
        id: LabResultId::new(),
        code: short("code")?,
        name: name.clone(),
        value,
        text: result_text,
        unit: short("unit")?,
        ref_low,
        ref_high,
        ref_text: String::new(),
        flag: flagged,
        collected,
        collected_at: None,
        lab: short("lab")?,
        panel: short("panel")?,
        document_id,
        origin: LabOrigin::Manual,
        note,
        created_at: now,
        updated_at: now,
    };
    let saved = ctx.vault.save_lab(&lab)?;

    let mut out = done("added", "lab result", &name, saved.id.to_string())?;
    out["collected"] = json!(collected.to_string());
    if let Some(v) = value {
        out["value"] = json!(v);
    }
    if flagged != LabFlag::None {
        out["flag"] = json!(flagged);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn a_meal_item_takes_numbers_as_numbers_or_strings_and_refuses_the_rest() {
        let entry = json!({ "name": "rice", "grams": 150, "kcal": "195", "fat_g": -1, "x": true });
        let entry = entry.as_object().unwrap();
        let v = json!({});
        let args = Args::new("log_meal", &v);
        assert_eq!(item_number(&args, entry, "grams", 0, MAX_GRAMS).unwrap(), Some(150.0));
        assert_eq!(item_number(&args, entry, "kcal", 0, MAX_NUTRIENT).unwrap(), Some(195.0));
        assert_eq!(item_number(&args, entry, "protein_g", 0, MAX_NUTRIENT).unwrap(), None);
        for bad in ["fat_g", "x"] {
            let err = item_number(&args, entry, bad, 2, MAX_NUTRIENT).unwrap_err().to_string();
            assert!(err.contains("item 3") && err.contains(bad), "{err}");
        }
    }
}
