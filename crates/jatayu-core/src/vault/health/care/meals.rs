//! Foods, meals and what they add up to.

use super::*;
use crate::error::{Error, Result};
use crate::files::{RefKind, RefOwner};
use crate::health::{
    Food, Meal, MealItem, MealResponse, Metric, Nutrients, NutritionDay, Stat, glucose, nutrition,
};
use crate::id::{FileId, FoodId, MealId};
use crate::record::RecordKind;
use crate::trash::Trashed;
use crate::trash::health::{TrashedFood, TrashedMeal};
use crate::vault::Vault;
use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp};
use std::collections::{BTreeMap, BTreeSet, HashSet};

impl Vault {
    // ---- foods and meals ------------------------------------------------

    /// Foods whose name, brand or barcode contains `query` (case-folded);
    /// all of them, most recently used first, for an empty one.
    pub fn list_foods(&self, query: &str) -> Result<Vec<Food>> {
        let needle = query.trim().to_lowercase();
        self.with_health(|h| {
            let mut foods = h.list_foods()?;
            if !needle.is_empty() {
                foods.retain(|food| {
                    [&food.name, &food.brand, &food.barcode]
                        .iter()
                        .any(|field| field.to_lowercase().contains(&needle))
                });
            }
            Ok(foods)
        })
    }

    /// Insert or update. How often and when a food was last used belongs to
    /// the meals that named it, so an edit keeps the stored count, and a new
    /// food starts at none whatever the caller sent.
    pub fn save_food(&self, food: &Food) -> Result<Food> {
        self.writable()?;
        let mut food = food.clone();
        clean_food(&mut food)?;
        let saved = self.write_in(&self.gates.health, |u| {
            let health = health_of(u.store.as_ref())?;
            let now = Timestamp::now();
            match existing(health.get_food(food.id))? {
                Some(stored) => {
                    food.created_at = stored.created_at;
                    food.last_used = stored.last_used;
                    food.use_count = stored.use_count;
                }
                None => {
                    food.created_at = now;
                    food.last_used = None;
                    food.use_count = 0;
                }
            }
            food.updated_at = now;
            health.put_food(&food)?;
            Ok(food.clone())
        })?;
        self.wrote(RecordKind::Food, saved.id);
        Ok(saved)
    }

    pub fn delete_food(&self, id: FoodId) -> Result<()> {
        self.writable()?;
        if let Some(food) = self.with_health(|h| existing(h.get_food(id)))? {
            self.keep_deleted(
                id.to_string(),
                food.name.clone(),
                None,
                Trashed::Food(TrashedFood { food }),
            )?;
        }
        self.write_in(&self.gates.health, |u| health_of(u.store.as_ref())?.delete_food(id))?;
        self.wrote(RecordKind::Food, id);
        Ok(())
    }

    pub fn list_meals(&self, from: Timestamp, to: Timestamp) -> Result<Vec<Meal>> {
        self.with_health(|h| h.meals(from, to))
    }

    /// Insert or update. Each food it names has its last use and count
    /// moved on -- the last use to the meal's time if that is later, the
    /// count by one -- but only for a food the meal did not name before, so
    /// a new meal counts all its foods and an edit counts only the ones it
    /// adds. A food that no longer exists is skipped.
    pub fn save_meal(&self, meal: &Meal) -> Result<Meal> {
        self.writable()?;
        let mut meal = meal.clone();
        meal.name = person_text("a meal's name", &meal.name, MAX_NAME)?;
        meal.note = person_text("a note", &meal.note, MAX_NOTES)?;
        if meal.items.len() > MAX_ITEMS {
            return Err(Error::Invalid(format!("a meal can have at most {MAX_ITEMS} foods")));
        }
        if meal.offset_min.unsigned_abs() > MAX_OFFSET_MIN {
            return Err(Error::Invalid("a time zone is at most 18 hours from UTC".into()));
        }
        for item in &mut meal.items {
            clean_item(item)?;
        }
        // Only a photo new to the meal is checked: one it already carries
        // may since have been put in the trash in Files, and that is no
        // reason to refuse fixing a typo in its name.
        if let Some(photo) = meal.photo {
            let carried =
                self.with_health(|h| Ok(existing(h.get_meal(meal.id))?.and_then(|m| m.photo)))?;
            if carried != Some(photo) {
                self.health_files(&[photo])?;
            }
        }
        let (saved, used, before_photo) = self.write_in(&self.gates.health, |u| {
            let health = health_of(u.store.as_ref())?;
            let now = Timestamp::now();
            let stored = existing(health.get_meal(meal.id))?;
            let before_photo = stored.as_ref().and_then(|s| s.photo);
            meal.created_at = stored.as_ref().map_or(now, |s| s.created_at);
            meal.updated_at = now;
            let before: HashSet<FoodId> =
                stored.iter().flat_map(|s| &s.items).filter_map(|i| i.food_id).collect();
            let named: BTreeSet<FoodId> = meal
                .items
                .iter()
                .filter_map(|i| i.food_id)
                .filter(|f| !before.contains(f))
                .collect();
            health.put_meal(&meal)?;
            let mut used = Vec::new();
            for id in named {
                let Some(mut food) = existing(health.get_food(id))? else { continue };
                if food.last_used.is_none_or(|last| last < meal.at) {
                    food.last_used = Some(meal.at);
                }
                food.use_count = food.use_count.saturating_add(1);
                health.put_food(&food)?;
                used.push(id);
            }
            Ok((meal.clone(), used, before_photo))
        })?;
        self.track_file_refs(RefOwner::new(RefKind::Meal, saved.id), saved.photo);
        if let Some(old) = before_photo.filter(|old| saved.photo != Some(*old)) {
            self.release_health_files(&[old]);
        }
        self.wrote(RecordKind::Meal, saved.id);
        for food in &used {
            self.wrote(RecordKind::Food, food);
        }
        Ok(saved)
    }

    /// Delete it. Its photograph goes to the Files trash unless something
    /// else refers to it (see [`Vault::release_health_files`]).
    ///
    /// Kept in Recently deleted first, and then its photograph stays held:
    /// letting go of it waits for the entry to go for good (see
    /// [`Vault::release_meal_photo`]), so the picture is still there when the
    /// meal is put back.
    pub fn delete_meal(&self, id: MealId) -> Result<()> {
        self.writable()?;
        let mut kept = false;
        if let Some(meal) = self.with_health(|h| existing(h.get_meal(id)))? {
            let title = if meal.name.trim().is_empty() {
                crate::vault::trash::untitled(crate::trash::TrashKind::Meal)
            } else {
                meal.name.clone()
            };
            kept = self
                .keep_deleted(
                    id.to_string(),
                    title,
                    Some(meal.at.to_string()),
                    Trashed::Meal(TrashedMeal { meal }),
                )?
                .is_some();
        }
        let photo = self.write_in(&self.gates.health, |u| {
            let h = health_of(u.store.as_ref())?;
            let photo = existing(h.get_meal(id))?.and_then(|m| m.photo);
            h.delete_meal(id)?;
            Ok(photo)
        })?;
        if !kept {
            self.release_meal_photo(id, photo);
        }
        self.wrote(RecordKind::Meal, id);
        Ok(())
    }

    /// Let go of a deleted meal's photograph: its reference goes, and the
    /// file with it unless something else holds it. Called straight away for
    /// a delete that kept nothing, and when its Recently deleted entry goes.
    pub(in crate::vault) fn release_meal_photo(&self, id: MealId, photo: Option<FileId>) {
        self.drop_file_refs(RefOwner::new(RefKind::Meal, id));
        self.release_health_files(&photo.into_iter().collect::<Vec<_>>());
    }

    pub(in crate::vault) fn restore_food(&self, kept: TrashedFood) -> Result<()> {
        self.writable()?;
        self.write_in(&self.gates.health, |u| health_of(u.store.as_ref())?.put_food(&kept.food))?;
        self.wrote(RecordKind::Food, kept.food.id);
        Ok(())
    }

    /// The meal, with its photograph's reference held again (it was never
    /// let go of, but a sweep that rebuilt the table in between may have).
    pub(in crate::vault) fn restore_meal(&self, kept: TrashedMeal) -> Result<()> {
        self.writable()?;
        self.write_in(&self.gates.health, |u| health_of(u.store.as_ref())?.put_meal(&kept.meal))?;
        self.track_file_refs(RefOwner::new(RefKind::Meal, kept.meal.id), kept.meal.photo);
        self.wrote(RecordKind::Meal, kept.meal.id);
        Ok(())
    }

    /// Each local day of `from..=to`: what was logged here, and what other
    /// apps wrote to the phone (each dietary metric's daily sum).
    pub fn health_nutrition(&self, from: Date, to: Date, tz: &str) -> Result<Vec<NutritionDay>> {
        range_days(from, to)?;
        let zone = zone_of(tz, &self.zone())?;
        let (start, end) = day_bounds(from, to, &zone);
        // A day either side, so a meal near midnight is read whichever way
        // the local day falls; `nutrition::days` cuts them to the local days.
        let margin = SignedDuration::from_secs(24 * 3600);
        let (from_t, to_t) =
            (start.checked_sub(margin).unwrap_or(start), end.checked_add(margin).unwrap_or(end));
        let (meals, doses, medications) = self.with_health(|h| {
            Ok((h.meals(from_t, to_t)?, h.doses(from_t, to_t, None)?, h.list_medications()?))
        })?;
        let mut imported = BTreeMap::new();
        for metric in nutrition::DIETARY_METRICS {
            imported.insert(*metric, self.health_daily(*metric, Stat::Sum, from, to, tz)?);
        }
        Ok(nutrition::days(&meals, &doses, &medications, &imported, from, to, &zone))
    }

    /// What glucose did after a meal: the readings from half an hour before
    /// it to three hours after.
    pub fn meal_response(&self, id: MealId) -> Result<MealResponse> {
        let meal = self.with_health(|h| h.get_meal(id))?;
        let before = SignedDuration::from_secs(30 * 60);
        let after = SignedDuration::from_secs(3 * 3600);
        let from = meal.at.checked_sub(before).unwrap_or(meal.at);
        let to = meal.at.checked_add(after).unwrap_or(meal.at);
        let points = self.health_samples(Metric::BloodGlucose, from, to)?;
        Ok(glucose::meal_response(&meal, &points))
    }
}

fn clean_nutrients(nutrients: &mut Nutrients) -> Result<()> {
    for (what, value) in [
        ("energy", nutrients.kcal),
        ("protein", nutrients.protein_g),
        ("carbohydrate", nutrients.carbs_g),
        ("fat", nutrients.fat_g),
    ] {
        not_negative(what, value)?;
    }
    for (what, value) in [
        ("fiber", nutrients.fiber_g),
        ("sugar", nutrients.sugar_g),
        ("saturated fat", nutrients.sat_fat_g),
        ("sodium", nutrients.sodium_mg),
    ] {
        opt_not_negative(what, value)?;
    }
    if nutrients.extra.len() > MAX_ITEMS {
        return Err(Error::Invalid(format!("at most {MAX_ITEMS} other nutrients can be kept")));
    }
    let mut extra = BTreeMap::new();
    for (name, value) in std::mem::take(&mut nutrients.extra) {
        let name = person_text("a nutrient's name", &name, MAX_SHORT)?;
        if !name.is_empty() {
            extra.insert(name, not_negative("a nutrient", value)?);
        }
    }
    nutrients.extra = extra;
    Ok(())
}

fn clean_food(food: &mut Food) -> Result<()> {
    food.name = name_text("a food's name", &food.name)?;
    food.brand = person_text("a brand", &food.brand, MAX_NAME)?;
    food.barcode = person_text("a barcode", &food.barcode, MAX_SHORT)?;
    clean_nutrients(&mut food.per_100g)?;
    if food.servings.len() > MAX_ITEMS {
        return Err(Error::Invalid(format!("a food can have at most {MAX_ITEMS} servings")));
    }
    for serving in &mut food.servings {
        serving.name = name_text("a serving's name", &serving.name)?;
        serving.grams = positive("a serving's weight", serving.grams)?;
    }
    Ok(())
}

fn clean_item(item: &mut MealItem) -> Result<()> {
    item.name = name_text("a food's name", &item.name)?;
    item.amount = not_negative("an amount", item.amount)?;
    item.unit = person_text("a unit", &item.unit, MAX_SHORT)?;
    item.grams = opt_not_negative("a weight", item.grams)?;
    clean_nutrients(&mut item.nutrients)
}
