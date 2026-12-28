//! Health settings, own exercises, training routines, the food-lookup keys, and
//! checking what a person typed.

use super::*;
use crate::error::{Error, Result};
use crate::health::{
    ActivityGoals, HEALTH_KEYS_OWNER_KIND, HealthKeys, HealthKeysInfo, HealthSettings, HealthUnits,
    MAX_CONNECTOR_STATE, OwnExercise, RoutineItem, TrainingRoutine,
    training::{self, ExerciseInfo},
};
use crate::sitting::{PlannedSets, measure_of};
use crate::store::JournalStore;
use crate::store::health::HealthStore;
use crate::vault::Vault;

impl Vault {
    // ---- settings -------------------------------------------------------

    pub fn health_settings(&self) -> Result<HealthSettings> {
        self.with_health(|h| self.settings_in(h))
    }

    /// The stored settings, or, when none have been saved, the defaults in the
    /// units of the person's time zone. Every write that starts from the
    /// settings reads them here, so the first save of anything keeps the
    /// region's units and not metric ones. Safe under a held lock, because
    /// [`Vault::zone_name`] reads only its cache.
    pub(super) fn settings_in(&self, health: &dyn HealthStore) -> Result<HealthSettings> {
        Ok(match health.saved_health_settings()? {
            Some(settings) => settings,
            None => HealthSettings {
                units: HealthUnits::for_zone(&self.zone_name()),
                ..HealthSettings::default()
            },
        })
    }

    /// Checked (units are known spellings, goals and targets positive, a
    /// priority list at most 50 names of at most 200 characters, stale
    /// hours at most 720) and saved. Priority names are trimmed and blanks
    /// and repeats dropped, so the list a person sees is the one that
    /// ranks. The stored own exercises and routines are kept as they are:
    /// only their own commands change them, so a window holding stale
    /// settings cannot undo one.
    pub fn save_health_settings(&self, settings: &HealthSettings) -> Result<()> {
        self.writable()?;
        let checked = checked_settings(settings)?;
        self.write_in(&self.gates.health, |u| {
            let health = u.health()?;
            let held = health.health_settings()?;
            let next =
                HealthSettings { exercises: held.exercises, routines: held.routines, ..checked };
            health.put_health_settings(&next)
        })
    }

    /// Save one of the person's own exercises, minting an id when it is new.
    /// The stored settings are read and written in one locked write, so
    /// another window's stale save cannot undo it.
    pub fn save_own_exercise(&self, exercise: &OwnExercise) -> Result<OwnExercise> {
        self.writable()?;
        let mut cleaned = exercise.clone();
        cleaned.id = match exercise.id.trim() {
            "" => format!("own:{}", uuid::Uuid::now_v7()),
            id => id.to_string(),
        };
        cleaned.name = name_text("an exercise’s name", &exercise.name)?;
        cleaned.equipment = person_text("an exercise’s equipment", &exercise.equipment, MAX_NAME)?;
        if cleaned.primary.len() + cleaned.secondary.len() > 50 {
            return Err(Error::Invalid("an exercise has too many muscles".into()));
        }
        let saved = cleaned.clone();
        self.write_in(&self.gates.health, |u| {
            let health = u.health()?;
            let mut settings = self.settings_in(health)?;
            match settings.exercises.iter().position(|e| e.id == saved.id) {
                Some(at) => settings.exercises[at] = saved.clone(),
                None => {
                    if settings.exercises.len() >= MAX_OWN_EXERCISES {
                        return Err(Error::Invalid("too many own exercises".into()));
                    }
                    settings.exercises.push(saved.clone());
                }
            }
            health.put_health_settings(&checked_settings(&settings)?)
        })?;
        Ok(cleaned)
    }

    /// Remove one of the person's own exercises from their settings.
    pub fn delete_own_exercise(&self, id: &str) -> Result<()> {
        self.writable()?;
        let id = id.trim();
        if id.is_empty() {
            return Err(Error::Invalid("an exercise id can’t be blank".into()));
        }
        self.write_in(&self.gates.health, |u| {
            let health = u.health()?;
            let mut settings = self.settings_in(health)?;
            let before = settings.exercises.len();
            settings.exercises.retain(|e| e.id != id);
            if settings.exercises.len() == before {
                return Err(Error::Invalid("no such exercise".into()));
            }
            health.put_health_settings(&checked_settings(&settings)?)
        })
    }

    /// What the library, or the person's own list, knows of an exercise by its
    /// id or, with none, by its name. Nothing for words that only say to
    /// stretch: any stretch would answer to them.
    pub fn exercise_known(&self, id: &str, name: &str) -> Result<Option<ExerciseInfo>> {
        if let Some(known) = training::exercise(id) {
            return Ok(Some(known));
        }
        let own = self.health_settings()?.exercises.into_iter().find(|e| {
            (!id.is_empty() && e.id == id) || e.name.trim().eq_ignore_ascii_case(name.trim())
        });
        Ok(own.as_ref().map(ExerciseInfo::from_own).or_else(|| {
            training::names_an_exercise(name).then(|| training::best_exercise(name)).flatten()
        }))
    }

    /// The exercise an item of a routine is by its name: one of theirs, the
    /// library's, or else one of theirs from now on.
    fn exercise_named(&self, item: &RoutineItem) -> Result<String> {
        let name = item.name.trim();
        let own = self.health_settings()?.exercises;
        if let Some(own) = own.into_iter().find(|e| e.name.trim().eq_ignore_ascii_case(name)) {
            return Ok(own.id);
        }
        if let Some(known) = training::best_exercise(name) {
            return Ok(known.id);
        }
        let planned = PlannedSets {
            reps: item.reps,
            weight_kg: item.weight_kg,
            seconds: item.seconds.map(|s| s.round() as u32),
            ..PlannedSets::default()
        };
        Ok(self.own_exercise(name, measure_of(None, &planned)))
    }

    /// Save one workout routine, minting an id when it is new. An exercise
    /// typed by its name alone is looked up by it.
    pub fn save_training_routine(&self, routine: &TrainingRoutine) -> Result<TrainingRoutine> {
        self.writable()?;
        let mut named = routine.clone();
        for item in &mut named.items {
            if item.exercise.trim().is_empty() && !item.name.trim().is_empty() {
                item.exercise = self.exercise_named(item)?;
            }
        }
        let mut cleaned = cleaning_routine(&named)?;
        if cleaned.id.is_empty() {
            cleaned.id = format!("routine:{}", uuid::Uuid::now_v7());
        }
        let saved = cleaned.clone();
        self.write_in(&self.gates.health, |u| {
            let health = u.health()?;
            let mut settings = self.settings_in(health)?;
            match settings.routines.iter().position(|r| r.id == saved.id) {
                Some(at) => settings.routines[at] = saved.clone(),
                None => {
                    if settings.routines.len() >= MAX_ROUTINES {
                        return Err(Error::Invalid("too many routines".into()));
                    }
                    settings.routines.push(saved.clone());
                }
            }
            health.put_health_settings(&checked_settings(&settings)?)
        })?;
        Ok(cleaned)
    }

    /// Remove one workout routine from the person's settings.
    pub fn delete_training_routine(&self, id: &str) -> Result<()> {
        self.writable()?;
        let id = id.trim();
        if id.is_empty() {
            return Err(Error::Invalid("a routine id can’t be blank".into()));
        }
        self.write_in(&self.gates.health, |u| {
            let health = u.health()?;
            let mut settings = self.settings_in(health)?;
            let before = settings.routines.len();
            settings.routines.retain(|r| r.id != id);
            if settings.routines.len() == before {
                return Err(Error::Invalid("no such routine".into()));
            }
            health.put_health_settings(&checked_settings(&settings)?)
        })
    }

    // ---- keys -----------------------------------------------------------

    /// Whether a food-lookup key is set, and its last four characters when
    /// it is long enough to show them safely. Never the key.
    pub fn health_keys_info(&self) -> Result<HealthKeysInfo> {
        Ok(match self.read(|u| read_keys(u.store.as_ref()))? {
            Some(keys) if !keys.fdc_key.is_empty() => {
                HealthKeysInfo { fdc_key_set: true, fdc_key_hint: hint(&keys.fdc_key) }
            }
            _ => HealthKeysInfo::default(),
        })
    }

    /// Store the vault's food-lookup key, replacing any before. A blank one
    /// is the same as none, since an empty key means the shared `DEMO_KEY`.
    pub fn save_health_keys(&self, keys: &HealthKeys) -> Result<()> {
        self.writable()?;
        let fdc_key = keys.fdc_key.trim();
        if fdc_key.is_empty() {
            return self.clear_health_keys();
        }
        if fdc_key.len() > MAX_KEY || !fdc_key.chars().all(|c| c.is_ascii_graphic()) {
            return Err(Error::Invalid("that doesn’t look like a FoodData Central key".into()));
        }
        let bytes = serde_json::to_vec(&HealthKeys { fdc_key: fdc_key.to_string() })
            .map_err(|_| Error::Invalid("couldn’t encrypt the key".into()))?;
        self.with_secrets(|s| s.put_secret(HEALTH_KEYS_OWNER_KIND, KEYS_OWNER_ID, &bytes))
    }

    pub fn clear_health_keys(&self) -> Result<()> {
        self.writable()?;
        self.with_secrets(|s| s.delete_secret(HEALTH_KEYS_OWNER_KIND, KEYS_OWNER_ID))
    }

    /// The keys themselves -- only for code about to call a food lookup.
    /// Never fails for want of one: with none set the key is empty, which a
    /// lookup reads as `DEMO_KEY`.
    pub fn health_keys_access(&self) -> Result<HealthKeys> {
        Ok(self.read(|u| read_keys(u.store.as_ref()))?.unwrap_or_default())
    }
}

/// The settings as they will be stored: every part checked, priority names
/// trimmed and tidied.
pub(super) fn checked_settings(settings: &HealthSettings) -> Result<HealthSettings> {
    let units = &settings.units;
    known_unit("glucose", &units.glucose, GLUCOSE_UNITS)?;
    known_unit("weight", &units.weight, WEIGHT_UNITS)?;
    if let Some(lifting) = &units.lifting {
        known_unit("what you lift", lifting, WEIGHT_UNITS)?;
    }
    known_unit("distance", &units.distance, DISTANCE_UNITS)?;
    known_unit("energy", &units.energy, ENERGY_UNITS)?;
    known_unit("temperature", &units.temperature, TEMPERATURE_UNITS)?;
    known_unit("length", &units.length, LENGTH_UNITS)?;

    let ActivityGoals { move_kcal, exercise_min, stand_hours, steps, sleep_hours } = settings.goals;
    positive("the move goal", move_kcal)?;
    positive("the exercise goal", exercise_min)?;
    positive("the stand goal", stand_hours)?;
    positive("the step goal", steps)?;
    positive("the sleep goal", sleep_hours)?;
    if stand_hours > 24.0 || sleep_hours > 24.0 {
        return Err(Error::Invalid("a day has only 24 hours".into()));
    }

    let n = &settings.nutrition;
    let targets = [
        ("the calorie target", n.kcal),
        ("the protein target", n.protein_g),
        ("the carbohydrate target", n.carbs_g),
        ("the fat target", n.fat_g),
        ("the fibre target", n.fiber_g),
        ("the sodium target", n.sodium_mg),
        ("the carbohydrate target per meal", n.carbs_per_meal_g),
        ("the low glucose threshold", settings.glucose_low),
        ("the high glucose threshold", settings.glucose_high),
    ];
    for (what, target) in targets {
        if let Some(value) = target {
            positive(what, value)?;
        }
    }
    if let (Some(low), Some(high)) = (settings.glucose_low, settings.glucose_high)
        && low >= high
    {
        return Err(Error::Invalid("the low glucose threshold must be below the high one".into()));
    }

    if settings.stale_hours > MAX_STALE_HOURS {
        return Err(Error::Invalid(format!(
            "a quiet source can be waited for at most {MAX_STALE_HOURS} hours, or 0 never to warn"
        )));
    }

    let mut checked = settings.clone();
    checked.priority = priority_names(&settings.priority)?;
    checked.priority_by_metric.clear();
    for (metric, names) in &settings.priority_by_metric {
        let names = priority_names(names)?;
        if !names.is_empty() {
            checked.priority_by_metric.insert(*metric, names);
        }
    }
    Ok(checked)
}

fn known_unit(what: &str, value: &str, known: &[&str]) -> Result<()> {
    if known.contains(&value) {
        return Ok(());
    }
    Err(Error::Invalid(format!("{what} can be shown in {}", known.join(" or "))))
}

fn positive(what: &str, value: f64) -> Result<()> {
    if value.is_finite() && value > 0.0 {
        return Ok(());
    }
    Err(Error::Invalid(format!("{what} must be a number above zero")))
}

/// A source priority list: names trimmed, blanks and repeats dropped, at
/// most [`MAX_PRIORITY_NAMES`] of at most [`MAX_NAME`] characters.
fn priority_names(names: &[String]) -> Result<Vec<String>> {
    let mut kept: Vec<String> = Vec::new();
    for name in names {
        let name = name.trim();
        if name.is_empty() || kept.iter().any(|k| k == name) {
            continue;
        }
        if name.chars().count() > MAX_NAME {
            return Err(Error::Invalid(format!(
                "a source’s name can be at most {MAX_NAME} characters"
            )));
        }
        kept.push(name.to_string());
    }
    if kept.len() > MAX_PRIORITY_NAMES {
        return Err(Error::Invalid(format!("at most {MAX_PRIORITY_NAMES} sources can be ranked")));
    }
    Ok(kept)
}

/// A string a person typed, trimmed and no longer than `max` characters.
pub(super) fn person_text(what: &str, text: &str, max: usize) -> Result<String> {
    let trimmed = text.trim();
    if trimmed.chars().count() > max {
        return Err(Error::Invalid(format!("{what} can be at most {max} characters")));
    }
    Ok(trimmed.to_string())
}

/// As [`person_text`] for a name: required, and at most [`MAX_NAME`].
pub(super) fn name_text(what: &str, text: &str) -> Result<String> {
    let name = person_text(what, text, MAX_NAME)?;
    if name.is_empty() {
        return Err(Error::Invalid(format!("{what} can’t be blank")));
    }
    Ok(name)
}

/// Outside text, trimmed and cut to at most `max` characters rather than
/// refused: a device with a long name should not fail a push.
pub(super) fn capped(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}

// ---- the food-lookup keys ----------------------------------------------------

/// The sealed food-lookup keys, or `None`, including on a backend with no
/// secret store.
fn read_keys(store: &dyn JournalStore) -> Result<Option<HealthKeys>> {
    let Some(secrets) = store.secrets() else { return Ok(None) };
    match secrets.get_secret(HEALTH_KEYS_OWNER_KIND, KEYS_OWNER_ID)? {
        Some(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            // A fixed message: serde's own would quote the decrypted bytes.
            .map_err(|_| Error::Invalid("the stored food-lookup key couldn’t be read".into())),
        None => Ok(None),
    }
}

/// A connector's state turned into the bytes that are sealed: anything the
/// connector keeps, as long as it is not larger than any real one.
pub(super) fn sealed_state(state: &serde_json::Value) -> Result<Vec<u8>> {
    let bytes = serde_json::to_vec(state)
        .map_err(|_| Error::Invalid("couldn’t encrypt the sign-in".into()))?;
    if bytes.len() > MAX_CONNECTOR_STATE {
        return Err(Error::Invalid("that connection keeps more than Jatayu will seal".into()));
    }
    Ok(bytes)
}

/// The last four characters of a key, for telling keys apart -- or nothing
/// for one so short that four characters would be much of it.
fn hint(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 8 {
        return String::new();
    }
    chars[chars.len() - 4..].iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_with_a_wrong_unit_or_a_goal_of_nothing_are_refused() {
        assert!(checked_settings(&HealthSettings::default()).is_ok());

        let mut bad = HealthSettings::default();
        bad.units.weight = "stone".into();
        assert_eq!(checked_settings(&bad).unwrap_err().code(), "invalid");

        let mut bad = HealthSettings::default();
        bad.goals.steps = 0.0;
        assert!(checked_settings(&bad).is_err());
        bad.goals.steps = f64::NAN;
        assert!(checked_settings(&bad).is_err());

        let bad = HealthSettings { stale_hours: MAX_STALE_HOURS + 1, ..Default::default() };
        assert!(checked_settings(&bad).is_err());

        let bad = HealthSettings {
            glucose_low: Some(180.0),
            glucose_high: Some(70.0),
            ..Default::default()
        };
        assert!(checked_settings(&bad).is_err(), "a low above the high");
    }

    #[test]
    fn a_priority_list_is_trimmed_deduplicated_and_bounded() {
        let names = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            priority_names(&names(&["  Apple Watch ", "", "iPhone", "Apple Watch"])).unwrap(),
            ["Apple Watch", "iPhone"]
        );
        let many: Vec<String> = (0..=MAX_PRIORITY_NAMES).map(|i| format!("device {i}")).collect();
        assert!(priority_names(&many).is_err());
        assert!(priority_names(&["x".repeat(MAX_NAME + 1)]).is_err());
    }

    #[test]
    fn only_a_long_enough_key_shows_its_last_four_characters() {
        assert_eq!(hint("abcd1234"), "");
        assert_eq!(hint("abcdefgh12345678"), "5678");
    }
}
