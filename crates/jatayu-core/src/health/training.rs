//! The exercise library and what a training log adds up to.
//!
//! # The library
//!
//! free-exercise-db (Unlicense) is built into `data/exercises.json` by
//! `scripts/exercises.py`: 887 exercises with their primary and secondary
//! muscles, equipment, category and instructions, and about 170 marked
//! `common` as the staples of a gym and of home training. No images are
//! kept, so the table is small and works without a network. An exercise the
//! person adds is an [`super::OwnExercise`] kept in their settings.
//!
//! # What is worked out from sets
//!
//! A [`super::Workout`] may carry [`super::ExerciseLog`]s. Working, drop and
//! failure sets count; a warm-up does not. A primary muscle counts one set
//! per working set and a secondary half. The freshness model in
//! [`muscle_freshness`] is deliberately rough -- a way to read a week of
//! training, not a physiological measurement.

use super::{OwnExercise, SamplePoint, SetKind, WorkSet, Workout};
use crate::id::WorkoutId;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Span, Timestamp};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// `scripts/exercises.py`'s output.
const TABLE: &str = include_str!("../../data/exercises.json");
/// Short cues for the common exercises and every stretch: `scripts/exercises.py`
/// does not write these.
const CUES: &str = include_str!("../../data/exercise-cues.json");

/// The fewest of a query's words a [`best_exercise`] match must cover.
const MIN_COVER: f64 = 0.6;

/// The muscles the library knows, in the order every list uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Muscle {
    Abdominals,
    Abductors,
    Adductors,
    Biceps,
    Calves,
    Chest,
    Forearms,
    Glutes,
    Hamstrings,
    Lats,
    LowerBack,
    MiddleBack,
    Neck,
    Quadriceps,
    Shoulders,
    Traps,
    Triceps,
}

impl Muscle {
    pub const ALL: [Muscle; 17] = [
        Muscle::Abdominals,
        Muscle::Abductors,
        Muscle::Adductors,
        Muscle::Biceps,
        Muscle::Calves,
        Muscle::Chest,
        Muscle::Forearms,
        Muscle::Glutes,
        Muscle::Hamstrings,
        Muscle::Lats,
        Muscle::LowerBack,
        Muscle::MiddleBack,
        Muscle::Neck,
        Muscle::Quadriceps,
        Muscle::Shoulders,
        Muscle::Traps,
        Muscle::Triceps,
    ];

    /// The snake_case word the JSON uses.
    pub fn key(self) -> &'static str {
        match self {
            Muscle::Abdominals => "abdominals",
            Muscle::Abductors => "abductors",
            Muscle::Adductors => "adductors",
            Muscle::Biceps => "biceps",
            Muscle::Calves => "calves",
            Muscle::Chest => "chest",
            Muscle::Forearms => "forearms",
            Muscle::Glutes => "glutes",
            Muscle::Hamstrings => "hamstrings",
            Muscle::Lats => "lats",
            Muscle::LowerBack => "lower_back",
            Muscle::MiddleBack => "middle_back",
            Muscle::Neck => "neck",
            Muscle::Quadriceps => "quadriceps",
            Muscle::Shoulders => "shoulders",
            Muscle::Traps => "traps",
            Muscle::Triceps => "triceps",
        }
    }

    /// Plain words for a person reading the exercise or a summary.
    pub fn label(self) -> &'static str {
        match self {
            Muscle::Abdominals => "abdominals",
            Muscle::Abductors => "abductors",
            Muscle::Adductors => "adductors",
            Muscle::Biceps => "biceps",
            Muscle::Calves => "calves",
            Muscle::Chest => "chest",
            Muscle::Forearms => "forearms",
            Muscle::Glutes => "glutes",
            Muscle::Hamstrings => "hamstrings",
            Muscle::Lats => "lats",
            Muscle::LowerBack => "lower back",
            Muscle::MiddleBack => "middle back",
            Muscle::Neck => "neck",
            Muscle::Quadriceps => "quadriceps",
            Muscle::Shoulders => "shoulders",
            Muscle::Traps => "traps",
            Muscle::Triceps => "triceps",
        }
    }

    /// From the dataset's own spelling ("lower back", "middle back").
    fn from_dataset(text: &str) -> Option<Muscle> {
        match text.trim().to_lowercase().as_str() {
            "abdominals" => Some(Muscle::Abdominals),
            "abductors" => Some(Muscle::Abductors),
            "adductors" => Some(Muscle::Adductors),
            "biceps" => Some(Muscle::Biceps),
            "calves" => Some(Muscle::Calves),
            "chest" => Some(Muscle::Chest),
            "forearms" => Some(Muscle::Forearms),
            "glutes" => Some(Muscle::Glutes),
            "hamstrings" => Some(Muscle::Hamstrings),
            "lats" => Some(Muscle::Lats),
            "lower back" | "lower_back" => Some(Muscle::LowerBack),
            "middle back" | "middle_back" => Some(Muscle::MiddleBack),
            "neck" => Some(Muscle::Neck),
            "quadriceps" => Some(Muscle::Quadriceps),
            "shoulders" => Some(Muscle::Shoulders),
            "traps" => Some(Muscle::Traps),
            "triceps" => Some(Muscle::Triceps),
            _ => None,
        }
    }
}

/// How a set is measured, by default, for an exercise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Measure {
    #[default]
    WeightReps,
    Reps,
    Time,
    DistanceTime,
}

/// One exercise as the picker and a log name it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ExerciseInfo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub equipment: String,
    #[serde(default)]
    pub level: String,
    #[serde(default)]
    pub mechanic: String,
    #[serde(default)]
    pub primary: Vec<Muscle>,
    #[serde(default)]
    pub secondary: Vec<Muscle>,
    #[serde(default)]
    pub measure: Measure,
    #[serde(default)]
    pub common: bool,
    #[serde(default)]
    pub own: bool,
    #[serde(default)]
    pub instructions: Vec<String>,
    /// The three or four things worth remembering while doing it, short
    /// enough to read between sets. Empty where nobody has written any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cues: Vec<String>,
    /// Done one side at a time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sides: bool,
}

impl ExerciseInfo {
    /// Whether it is a stretch, held for a time. One of the person's own is
    /// when they called it one.
    pub fn is_stretch(&self) -> bool {
        self.measure == Measure::Time
            && (self.category == "stretching"
                || (self.own && self.name.to_lowercase().contains("stretch")))
    }

    /// Whether `name` is this one's own name, however it is written.
    pub fn goes_by(&self, name: &str) -> bool {
        compact(name) == compact(&self.name)
    }

    /// One of the person's own exercises, in the shape the picker draws.
    pub fn from_own(exercise: &OwnExercise) -> ExerciseInfo {
        ExerciseInfo {
            id: exercise.id.clone(),
            name: exercise.name.clone(),
            category: "custom".to_string(),
            equipment: exercise.equipment.clone(),
            level: String::new(),
            mechanic: String::new(),
            primary: exercise.primary.clone(),
            secondary: exercise.secondary.clone(),
            measure: exercise.measure,
            common: false,
            own: true,
            instructions: Vec::new(),
            cues: Vec::new(),
            sides: false,
        }
    }
}

/// One row of `data/exercises.json` as the script wrote it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawExercise {
    id: String,
    name: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    equipment: String,
    #[serde(default)]
    level: String,
    #[serde(default)]
    mechanic: Option<String>,
    #[serde(default)]
    primary_muscles: Vec<String>,
    #[serde(default)]
    secondary_muscles: Vec<String>,
    #[serde(default)]
    instructions: Vec<String>,
    #[serde(default)]
    common: bool,
}

/// What `data/exercise-cues.json` adds to a row: written for the app, where
/// the table is somebody else's.
#[derive(Default, Deserialize)]
struct Cues {
    #[serde(default)]
    cues: Vec<String>,
    #[serde(default)]
    sides: bool,
    /// Counted in reps, though the table files it with the stretches.
    #[serde(default)]
    reps: bool,
}

fn measure_for(category: &str, equipment: &str, name: &str) -> Measure {
    let lower = name.to_lowercase();
    if lower.contains("plank") || lower.contains("hold") || category == "stretching" {
        Measure::Time
    } else if category == "cardio" {
        Measure::DistanceTime
    } else if equipment == "body only" && matches!(category, "strength" | "plyometrics") {
        Measure::Reps
    } else {
        Measure::WeightReps
    }
}

fn parse_table() -> Vec<ExerciseInfo> {
    let raw: Vec<RawExercise> =
        serde_json::from_str(TABLE).expect("the exercise table is valid JSON");
    let mut cues: BTreeMap<String, Cues> =
        serde_json::from_str(CUES).expect("the exercise cues are valid JSON");
    raw.into_iter()
        .map(|r| {
            let muscles = |list: Vec<String>| -> Vec<Muscle> {
                list.into_iter().filter_map(|m| Muscle::from_dataset(&m)).collect()
            };
            let Cues { cues, sides, reps } = cues.remove(&r.id).unwrap_or_default();
            let measure =
                if reps { Measure::Reps } else { measure_for(&r.category, &r.equipment, &r.name) };
            ExerciseInfo {
                id: r.id,
                name: r.name,
                category: r.category,
                equipment: r.equipment,
                level: r.level,
                mechanic: r.mechanic.unwrap_or_default(),
                primary: muscles(r.primary_muscles),
                secondary: muscles(r.secondary_muscles),
                measure,
                common: r.common,
                own: false,
                instructions: r.instructions,
                cues,
                sides,
            }
        })
        .collect()
}

/// The bundled exercise library, parsed once.
pub fn library() -> &'static [ExerciseInfo] {
    static LIBRARY: OnceLock<Vec<ExerciseInfo>> = OnceLock::new();
    LIBRARY.get_or_init(parse_table)
}

/// One bundled exercise by id.
pub fn exercise(id: &str) -> Option<ExerciseInfo> {
    library().iter().find(|e| e.id == id).cloned()
}

fn tokens(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

fn compact(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn matches_muscle(info: &ExerciseInfo, muscle: Option<Muscle>) -> bool {
    match muscle {
        None => true,
        Some(m) => info.primary.contains(&m) || info.secondary.contains(&m),
    }
}

fn coverage(query_tokens: &[String], compact_name: &str) -> f64 {
    if query_tokens.is_empty() {
        return 1.0;
    }
    let hit = query_tokens.iter().filter(|t| compact_name.contains(t.as_str())).count() as f64;
    hit / query_tokens.len() as f64
}

/// What somebody means by a lift's bare name: the barbell one. The library has
/// no plain "Squat", and the shortest name with the word in it is a machine's.
/// Compacted, and without a plural's last letter.
const PLAIN_NAMES: &[(&str, &str)] = &[
    ("squat", "Barbell_Squat"),
    ("backsquat", "Barbell_Squat"),
    ("frontsquat", "Front_Barbell_Squat"),
    ("bench", "Barbell_Bench_Press_-_Medium_Grip"),
    ("benchpress", "Barbell_Bench_Press_-_Medium_Grip"),
    ("flatbench", "Barbell_Bench_Press_-_Medium_Grip"),
    ("inclinebench", "Barbell_Incline_Bench_Press_-_Medium_Grip"),
    ("inclinebenchpress", "Barbell_Incline_Bench_Press_-_Medium_Grip"),
    ("deadlift", "Barbell_Deadlift"),
    ("conventionaldeadlift", "Barbell_Deadlift"),
    ("rdl", "Romanian_Deadlift"),
    ("press", "Standing_Military_Press"),
    ("ohp", "Standing_Military_Press"),
    ("overheadpress", "Standing_Military_Press"),
    ("strictpress", "Standing_Military_Press"),
    ("militarypress", "Standing_Military_Press"),
    ("row", "Bent_Over_Barbell_Row"),
    ("barbellrow", "Bent_Over_Barbell_Row"),
    ("bentoverrow", "Bent_Over_Barbell_Row"),
    ("pendlayrow", "Bent_Over_Barbell_Row"),
    ("hipthrust", "Barbell_Hip_Thrust"),
];

/// The library's id for a lift's bare name, or `None` for any other words.
fn plain_name(compact_query: &str) -> Option<&'static str> {
    let singular = compact_query.strip_suffix('s').unwrap_or(compact_query);
    let known = |name: &str| name == compact_query || name == singular;
    PLAIN_NAMES.iter().find(|(name, _)| known(name)).map(|(_, id)| *id)
}

struct Ranked {
    info: ExerciseInfo,
    /// The very name, and then the one a bare name means.
    exact: u8,
    coverage: f64,
    common: bool,
}

fn rank(
    items: impl IntoIterator<Item = ExerciseInfo>,
    query: &str,
    muscle: Option<Muscle>,
    common_only: bool,
    plain: Option<&str>,
) -> Vec<ExerciseInfo> {
    let query_tokens = tokens(query);
    let query_compact = compact(query);
    let mut ranked: Vec<Ranked> = items
        .into_iter()
        .filter(|e| !common_only || e.common)
        .filter(|e| matches_muscle(e, muscle))
        .filter_map(|e| {
            if query_tokens.is_empty() {
                let common = e.common;
                return Some(Ranked { info: e, exact: 0, coverage: 1.0, common });
            }
            let compact_name = compact(&e.name);
            let meant = plain == Some(e.id.as_str());
            let coverage = coverage(&query_tokens, &compact_name);
            if coverage <= 0.0 && !meant {
                return None;
            }
            let exact = if !query_compact.is_empty() && compact_name == query_compact {
                2
            } else {
                u8::from(meant)
            };
            let common = e.common;
            Some(Ranked { info: e, exact, coverage, common })
        })
        .collect();
    ranked.sort_by(|a, b| {
        b.exact
            .cmp(&a.exact)
            .then_with(|| b.coverage.total_cmp(&a.coverage))
            .then_with(|| b.common.cmp(&a.common))
            .then_with(|| a.info.name.len().cmp(&b.info.name.len()))
            .then_with(|| a.info.name.cmp(&b.info.name))
    });
    ranked.into_iter().map(|r| r.info).collect()
}

/// Search the bundled library by words, optionally one muscle and only the
/// common exercises, with an exact name first and common ones preferred.
pub fn search_exercises(
    query: &str,
    muscle: Option<Muscle>,
    common_only: bool,
    limit: usize,
) -> Vec<ExerciseInfo> {
    search_with_own(query, muscle, common_only, limit, &[])
}

/// As [`search_exercises`], including the person's own exercises.
pub fn search_with_own(
    query: &str,
    muscle: Option<Muscle>,
    common_only: bool,
    limit: usize,
    own: &[OwnExercise],
) -> Vec<ExerciseInfo> {
    if limit == 0 {
        return Vec::new();
    }
    let items = library().iter().cloned().chain(own.iter().map(ExerciseInfo::from_own));
    let plain = plain_name(&compact(query));
    rank(items, query, muscle, common_only, plain).into_iter().take(limit).collect()
}

/// The bundled exercise a name means: the best match covering most of the
/// name, or `None` when nothing covers enough of it to be trusted.
pub fn best_exercise(name: &str) -> Option<ExerciseInfo> {
    plain_name(&compact(name)).and_then(exercise).or_else(|| nearest_exercise(name))
}

/// Whether words say which exercise, and not only to stretch: "Stretch" and "10
/// minutes of stretching" name none.
pub fn names_an_exercise(what: &str) -> bool {
    const VAGUE: &[&str] = &[
        "stretch",
        "stretches",
        "stretching",
        "mobility",
        "full",
        "whole",
        "body",
        "min",
        "mins",
        "minute",
        "minutes",
        "of",
        "and",
        "a",
        "the",
        "some",
        "light",
        "easy",
        "gentle",
        "static",
        "dynamic",
    ];
    what.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w.chars().any(char::is_alphabetic) && !VAGUE.contains(&w))
}

/// What a bare name was filed under before it meant the barbell's lift, for a
/// history with nothing in it under `id`: "bench press" was the machine's.
/// `None` for any other name.
pub fn once_filed_as(name: &str, id: &str) -> Option<String> {
    let plain = plain_name(&compact(name)).is_some_and(|plain| plain == id);
    let before = nearest_exercise(name).filter(|_| plain)?;
    (before.id != id).then_some(before.id)
}

/// The closest in the library by its words alone.
fn nearest_exercise(name: &str) -> Option<ExerciseInfo> {
    let query_tokens = tokens(name);
    if query_tokens.is_empty() {
        return None;
    }
    let ranked = rank(library().iter().cloned(), name, None, false, None);
    ranked.into_iter().find(|info| {
        let compact_name = compact(&info.name);
        coverage(&query_tokens, &compact_name) >= MIN_COVER
    })
}

// ---- what training adds up to ------------------------------------------------

/// One muscle's working-set volume over a range.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MuscleVolume {
    pub muscle: Muscle,
    pub sets: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_trained: Option<Timestamp>,
}

/// How recovered a muscle looks right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Freshness {
    Fresh,
    Recovering,
    Fatigued,
}

/// One muscle's freshness and when it should be fresh again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MuscleState {
    pub muscle: Muscle,
    pub fatigue: f64,
    pub state: Freshness,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovered_at: Option<Timestamp>,
}

/// One past session for one exercise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ExerciseSession {
    pub workout_id: WorkoutId,
    pub at: Timestamp,
    pub sets: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub best_e1rm: Option<f64>,
    pub volume_kg: f64,
}

/// The kind of personal record a row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum PersonalRecordKind {
    HeaviestWeight,
    BestE1rm,
    MostReps,
    LongestDistance,
    LongestDuration,
    FastestPace,
}

/// One best-ever number for an exercise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct PersonalRecord {
    pub exercise: String,
    pub name: String,
    pub kind: PersonalRecordKind,
    pub value: f64,
    pub at: Timestamp,
    pub workout_id: WorkoutId,
}

/// Training load over the last weeks and how the last week compares with
/// the usual one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum LoadBand {
    Building,
    Steady,
    Easing,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TrainingLoad {
    pub acute: f64,
    pub chronic: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratio: Option<f64>,
    pub band: LoadBand,
    pub by_day: Vec<(Date, f64)>,
}

/// Everything the training screen and tool read in one answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct TrainingSummary {
    pub volume: Vec<MuscleVolume>,
    pub freshness: Vec<MuscleState>,
    pub records: Vec<PersonalRecord>,
    pub load: TrainingLoad,
    pub sessions: Vec<Workout>,
}

/// Minutes in the five heart-rate zones for a workout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WorkoutZones {
    pub max_hr: f64,
    pub minutes: [f64; 5],
}

fn log_muscles(log: &super::ExerciseLog, own: &[OwnExercise]) -> (Vec<Muscle>, Vec<Muscle>) {
    if let Some(info) = exercise(&log.exercise) {
        return (info.primary, info.secondary);
    }
    if let Some(owned) = own.iter().find(|e| e.id == log.exercise) {
        return (owned.primary.clone(), owned.secondary.clone());
    }
    (Vec::new(), Vec::new())
}

/// A stretch is good for a muscle and is no set of work for it.
fn is_stretch(log: &super::ExerciseLog, own: &[OwnExercise]) -> bool {
    exercise(&log.exercise)
        .or_else(|| own.iter().find(|e| e.id == log.exercise).map(ExerciseInfo::from_own))
        .is_some_and(|info| info.is_stretch())
}

fn set_at(workout: &Workout, set: &WorkSet) -> Timestamp {
    set.done_at.unwrap_or(workout.end)
}

fn half_life_hours(muscle: Muscle) -> f64 {
    match muscle {
        Muscle::Quadriceps
        | Muscle::Hamstrings
        | Muscle::Glutes
        | Muscle::LowerBack
        | Muscle::Chest
        | Muscle::Lats
        | Muscle::MiddleBack => 30.0,
        _ => 20.0,
    }
}

/// Working-set volume per muscle over `from..=to`: a primary muscle counts
/// one set and a secondary half, warm-ups and stretches do not count, and every
/// muscle is listed, zero included.
pub fn muscle_volume(workouts: &[Workout], from: Timestamp, to: Timestamp) -> Vec<MuscleVolume> {
    muscle_volume_with_own(workouts, from, to, &[])
}

/// As [`muscle_volume`], resolving logs of the person's own exercises from
/// their settings.
pub fn muscle_volume_with_own(
    workouts: &[Workout],
    from: Timestamp,
    to: Timestamp,
    own: &[OwnExercise],
) -> Vec<MuscleVolume> {
    let mut sets: BTreeMap<Muscle, f64> = Muscle::ALL.iter().map(|&m| (m, 0.0)).collect();
    let mut last: BTreeMap<Muscle, Timestamp> = BTreeMap::new();
    for workout in workouts {
        for log in workout.exercises.iter().filter(|log| !is_stretch(log, own)) {
            let (primary, secondary) = log_muscles(log, own);
            let secondary: Vec<Muscle> =
                secondary.into_iter().filter(|m| !primary.contains(m)).collect();
            for set in &log.sets {
                if set.kind == SetKind::Warmup {
                    continue;
                }
                let at = set_at(workout, set);
                if at < from || at > to {
                    continue;
                }
                for &m in &primary {
                    *sets.entry(m).or_insert(0.0) += 1.0;
                    last.entry(m).and_modify(|t| *t = (*t).max(at)).or_insert(at);
                }
                for &m in &secondary {
                    *sets.entry(m).or_insert(0.0) += 0.5;
                    last.entry(m).and_modify(|t| *t = (*t).max(at)).or_insert(at);
                }
            }
        }
    }
    Muscle::ALL
        .iter()
        .map(|&muscle| MuscleVolume {
            muscle,
            sets: sets.get(&muscle).copied().unwrap_or(0.0),
            last_trained: last.get(&muscle).copied(),
        })
        .collect()
}

/// A rough model of how recovered each muscle is from the sets logged:
/// each counted set adds a share (1 primary, 0.5 secondary) times effort
/// (from RPE, 0.6 to 1.25, or 1 with none), decaying by half every
/// [`half_life_hours`]. Ten hard sets is fully fatigued. Read it as a rough
/// guide, not a measurement.
pub fn muscle_freshness(workouts: &[Workout], now: Timestamp) -> Vec<MuscleState> {
    muscle_freshness_with_own(workouts, now, &[])
}

/// As [`muscle_freshness`], resolving logs of the person's own exercises
/// from their settings.
pub fn muscle_freshness_with_own(
    workouts: &[Workout],
    now: Timestamp,
    own: &[OwnExercise],
) -> Vec<MuscleState> {
    let mut sum: BTreeMap<Muscle, f64> = Muscle::ALL.iter().map(|&m| (m, 0.0)).collect();
    for workout in workouts {
        for log in workout.exercises.iter().filter(|log| !is_stretch(log, own)) {
            let (primary, secondary) = log_muscles(log, own);
            let secondary: Vec<Muscle> =
                secondary.into_iter().filter(|m| !primary.contains(m)).collect();
            for set in &log.sets {
                if set.kind == SetKind::Warmup {
                    continue;
                }
                let at = set_at(workout, set);
                if at > now {
                    continue;
                }
                let hours = (now.as_second() - at.as_second()).max(0) as f64 / 3600.0;
                let effort = set.rpe.map(|r| (r / 8.0).clamp(0.6, 1.25)).unwrap_or(1.0);
                for &m in &primary {
                    let decay = 0.5_f64.powf(hours / half_life_hours(m));
                    *sum.entry(m).or_insert(0.0) += effort * decay;
                }
                for &m in &secondary {
                    let decay = 0.5_f64.powf(hours / half_life_hours(m));
                    *sum.entry(m).or_insert(0.0) += 0.5 * effort * decay;
                }
            }
        }
    }
    Muscle::ALL
        .iter()
        .map(|&muscle| {
            let energy = sum.get(&muscle).copied().unwrap_or(0.0) / 10.0;
            let fatigue = energy.clamp(0.0, 1.0);
            let state = if fatigue < 0.3 {
                Freshness::Fresh
            } else if fatigue < 0.7 {
                Freshness::Recovering
            } else {
                Freshness::Fatigued
            };
            let recovered_at = if energy > 0.3 {
                let hours = half_life_hours(muscle) * (energy / 0.3).log2();
                let secs = (hours * 3600.0).round() as i64;
                now.checked_add(SignedDuration::from_secs(secs.max(0))).ok()
            } else {
                None
            };
            MuscleState { muscle, fatigue, state, recovered_at }
        })
        .collect()
}

/// Epley's estimate of a one-rep maximum: `weight × (1 + reps/30)` for one
/// to twelve reps.
pub fn one_rep_max(weight_kg: f64, reps: u32) -> Option<f64> {
    if !(weight_kg.is_finite() && weight_kg > 0.0) || !(1..=12).contains(&reps) {
        return None;
    }
    Some(weight_kg * (1.0 + f64::from(reps) / 30.0))
}

/// One exercise's sessions, newest first, with the working sets counted,
/// the best estimated one-rep max and the total weight moved.
pub fn exercise_history(
    workouts: &[Workout],
    exercise: &str,
    limit: usize,
) -> Vec<ExerciseSession> {
    if limit == 0 {
        return Vec::new();
    }
    let mut sessions: Vec<ExerciseSession> = Vec::new();
    for workout in workouts {
        for log in &workout.exercises {
            if log.exercise != exercise && !log.name.eq_ignore_ascii_case(exercise) {
                continue;
            }
            let working: Vec<&WorkSet> =
                log.sets.iter().filter(|s| s.kind != SetKind::Warmup).collect();
            let best_e1rm = working
                .iter()
                .filter_map(|s| one_rep_max(s.weight_kg?, s.reps?))
                .fold(None, |best: Option<f64>, v| Some(best.map_or(v, |b| b.max(v))));
            let volume_kg =
                working.iter().filter_map(|s| Some(s.weight_kg? * f64::from(s.reps?))).sum();
            sessions.push(ExerciseSession {
                workout_id: workout.id,
                at: workout.start,
                sets: working.len() as u32,
                best_e1rm,
                volume_kg,
            });
        }
    }
    sessions.sort_by_key(|s| std::cmp::Reverse(s.at));
    sessions.truncate(limit);
    sessions
}

/// All-time bests for each exercise: heaviest working weight, best estimated
/// one-rep max and most reps; and for runs and walks of at least a kilometre,
/// the longest distance, longest duration and fastest pace; newest record
/// first.
pub fn records(workouts: &[Workout]) -> Vec<PersonalRecord> {
    struct Best {
        name: String,
        weight: Option<PersonalRecord>,
        e1rm: Option<PersonalRecord>,
        reps: Option<PersonalRecord>,
    }
    struct ActivityBest {
        key: &'static str,
        name: &'static str,
        distance: Option<PersonalRecord>,
        duration: Option<PersonalRecord>,
        pace: Option<PersonalRecord>,
    }
    let mut ordered: Vec<&Workout> = workouts.iter().collect();
    ordered.sort_by_key(|w| (w.start, w.id));
    let mut bests: BTreeMap<String, Best> = BTreeMap::new();
    let mut activity_bests: BTreeMap<&'static str, ActivityBest> = BTreeMap::new();
    for workout in ordered {
        if let Some((key, name)) = activity_record_name(workout.activity)
            && let Some(distance) = workout.distance_m.filter(|d| d.is_finite() && *d >= 1_000.0)
        {
            let entry = activity_bests.entry(key).or_insert_with(|| ActivityBest {
                key,
                name,
                distance: None,
                duration: None,
                pace: None,
            });
            let at = workout.end;
            let (key, name) = (entry.key, entry.name);
            let consider = |slot: &mut Option<PersonalRecord>, kind, value: f64, higher: bool| {
                if !value.is_finite() || value <= 0.0 {
                    return;
                }
                let better = match slot.as_ref() {
                    None => true,
                    Some(held) if higher => value > held.value,
                    Some(held) => value < held.value,
                };
                if better {
                    *slot = Some(PersonalRecord {
                        exercise: key.to_string(),
                        name: name.to_string(),
                        kind,
                        value,
                        at,
                        workout_id: workout.id,
                    });
                }
            };
            consider(&mut entry.distance, PersonalRecordKind::LongestDistance, distance, true);
            let seconds = (workout.end.as_second() - workout.start.as_second()) as f64;
            if seconds > 0.0 {
                consider(&mut entry.duration, PersonalRecordKind::LongestDuration, seconds, true);
                let pace = seconds / (distance / 1_000.0);
                consider(&mut entry.pace, PersonalRecordKind::FastestPace, pace, false);
            }
        }
        for log in &workout.exercises {
            let entry = bests.entry(log.exercise.clone()).or_insert_with(|| Best {
                name: log.name.clone(),
                weight: None,
                e1rm: None,
                reps: None,
            });
            if entry.name.is_empty() && !log.name.is_empty() {
                entry.name = log.name.clone();
            }
            for set in &log.sets {
                if set.kind == SetKind::Warmup {
                    continue;
                }
                let at = set_at(workout, set);
                let consider = |slot: &mut Option<PersonalRecord>, kind, value: f64| {
                    if value <= 0.0 {
                        return;
                    }
                    if slot.as_ref().is_none_or(|held| value > held.value) {
                        *slot = Some(PersonalRecord {
                            exercise: log.exercise.clone(),
                            name: log.name.clone(),
                            kind,
                            value,
                            at,
                            workout_id: workout.id,
                        });
                    }
                };
                if let Some(weight) = set.weight_kg {
                    consider(&mut entry.weight, PersonalRecordKind::HeaviestWeight, weight);
                }
                if let (Some(weight), Some(reps)) = (set.weight_kg, set.reps)
                    && let Some(e1rm) = one_rep_max(weight, reps)
                {
                    consider(&mut entry.e1rm, PersonalRecordKind::BestE1rm, e1rm);
                }
                if let Some(reps) = set.reps {
                    consider(&mut entry.reps, PersonalRecordKind::MostReps, f64::from(reps));
                }
            }
        }
    }
    let mut out: Vec<PersonalRecord> = Vec::new();
    for (_, best) in bests {
        out.extend(best.weight);
        out.extend(best.e1rm);
        out.extend(best.reps);
    }
    for (_, best) in activity_bests {
        out.extend(best.distance);
        out.extend(best.duration);
        out.extend(best.pace);
    }
    out.sort_by(|a, b| {
        b.at.cmp(&a.at)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| kind_order(a.kind).cmp(&kind_order(b.kind)))
    });
    out
}

/// The key and label an activity uses for its distance records; only runs
/// and walks carry them.
fn activity_record_name(activity: super::Activity) -> Option<(&'static str, &'static str)> {
    match activity {
        super::Activity::Running => Some(("running", "Running")),
        super::Activity::Walking => Some(("walking", "Walking")),
        _ => None,
    }
}

fn kind_order(kind: PersonalRecordKind) -> u8 {
    match kind {
        PersonalRecordKind::HeaviestWeight => 0,
        PersonalRecordKind::BestE1rm => 1,
        PersonalRecordKind::MostReps => 2,
        PersonalRecordKind::LongestDistance => 3,
        PersonalRecordKind::LongestDuration => 4,
        PersonalRecordKind::FastestPace => 5,
    }
}

/// Load points for one workout: effort (1 to 10) times its minutes. Effort
/// comes from the workout's own effort, else from its average heart rate
/// against resting and maximum heart rate, else the mean RPE of its sets,
/// else 5.
pub fn session_load(workout: &Workout, profile_age: Option<u32>, resting_hr: Option<f64>) -> f64 {
    let minutes = ((workout.end.as_second() - workout.start.as_second()).max(0) as f64) / 60.0;
    let max_hr = profile_age.map_or(190.0, |age| 208.0 - 0.7 * f64::from(age));
    let rest = resting_hr.filter(|v| v.is_finite() && *v > 0.0).unwrap_or(60.0);
    let from_hr = workout.avg_hr.filter(|hr| hr.is_finite()).and_then(|avg| {
        if max_hr > rest {
            Some((1.0 + 9.0 * ((avg - rest) / (max_hr - rest)).clamp(0.0, 1.0)).clamp(1.0, 10.0))
        } else {
            None
        }
    });
    let mean_rpe = {
        let all: Vec<f64> = workout
            .exercises
            .iter()
            .flat_map(|e| e.sets.iter())
            .filter_map(|s| s.rpe.filter(|r| r.is_finite() && (1.0..=10.0).contains(r)))
            .collect();
        if all.is_empty() {
            None
        } else {
            Some((all.iter().sum::<f64>() / all.len() as f64).clamp(1.0, 10.0))
        }
    };
    let effort = workout
        .effort
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(1.0, 10.0))
        .or(from_hr)
        .or(mean_rpe)
        .unwrap_or(5.0);
    effort * minutes
}

fn workout_date(workout: &Workout) -> Date {
    let shifted = workout
        .start
        .checked_add(SignedDuration::from_mins(i64::from(workout.offset_min)))
        .unwrap_or(workout.start);
    shifted.to_zoned(TimeZone::UTC).date()
}

fn minus_days(date: Date, days: i64) -> Date {
    date.checked_sub(Span::new().days(days)).unwrap_or(date)
}

/// Training load over the last 56 days: the last seven days' sum (`acute`),
/// the last twenty-eight divided by four (`chronic`), the acute/chronic
/// ratio and its band, and each day's load oldest first.
pub fn training_load(
    workouts: &[Workout],
    today: Date,
    profile_age: Option<u32>,
    resting_hr: Option<f64>,
) -> TrainingLoad {
    let first = minus_days(today, 55);
    let by_day = daily_loads(workouts, first, today, profile_age, resting_hr);
    let day_sum = |days: i64| -> f64 {
        let start = minus_days(today, days - 1);
        by_day.iter().filter(|(d, _)| *d >= start).map(|(_, v)| *v).sum()
    };
    let acute = day_sum(7);
    let chronic = day_sum(28) / 4.0;
    let ratio = (chronic > 0.0).then(|| acute / chronic);
    let band = match ratio {
        None => LoadBand::Unknown,
        Some(r) if r > 1.3 => LoadBand::Building,
        Some(r) if r < 0.8 => LoadBand::Easing,
        Some(_) => LoadBand::Steady,
    };
    TrainingLoad { acute, chronic, ratio, band, by_day }
}

/// Each day's training load over `from..=to`, oldest first, with a zero for
/// a day without a session.
pub fn daily_loads(
    workouts: &[Workout],
    from: Date,
    to: Date,
    profile_age: Option<u32>,
    resting_hr: Option<f64>,
) -> Vec<(Date, f64)> {
    let mut loads: BTreeMap<Date, f64> = BTreeMap::new();
    for workout in workouts {
        let date = workout_date(workout);
        if date < from || date > to {
            continue;
        }
        *loads.entry(date).or_insert(0.0) += session_load(workout, profile_age, resting_hr);
    }
    let mut by_day = Vec::new();
    let mut d = from;
    while d <= to {
        by_day.push((d, loads.get(&d).copied().unwrap_or(0.0)));
        match d.tomorrow() {
            Ok(next) => d = next,
            Err(_) => break,
        }
    }
    by_day
}

/// Maximum heart rate for zones: from age when known (`208 − 0.7 × age`),
/// else the highest measured maximum of the last year's workouts when it is
/// at least 150, else 190.
pub fn max_heart_rate(age: Option<u32>, workouts: &[Workout], today: Date) -> f64 {
    if let Some(age) = age {
        return 208.0 - 0.7 * f64::from(age);
    }
    let cutoff = today.checked_sub(Span::new().years(1)).unwrap_or(today);
    let highest = workouts
        .iter()
        .filter(|w| {
            let date = workout_date(w);
            date <= today && date >= cutoff
        })
        .filter_map(|w| w.max_hr.filter(|h| h.is_finite() && *h > 0.0))
        .fold(0.0_f64, f64::max);
    if highest >= 150.0 { highest } else { 190.0 }
}

/// Minutes in each heart-rate zone (50–60%, 60–70%, 70–80%, 80–90%, and
/// 90%+ of `max_hr`) for samples over `start..end`. Each sample lasts until
/// the next one, capped at sixty seconds; below 50% counts in no zone.
pub fn hr_zones(
    samples: &[SamplePoint],
    start: Timestamp,
    end: Timestamp,
    max_hr: f64,
) -> [f64; 5] {
    let mut minutes = [0.0_f64; 5];
    if end <= start || !(max_hr.is_finite() && max_hr > 0.0) {
        return minutes;
    }
    let mut ordered: Vec<&SamplePoint> =
        samples.iter().filter(|s| s.start < end && (s.end > start || s.start >= start)).collect();
    ordered.sort_by_key(|s| s.start);
    for (i, sample) in ordered.iter().enumerate() {
        if !sample.value.is_finite() {
            continue;
        }
        let next = ordered.get(i + 1).map(|s| s.start);
        let capped =
            sample.start.checked_add(SignedDuration::from_secs(60)).unwrap_or(sample.start);
        let until_next = next.map_or(end, |n| n.min(end));
        let from = sample.start.max(start);
        let to = capped.min(until_next).min(end);
        if to <= from {
            continue;
        }
        let share = sample.value / max_hr;
        if share < 0.5 {
            continue;
        }
        let zone = if share < 0.6 {
            0
        } else if share < 0.7 {
            1
        } else if share < 0.8 {
            2
        } else if share < 0.9 {
            3
        } else {
            4
        };
        minutes[zone] += (to.as_second() - from.as_second()) as f64 / 60.0;
    }
    minutes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::{Activity, ExerciseLog};
    use crate::id::WorkoutId;

    fn ts(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    fn workout(id: WorkoutId, start: &str, minutes: i64, logs: Vec<ExerciseLog>) -> Workout {
        let start_ts = ts(start);
        Workout {
            id,
            activity: Activity::StrengthTraining,
            name: String::new(),
            start: start_ts,
            end: start_ts + SignedDuration::from_mins(minutes),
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
            key: String::new(),
            hidden: false,
            created_at: start_ts,
            updated_at: start_ts,
            exercises: logs,
        }
    }

    fn log(exercise: &str, name: &str, sets: Vec<WorkSet>) -> ExerciseLog {
        ExerciseLog {
            exercise: exercise.into(),
            name: name.into(),
            sets,
            note: String::new(),
            plan: None,
        }
    }

    fn set(reps: Option<u32>, weight: Option<f64>, kind: SetKind, at: Option<&str>) -> WorkSet {
        WorkSet {
            reps,
            weight_kg: weight,
            seconds: None,
            metres: None,
            rpe: None,
            kind,
            done_at: at.map(ts),
        }
    }

    #[test]
    fn the_table_parses_whole_with_measures_by_category_and_name() {
        let lib = library();
        assert_eq!(lib.len(), 887);
        assert!(lib.iter().filter(|e| e.common).count() >= 150);
        for e in lib {
            assert!(!e.id.is_empty() && !e.name.is_empty(), "{:?}", e.id);
            assert!(!e.primary.is_empty(), "{} has no primary muscle", e.id);
            assert!(!e.own, "{} is not one of their own", e.id);
        }
        let measure = |id: &str| exercise(id).expect(id).measure;
        assert_eq!(measure("Barbell_Squat"), Measure::WeightReps);
        assert_eq!(measure("Pushups"), Measure::Reps);
        assert_eq!(measure("Plank"), Measure::Time);
        assert_eq!(measure("Side_Bridge"), Measure::Reps);
        assert_eq!(measure("Childs_Pose"), Measure::Time);
        assert_eq!(measure("Running_Treadmill"), Measure::DistanceTime);
        assert_eq!(measure_for("strength", "body only", "Wall Hold"), Measure::Time);
    }

    #[test]
    fn searches_find_the_exercises_a_person_names() {
        let top = |q: &str| search_exercises(q, None, false, 5);
        for (query, expected) in [
            ("bench press", "bench"),
            ("squat", "squat"),
            ("deadlift", "deadlift"),
            ("pull up", "pull"),
            ("push-up", "push"),
            ("plank", "plank"),
        ] {
            let found = top(query);
            assert!(!found.is_empty(), "{query} found nothing");
            assert!(
                found[0].name.to_lowercase().contains(expected),
                "{query} first was {}",
                found[0].name
            );
        }
        let best = |q: &str| best_exercise(q).unwrap_or_else(|| panic!("{q} found nothing")).name;
        assert!(best("bench press").to_lowercase().contains("bench press"));
        assert!(best("squat").to_lowercase().contains("squat"));
        assert!(best("deadlift").to_lowercase().contains("deadlift"));
        assert!(best("pull up").to_lowercase().contains("pull"));
        assert!(best("push-up").to_lowercase().contains("push"));
        assert!(best("plank").to_lowercase().contains("plank"));
        assert!(best_exercise("zzzz nonsense").is_none());
        // A bare name is the barbell's, which goes up by the plate, and not a
        // machine's with the word in it.
        for (_, id) in PLAIN_NAMES {
            assert_eq!(exercise(id).unwrap_or_else(|| panic!("no {id}")).equipment, "barbell");
        }
        for (name, id) in [
            ("Squat", "Barbell_Squat"),
            ("back squats", "Barbell_Squat"),
            ("Overhead press", "Standing_Military_Press"),
            ("OHP", "Standing_Military_Press"),
            ("Barbell row", "Bent_Over_Barbell_Row"),
            ("Bench press", "Barbell_Bench_Press_-_Medium_Grip"),
            ("deadlifts", "Barbell_Deadlift"),
            ("Hack squat", "Hack_Squat"),
            ("Goblet squat", "Goblet_Squat"),
            ("Leg press", "Leg_Press"),
        ] {
            assert_eq!(best_exercise(name).unwrap().id, id, "{name}");
            assert_eq!(top(name)[0].id, id, "{name}");
        }
        // What was logged by such a name before is where it was put then.
        let once = |name: &str, id: &str| once_filed_as(name, id);
        assert_eq!(once("Squat", "Barbell_Squat").as_deref(), Some("Hack_Squat"));
        assert_eq!(once("Squat", "own:1"), None, "an exercise of their own by that name");
        assert_eq!(once("Leg press", "Leg_Press"), None);
        assert!(search_exercises("", Some(Muscle::Chest), true, 10).iter().all(|e| e.common
            && (e.primary.contains(&Muscle::Chest) || e.secondary.contains(&Muscle::Chest))));
    }

    #[test]
    fn volume_counts_primary_once_secondary_half_and_skips_warmups() {
        let start = ts("2026-09-08T08:00:00Z");
        let end = ts("2026-09-08T09:00:00Z");
        let man = workout(
            WorkoutId::new(),
            "2026-09-08T08:00:00Z",
            30,
            vec![log(
                "Barbell_Bench_Press_-_Medium_Grip",
                "Barbell Bench Press - Medium Grip",
                vec![
                    set(Some(8), Some(80.0), SetKind::Warmup, Some("2026-09-08T08:02:00Z")),
                    set(Some(8), Some(80.0), SetKind::Working, Some("2026-09-08T08:10:00Z")),
                    set(Some(7), Some(85.0), SetKind::Working, Some("2026-09-08T08:15:00Z")),
                    set(Some(6), Some(70.0), SetKind::Drop, Some("2026-09-08T08:20:00Z")),
                ],
            )],
        );
        let volume = muscle_volume(&[man], start, end);
        assert_eq!(volume.len(), Muscle::ALL.len());
        let chest = volume.iter().find(|v| v.muscle == Muscle::Chest).unwrap();
        assert_eq!(chest.sets, 3.0, "warm-up did not count");
        assert_eq!(chest.last_trained, Some(ts("2026-09-08T08:20:00Z")));
        let triceps = volume.iter().find(|v| v.muscle == Muscle::Triceps).unwrap();
        assert_eq!(triceps.sets, 1.5, "secondary counts half");
        let calves = volume.iter().find(|v| v.muscle == Muscle::Calves).unwrap();
        assert_eq!(calves.sets, 0.0);
    }

    #[test]
    fn freshness_decays_by_half_life_and_says_when_fresh_again() {
        let at = ts("2026-09-08T08:00:00Z");
        let later = at + SignedDuration::from_hours(30);
        let man = workout(
            WorkoutId::new(),
            "2026-09-08T08:00:00Z",
            60,
            vec![log(
                "Barbell_Squat",
                "Barbell Squat",
                (0..10)
                    .map(|i| {
                        set(
                            Some(5),
                            Some(100.0),
                            SetKind::Working,
                            Some(&format!("2026-09-08T08:{:02}:00Z", 10 + i)),
                        )
                    })
                    .collect(),
            )],
        );
        let now = muscle_freshness(std::slice::from_ref(&man), at + SignedDuration::from_hours(1));
        let quads = now.iter().find(|m| m.muscle == Muscle::Quadriceps).unwrap();
        assert!(quads.fatigue > 0.9 && quads.state == Freshness::Fatigued, "{quads:?}");
        assert!(quads.recovered_at.is_some());
        let half =
            muscle_freshness(std::slice::from_ref(&man), later + SignedDuration::from_hours(1));
        let quads = half.iter().find(|m| m.muscle == Muscle::Quadriceps).unwrap();
        assert!(
            (quads.fatigue
                - now.iter().find(|m| m.muscle == Muscle::Quadriceps).unwrap().fatigue * 0.5)
                .abs()
                < 0.08,
            "{quads:?}"
        );
        let fresh = muscle_freshness(&[man], at + SignedDuration::from_hours(200));
        assert_eq!(
            fresh.iter().find(|m| m.muscle == Muscle::Quadriceps).unwrap().state,
            Freshness::Fresh
        );
        assert_eq!(
            fresh.iter().find(|m| m.muscle == Muscle::Quadriceps).unwrap().recovered_at,
            None
        );
    }

    #[test]
    fn one_rep_max_is_epley_for_one_to_twelve_reps() {
        assert_eq!(one_rep_max(100.0, 1), Some(100.0 * (1.0 + 1.0 / 30.0)));
        assert_eq!(one_rep_max(80.0, 5), Some(80.0 * (1.0 + 5.0 / 30.0)));
        assert_eq!(one_rep_max(80.0, 0), None);
        assert_eq!(one_rep_max(80.0, 13), None);
        assert_eq!(one_rep_max(0.0, 5), None);
    }

    #[test]
    fn history_records_and_load_read_a_week_of_sets() {
        let day = date_of("2026-09-08");
        let w = workout(
            WorkoutId::new(),
            "2026-09-08T08:00:00Z",
            30,
            vec![log(
                "Barbell_Squat",
                "Barbell Squat",
                vec![
                    set(Some(5), Some(100.0), SetKind::Working, Some("2026-09-08T08:10:00Z")),
                    set(Some(5), Some(100.0), SetKind::Working, Some("2026-09-08T08:15:00Z")),
                ],
            )],
        );
        let history = exercise_history(std::slice::from_ref(&w), "Barbell_Squat", 5);
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].sets, 2);
        assert_eq!(history[0].volume_kg, 1000.0);
        let best = one_rep_max(100.0, 5).unwrap();
        assert!((history[0].best_e1rm.unwrap() - best).abs() < 1e-9);

        let recs = records(std::slice::from_ref(&w));
        assert!(
            recs.iter().any(|r| r.kind == PersonalRecordKind::HeaviestWeight && r.value == 100.0)
        );
        assert!(recs.iter().any(|r| r.kind == PersonalRecordKind::MostReps && r.value == 5.0));
        assert!(recs.iter().any(|r| r.kind == PersonalRecordKind::BestE1rm));

        // Effort defaults to 5 with no effort, heart rate or RPE.
        assert_eq!(session_load(&w, None, None), 5.0 * 30.0);
        let mut with_hr = w.clone();
        with_hr.avg_hr = Some(130.0);
        let load = session_load(&with_hr, Some(40), Some(60.0));
        let max: f64 = 208.0 - 0.7 * 40.0;
        let share: f64 = ((130.0 - 60.0) / (max - 60.0)).clamp(0.0, 1.0);
        let effort = 1.0 + 9.0 * share;
        assert!((load - effort * 30.0).abs() < 1e-9);

        let mut with_rpe = w.clone();
        with_rpe.avg_hr = None;
        with_rpe.effort = None;
        with_rpe.exercises[0].sets[0].rpe = Some(8.0);
        with_rpe.exercises[0].sets[1].rpe = Some(10.0);
        assert_eq!(session_load(&with_rpe, None, None), 9.0 * 30.0);

        let load = training_load(std::slice::from_ref(&w), day, Some(40), Some(60.0));
        assert_eq!(load.acute, 5.0 * 30.0);
        assert_eq!(load.chronic, 5.0 * 30.0 / 4.0);
        assert_eq!(load.band, LoadBand::Building);
    }

    fn date_of(s: &str) -> Date {
        s.parse().unwrap()
    }

    #[test]
    fn training_load_adds_the_last_seven_and_twentyeight_days() {
        let today = date_of("2026-09-28");
        let mut workouts = Vec::new();
        for (day, minutes) in [("2026-09-28", 10), ("2026-09-25", 10), ("2026-09-10", 20)] {
            let start = format!("{day}T08:00:00Z");
            let mut w = workout(WorkoutId::new(), &start, 0, Vec::new());
            w.end = w.start + SignedDuration::from_mins(minutes);
            w.effort = Some(6.0);
            workouts.push(w);
        }
        let load = training_load(&workouts, today, None, None);
        assert_eq!(load.acute, 120.0);
        assert_eq!(load.chronic, 240.0 / 4.0);
        assert_eq!(load.ratio, Some(120.0 / 60.0));
        assert_eq!(load.band, LoadBand::Building);
        assert_eq!(load.by_day.len(), 56);
        assert_eq!(load.by_day.last().unwrap().0, today);
        let empty = training_load(&[], today, None, None);
        assert_eq!(empty.band, LoadBand::Unknown);
        assert_eq!(empty.ratio, None);
    }

    #[test]
    fn heart_rate_zones_cap_each_sample_at_a_minute() {
        let start = ts("2026-09-08T08:00:00Z");
        let end = ts("2026-09-08T08:10:00Z");
        let point = |at: &str, value: f64| SamplePoint {
            start: ts(at),
            end: ts(at),
            value,
            source: "Watch".into(),
        };
        let max = 200.0;
        let samples = vec![
            point("2026-09-08T08:00:00Z", 110.0), // 55% Z1, lasts 60s
            point("2026-09-08T08:01:00Z", 130.0), // 65% Z2, until next
            point("2026-09-08T08:01:30Z", 150.0), // 75% Z3, 90s until next -> 60s
            point("2026-09-08T08:03:00Z", 190.0), // 95% Z5
            point("2026-09-08T08:03:20Z", 60.0),  // 30% below zone
        ];
        let zones = hr_zones(&samples, start, end, max);
        assert!((zones[0] - 1.0).abs() < 1e-9, "{zones:?}");
        assert!((zones[1] - 0.5).abs() < 1e-9, "{zones:?}");
        assert!((zones[2] - 1.0).abs() < 1e-9, "{zones:?}");
        assert!((zones[3] - 0.0).abs() < 1e-9, "{zones:?}");
        assert!((zones[4] - (1.0 / 3.0)).abs() < 1e-9, "{zones:?}");
        assert_eq!(max_heart_rate(Some(40), &[], start.to_zoned(TimeZone::UTC).date()), 180.0);
        assert_eq!(max_heart_rate(None, &[], start.to_zoned(TimeZone::UTC).date()), 190.0);
    }
}
