//! Body composition: what the body is made of, put together from what is
//! already known -- body scans (DEXA), scale and typed readings, the photo
//! check-ins and the profile -- with healthy ranges to read it against, and
//! the resting energy and daily targets that follow from it.
//!
//! Pure: the vault gathers [`CompositionInputs`] and [`compose`] works the
//! rest out, so every rule here is tested without a store.
//!
//! # Where a figure comes from
//!
//! A body scan is a measurement; a scale's bioimpedance reading, a photo
//! check-in and a figure worked out from others are estimates. The newest
//! figure wins, except that a scan beats an estimate taken within a day of
//! it. A scan's readings are filed under [`SCAN_SOURCE`], which is how they
//! are told apart from every other reading of the same metric.
//!
//! # Not a diagnosis
//!
//! The ranges are population ranges for adults, said as such. Bone density
//! and visceral fat are shown without a range: what a doctor reads them
//! against (hip and spine T-scores, a scanner's own reference data) is not
//! here.

use super::{LabResult, Latest, Metric, Sex, units};
use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

/// The source a body scan's readings are filed under, as the device that
/// took them. Readings from it are measurements, not estimates.
pub const SCAN_SOURCE: &str = "Body scan";

/// A scan and an estimate this close together are the same day's figure,
/// and the scan is believed.
pub const SAME_DAY_SECS: i64 = 24 * 3600;

/// How many days of active energy the maintenance estimate averages.
pub const ACTIVE_DAYS: i64 = 14;

/// Where one figure came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum FigureSource {
    /// A body scan's reading ([`SCAN_SOURCE`]).
    Scan,
    /// Any other reading: a smart scale, a phone, one typed in.
    Reading,
    /// Estimated from a photo check-in.
    Checkin,
    /// Worked out here from other figures.
    Worked,
}

/// Where a value lies against its ranges, from below the healthy range to
/// well above it. What each is called depends on the figure: a body fat
/// above the range is "raised", a lean mass above it is "above typical".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Standing {
    Below,
    Within,
    Above,
    WellAbove,
}

/// The ranges a meter is drawn against, in the figure's own unit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Bands {
    /// The ends of the meter.
    pub min: f64,
    pub max: f64,
    /// The healthy (or typical) range.
    pub low: f64,
    pub high: f64,
    /// Where "above" becomes "well above", when the figure has such a line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub very_high: Option<f64>,
    /// Who the ranges are for, to say under the meter: "Men 40–59".
    pub basis: String,
}

/// One body figure: its value in the metric's canonical unit (a ratio or
/// kcal for the worked-out ones), when and how it was had, and, where there
/// are ranges for it, the ranges and where it stands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Figure {
    pub value: f64,
    /// When it was measured or estimated; for a worked-out figure, the
    /// newest of what it was worked out from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Timestamp>,
    pub source: FigureSource,
    /// A reading's device or app ("Withings Body+"); empty otherwise.
    #[serde(default)]
    pub device: String,
    /// The value about a month earlier, for a trend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bands: Option<Bands>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standing: Option<Standing>,
}

/// How the resting energy was worked out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum RestingMethod {
    /// Katch-McArdle, from lean mass: 370 + 21.6 x lean kg.
    LeanMass,
    /// Mifflin-St Jeor, from weight, height, age and sex.
    Profile,
}

/// Something that would fill a blank, for the screen to ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum CompositionGap {
    Sex,
    BirthDate,
    Height,
    Weight,
    BodyFat,
    Waist,
}

/// Daily targets that follow from the body, for keeping weight steady. Only
/// ever offered: the person's own targets change only when they take these.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct SuggestedTargets {
    /// Maintenance energy, rounded to 50 kcal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kcal: Option<f64>,
    /// Protein, rounded to 5 g: 2.0 g per kg of lean mass, or 1.6 g per kg
    /// of body weight when lean mass is unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protein_g: Option<f64>,
}

/// Everything the Composition view shows, as of the end of one day.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BodyComposition {
    pub on: Date,
    /// Percent. Ranges by sex and age (Gallagher et al., 2000).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_fat: Option<Figure>,
    /// Kilograms of everything but fat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lean_mass: Option<Figure>,
    /// Lean mass over height squared, kg/m2. Ranges by sex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lean_mass_index: Option<Figure>,
    /// Waist over height, a ratio: the everyday sign of visceral fat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waist_to_height: Option<Figure>,
    /// Kilograms, from a scan only. No ranges.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visceral_fat: Option<Figure>,
    /// g/cm2, from a scan only. No ranges.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bone_density: Option<Figure>,
    /// kcal a day at rest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resting_energy: Option<Figure>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resting_method: Option<RestingMethod>,
    /// The mean daily active energy over the last [`ACTIVE_DAYS`] days that
    /// have any, kcal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_energy: Option<f64>,
    #[serde(default)]
    pub suggested: SuggestedTargets,
    /// When the newest body scan was taken, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_scan: Option<Timestamp>,
    /// What would fill the blanks, in [`CompositionGap`] order.
    #[serde(default)]
    pub gaps: Vec<CompositionGap>,
}

/// What [`compose`] works from; the vault gathers it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CompositionInputs {
    pub sex: Option<Sex>,
    pub age: Option<u32>,
    /// Metres: the profile's height, else the latest Height reading.
    pub height_m: Option<f64>,
    /// The newest reading of each of Weight, BodyFat, LeanBodyMass,
    /// WaistCircumference, VisceralFat and BoneDensity, from any source.
    pub latest: Vec<Latest>,
    /// The newest [`SCAN_SOURCE`] reading of each of BodyFat, LeanBodyMass,
    /// VisceralFat and BoneDensity.
    pub scans: Vec<Latest>,
    /// The newest photo or hand check-in body fat: when it was had, as
    /// [`BodyCheckin::body_fat_reading`](super::BodyCheckin::body_fat_reading)
    /// dates it, and the percent.
    pub checkin: Option<(Timestamp, f64)>,
    /// Mean daily active energy, kcal, over the last [`ACTIVE_DAYS`] days
    /// with any.
    pub active_energy: Option<f64>,
}

/// The body's composition from `inputs`. See the module doc for which
/// figure wins; every figure that cannot be had is `None`, and what would
/// fill it is in `gaps`.
pub fn compose(on: Date, inputs: &CompositionInputs) -> BodyComposition {
    let height = inputs.height_m.filter(|height| usable(*height));
    let weight = latest_of(&inputs.latest, Metric::Weight);
    let waist = latest_of(&inputs.latest, Metric::WaistCircumference);

    let mut body_fat = body_fat_figure(inputs);
    if let Some(figure) = body_fat.as_mut()
        && let Some(bands) = body_fat_bands(inputs.sex, inputs.age)
    {
        figure.standing = Some(standing(figure.value, &bands));
        figure.bands = Some(bands);
    }

    let lean_mass = lean_mass_figure(inputs, body_fat.as_ref());

    let lean_mass_index = match (lean_mass.as_ref(), height) {
        (Some(lean), Some(height)) => {
            let value = lean.value / (height * height);
            let bands = lean_mass_index_bands(inputs.sex);
            let standing_word = bands.as_ref().map(|bands| standing(value, bands));
            Some(Figure {
                value,
                at: lean.at,
                source: FigureSource::Worked,
                device: String::new(),
                previous: None,
                bands,
                standing: standing_word,
            })
        }
        _ => None,
    };

    let waist_to_height = match (waist, height) {
        (Some(waist), Some(height)) => {
            let value = waist.value / height;
            let bands = waist_to_height_bands();
            let standing_word = standing(value, &bands);
            Some(Figure {
                value,
                at: Some(waist.at),
                source: FigureSource::Worked,
                device: String::new(),
                previous: None,
                bands: Some(bands),
                standing: Some(standing_word),
            })
        }
        _ => None,
    };

    let visceral_fat = latest_of(&inputs.latest, Metric::VisceralFat).map(figure_from);
    let bone_density = latest_of(&inputs.latest, Metric::BoneDensity).map(figure_from);

    let resting = resting_energy(
        lean_mass.as_ref().map(|figure| figure.value),
        weight.map(|weight| weight.value),
        height,
        inputs.age,
        inputs.sex,
    );
    let resting_method = resting.map(|(_, method)| method);
    let resting_figure = resting.map(|(value, method)| {
        let at = match method {
            RestingMethod::LeanMass => lean_mass.as_ref().and_then(|figure| figure.at),
            RestingMethod::Profile => weight.map(|weight| weight.at),
        };
        Figure {
            value,
            at,
            source: FigureSource::Worked,
            device: String::new(),
            previous: None,
            bands: None,
            standing: None,
        }
    });

    let active_energy = inputs.active_energy.filter(|value| usable(*value));
    let suggested_kcal = resting.map(|(resting, _)| {
        let raw = match active_energy {
            Some(active) => (resting + active) * 1.1,
            None => resting * 1.375,
        };
        round_to(raw, 50.0)
    });
    let protein_g = match &lean_mass {
        Some(figure) => Some(round_to(2.0 * figure.value, 5.0)),
        None => weight.map(|weight| round_to(1.6 * weight.value, 5.0)),
    };

    let last_scan = inputs.scans.iter().map(|latest| latest.at).max();

    let mut gaps = Vec::new();
    if inputs.sex.is_none() {
        gaps.push(CompositionGap::Sex);
    }
    if inputs.age.is_none() {
        gaps.push(CompositionGap::BirthDate);
    }
    if height.is_none() {
        gaps.push(CompositionGap::Height);
    }
    if weight.is_none() {
        gaps.push(CompositionGap::Weight);
    }
    if body_fat.is_none() {
        gaps.push(CompositionGap::BodyFat);
    }
    if waist.is_none() {
        gaps.push(CompositionGap::Waist);
    }

    BodyComposition {
        on,
        body_fat,
        lean_mass,
        lean_mass_index,
        waist_to_height,
        visceral_fat,
        bone_density,
        resting_energy: resting_figure,
        resting_method,
        active_energy,
        suggested: SuggestedTargets { kcal: suggested_kcal, protein_g },
        last_scan,
        gaps,
    }
}

/// The newest body fat figure: a scan within a day beats a reading or a
/// check-in, and otherwise the newest wins.
fn body_fat_figure(inputs: &CompositionInputs) -> Option<Figure> {
    let mut candidates: Vec<(Figure, bool)> = Vec::new();
    if let Some(latest) = latest_of(&inputs.latest, Metric::BodyFat) {
        let figure = figure_from(latest);
        let scan = figure.source == FigureSource::Scan;
        candidates.push((figure, scan));
    }
    if let Some(latest) = latest_of(&inputs.scans, Metric::BodyFat) {
        let figure = figure_from(latest);
        let scan = figure.source == FigureSource::Scan;
        candidates.push((figure, scan));
    }
    if let Some((at, value)) = inputs.checkin
        && usable(value)
    {
        candidates.push((
            Figure {
                value,
                at: Some(at),
                source: FigureSource::Checkin,
                device: String::new(),
                previous: None,
                bands: None,
                standing: None,
            },
            false,
        ));
    }

    let best = candidates.iter().max_by(|a, b| a.0.at.cmp(&b.0.at).then(a.1.cmp(&b.1)))?;
    if best.1 {
        return Some(best.0.clone());
    }
    let scan = candidates.iter().filter(|candidate| candidate.1).max_by(|a, b| a.0.at.cmp(&b.0.at));
    if let Some((scan_figure, _)) = scan
        && let (Some(winner_at), Some(scan_at)) = (best.0.at, scan_figure.at)
        && (winner_at.as_second() - scan_at.as_second()).abs() <= SAME_DAY_SECS
    {
        return Some(scan_figure.clone());
    }
    Some(best.0.clone())
}

/// Lean mass: a scan's within a day of a scan body fat, else the latest
/// reading when not older than the body fat, else worked from weight and
/// body fat, else whatever lean reading there is.
fn lean_mass_figure(inputs: &CompositionInputs, body_fat: Option<&Figure>) -> Option<Figure> {
    if let Some(fat) = body_fat
        && fat.source == FigureSource::Scan
        && let Some(at) = fat.at
        && let Some(scan) = scan_lean_mass_within(inputs, at)
    {
        return Some(figure_from(scan));
    }
    if let Some(latest) = latest_of(&inputs.latest, Metric::LeanBodyMass) {
        let usable_now = match body_fat {
            None => true,
            Some(fat) => fat.at.is_none_or(|at| latest.at.as_second() >= at.as_second()),
        };
        if usable_now {
            return Some(figure_from(latest));
        }
    }
    if let Some(fat) = body_fat
        && let Some(weight) = latest_of(&inputs.latest, Metric::Weight)
    {
        let at = fat.at.map_or(Some(weight.at), |fat_at| Some(weight.at.max(fat_at)));
        return Some(Figure {
            value: weight.value * (1.0 - fat.value / 100.0),
            at,
            source: FigureSource::Worked,
            device: String::new(),
            previous: None,
            bands: None,
            standing: None,
        });
    }
    latest_of(&inputs.latest, Metric::LeanBodyMass).map(figure_from)
}

/// The newest scan lean mass reading within [`SAME_DAY_SECS`] of `at`.
fn scan_lean_mass_within(inputs: &CompositionInputs, at: Timestamp) -> Option<&Latest> {
    inputs
        .scans
        .iter()
        .chain(inputs.latest.iter())
        .filter(|latest| {
            latest.metric == Metric::LeanBodyMass
                && usable(latest.value)
                && same_source(&latest.source, SCAN_SOURCE)
                && (latest.at.as_second() - at.as_second()).abs() <= SAME_DAY_SECS
        })
        .max_by_key(|latest| latest.at)
}

fn latest_of(latest: &[Latest], metric: Metric) -> Option<&Latest> {
    latest
        .iter()
        .filter(|entry| entry.metric == metric && usable(entry.value))
        .max_by_key(|entry| entry.at)
}

fn figure_from(latest: &Latest) -> Figure {
    let scan = same_source(&latest.source, SCAN_SOURCE);
    Figure {
        value: latest.value,
        at: Some(latest.at),
        source: if scan { FigureSource::Scan } else { FigureSource::Reading },
        device: if scan { String::new() } else { latest.source.clone() },
        previous: latest.previous,
        bands: None,
        standing: None,
    }
}

fn same_source(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

fn usable(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

fn round_to(value: f64, step: f64) -> f64 {
    (value / step).round() * step
}

/// Body-fat ranges for an adult of `sex` and `age` (Gallagher et al.,
/// 2000); `None` without both.
pub fn body_fat_bands(sex: Option<Sex>, age: Option<u32>) -> Option<Bands> {
    let sex = sex?;
    let age = age?;
    if age < 18 {
        return None;
    }
    let row = if age < 40 {
        0
    } else if age < 60 {
        1
    } else {
        2
    };
    let (label, low, high, very_high, min, max) = match (sex, row) {
        (Sex::Male, 0) => ("Men 20–39", 8.0, 19.0, 25.0, 3.0, 40.0),
        (Sex::Male, 1) => ("Men 40–59", 11.0, 21.0, 28.0, 3.0, 40.0),
        (Sex::Male, _) => ("Men 60–79", 13.0, 24.0, 30.0, 3.0, 40.0),
        (Sex::Female, 0) => ("Women 20–39", 21.0, 32.0, 39.0, 10.0, 50.0),
        (Sex::Female, 1) => ("Women 40–59", 23.0, 33.0, 40.0, 10.0, 50.0),
        (Sex::Female, _) => ("Women 60–79", 24.0, 35.0, 42.0, 10.0, 50.0),
    };
    Some(Bands { min, max, low, high, very_high: Some(very_high), basis: label.to_string() })
}

/// Lean-mass-index ranges for an adult of `sex`; `None` without it.
pub fn lean_mass_index_bands(sex: Option<Sex>) -> Option<Bands> {
    let (min, max, low, high, basis) = match sex? {
        Sex::Male => (13.0, 27.0, 17.0, 22.0, "Men"),
        Sex::Female => (11.0, 23.0, 15.0, 19.0, "Women"),
    };
    Some(Bands { min, max, low, high, very_high: None, basis: basis.to_string() })
}

/// Waist-to-height ranges, the same for every adult.
pub fn waist_to_height_bands() -> Bands {
    Bands {
        min: 0.35,
        max: 0.75,
        low: 0.4,
        high: 0.5,
        very_high: Some(0.6),
        basis: "Adults".to_string(),
    }
}

/// Where `value` stands against `bands`.
pub fn standing(value: f64, bands: &Bands) -> Standing {
    if value < bands.low {
        Standing::Below
    } else if value <= bands.high {
        Standing::Within
    } else if bands.very_high.is_some_and(|very_high| value >= very_high) {
        Standing::WellAbove
    } else {
        Standing::Above
    }
}

/// Resting energy, kcal a day: Katch-McArdle from `lean_kg` when known,
/// else Mifflin-St Jeor from the rest; `None` when neither can be had.
pub fn resting_energy(
    lean_kg: Option<f64>,
    weight_kg: Option<f64>,
    height_m: Option<f64>,
    age: Option<u32>,
    sex: Option<Sex>,
) -> Option<(f64, RestingMethod)> {
    if let Some(lean) = lean_kg.filter(|value| usable(*value)) {
        let kcal = 370.0 + 21.6 * lean;
        return (kcal.is_finite() && kcal > 0.0).then_some((kcal, RestingMethod::LeanMass));
    }
    let weight = weight_kg.filter(|value| usable(*value))?;
    let height = height_m.filter(|value| usable(*value))?;
    let age = age?;
    let sex = sex?;
    let sex_term = match sex {
        Sex::Male => 5.0,
        Sex::Female => -161.0,
    };
    let kcal = 10.0 * weight + 6.25 * (height * 100.0) - 5.0 * f64::from(age) + sex_term;
    (kcal.is_finite() && kcal > 0.0).then_some((kcal, RestingMethod::Profile))
}

/// The whole-body figure a reviewed lab result is, when it is one a body
/// scan reports, as a metric and a value in that metric's canonical unit:
/// total body fat %, total lean (or fat-free) mass, visceral fat mass, total
/// bone mineral density. Regional rows (arms, legs, trunk, android, gynoid,
/// left, right) and everything else are `None`.
pub fn scan_reading(lab: &LabResult) -> Option<(Metric, f64)> {
    let value = lab.value.filter(|value| usable(*value))?;
    let name = lab.name.to_lowercase();
    let words = name_words(&name);
    if refused_name(&name, &words) {
        return None;
    }
    let unit = lab.unit.trim();
    // "Fat-free mass" has the word "fat" in it, so lean mass is asked first.
    let lean =
        has_word(&words, "lean") || has_phrase(&words, &["fat", "free"]) || has_word(&words, "ffm");
    let fat = has_word(&words, "fat");
    let visceral = has_word(&words, "visceral") || has_word(&words, "vat");
    let converted = if lean {
        if unit.is_empty() {
            return None;
        }
        let value = units::to_canonical(Metric::LeanBodyMass, value, &lab.unit)?;
        (Metric::LeanBodyMass, value)
    } else if fat && !visceral {
        let percent = unit == "%" || name.contains('%') || name.contains("percent");
        if !percent {
            return None;
        }
        let value = units::to_canonical(Metric::BodyFat, value, "%")?;
        (Metric::BodyFat, value)
    } else if visceral {
        if unit.is_empty() {
            return None;
        }
        let value = units::to_canonical(Metric::VisceralFat, value, &lab.unit)?;
        (Metric::VisceralFat, value)
    } else if has_word(&words, "bmd")
        || has_phrase(&words, &["bone", "mineral", "density"])
        || has_phrase(&words, &["bone", "density"])
    {
        if unit.is_empty() {
            return None;
        }
        let value = units::to_canonical(Metric::BoneDensity, value, &lab.unit)?;
        (Metric::BoneDensity, value)
    } else {
        return None;
    };
    let info = converted.0.info();
    if !(info.min..=info.max).contains(&converted.1) {
        return None;
    }
    Some(converted)
}

/// Lower-cased words of a result's name: runs of letters and digits.
fn name_words(name: &str) -> Vec<&str> {
    name.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect()
}

/// Whether `words` has `word`, also allowing its plain plural.
fn has_word(words: &[&str], word: &str) -> bool {
    words.iter().any(|candidate| {
        *candidate == word
            || (candidate.len() == word.len() + 1
                && candidate.starts_with(word)
                && candidate.ends_with('s'))
    })
}

/// Whether `words` contains `phrase` as consecutive words.
fn has_phrase(words: &[&str], phrase: &[&str]) -> bool {
    words.len() >= phrase.len() && words.windows(phrase.len()).any(|window| window == phrase)
}

/// Whether a result's name names a regional or non-total figure, which is
/// never filed as a whole-body scan reading.
fn refused_name(name: &str, words: &[&str]) -> bool {
    const REGIONAL: &[&str] = &[
        "arm",
        "forearm",
        "leg",
        "trunk",
        "android",
        "gynoid",
        "left",
        "right",
        "head",
        "rib",
        "pelvis",
        "spine",
        "hip",
        "femur",
        "femoral",
        "neck",
        "l1",
        "l2",
        "l3",
        "l4",
        "appendicular",
        "limb",
        "index",
        "ratio",
        "percentile",
        "rank",
        "area",
        "volume",
        "change",
        "bmc",
    ];
    if name.contains('+') || REGIONAL.iter().any(|word| has_word(words, word)) {
        return true;
    }
    let has_score = |letter: &str| {
        words
            .windows(2)
            .any(|pair| pair[0] == letter && (pair[1] == "score" || pair[1] == "scores"))
    };
    has_score("z") || has_score("t")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::health::{LabFlag, LabOrigin};
    use crate::id::LabResultId;
    use jiff::civil::date;

    fn ts(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
    }

    fn reading(metric: Metric, value: f64, at: Timestamp, source: &str) -> Latest {
        Latest { metric, value, at, source: source.to_string(), previous: None }
    }

    fn lab(name: &str, value: Option<f64>, unit: &str) -> LabResult {
        LabResult {
            id: LabResultId::new(),
            code: String::new(),
            name: name.to_string(),
            value,
            text: String::new(),
            unit: unit.to_string(),
            ref_low: None,
            ref_high: None,
            ref_text: String::new(),
            flag: LabFlag::None,
            collected: date(2026, 12, 1),
            collected_at: None,
            lab: String::new(),
            panel: String::new(),
            document_id: None,
            origin: LabOrigin::Manual,
            note: String::new(),
            created_at: Timestamp::UNIX_EPOCH,
            updated_at: Timestamp::UNIX_EPOCH,
        }
    }

    fn expect_bands(
        min: f64,
        max: f64,
        low: f64,
        high: f64,
        very_high: Option<f64>,
        basis: &str,
    ) -> Bands {
        Bands { min, max, low, high, very_high, basis: basis.to_string() }
    }

    fn expect_resting(got: Option<(f64, RestingMethod)>, kcal: f64, method: RestingMethod) {
        let (value, got_method) = got.expect("resting energy");
        assert!(close(value, kcal), "{value} vs {kcal}");
        assert_eq!(got_method, method);
    }

    #[test]
    fn body_fat_bands_follow_the_table_and_age_edges() {
        assert_eq!(body_fat_bands(None, Some(30)), None);
        assert_eq!(body_fat_bands(Some(Sex::Male), None), None);
        assert_eq!(body_fat_bands(Some(Sex::Male), Some(17)), None);

        let rows = [
            (Sex::Male, 30u32, 3.0, 40.0, 8.0, 19.0, 25.0, "Men 20–39"),
            (Sex::Male, 50, 3.0, 40.0, 11.0, 21.0, 28.0, "Men 40–59"),
            (Sex::Male, 70, 3.0, 40.0, 13.0, 24.0, 30.0, "Men 60–79"),
            (Sex::Female, 30, 10.0, 50.0, 21.0, 32.0, 39.0, "Women 20–39"),
            (Sex::Female, 50, 10.0, 50.0, 23.0, 33.0, 40.0, "Women 40–59"),
            (Sex::Female, 70, 10.0, 50.0, 24.0, 35.0, 42.0, "Women 60–79"),
        ];
        for (sex, age, min, max, low, high, very_high, basis) in rows {
            assert_eq!(
                body_fat_bands(Some(sex), Some(age)),
                Some(expect_bands(min, max, low, high, Some(very_high), basis)),
                "{sex:?} {age}"
            );
        }

        assert_eq!(
            body_fat_bands(Some(Sex::Male), Some(18)),
            Some(expect_bands(3.0, 40.0, 8.0, 19.0, Some(25.0), "Men 20–39"))
        );
        assert_eq!(
            body_fat_bands(Some(Sex::Male), Some(40)),
            Some(expect_bands(3.0, 40.0, 11.0, 21.0, Some(28.0), "Men 40–59"))
        );
        assert_eq!(
            body_fat_bands(Some(Sex::Male), Some(60)),
            Some(expect_bands(3.0, 40.0, 13.0, 24.0, Some(30.0), "Men 60–79"))
        );
        assert_eq!(
            body_fat_bands(Some(Sex::Male), Some(85)),
            Some(expect_bands(3.0, 40.0, 13.0, 24.0, Some(30.0), "Men 60–79"))
        );
    }

    #[test]
    fn lean_mass_index_and_waist_to_height_bands_are_as_planned() {
        assert_eq!(
            lean_mass_index_bands(Some(Sex::Male)),
            Some(expect_bands(13.0, 27.0, 17.0, 22.0, None, "Men"))
        );
        assert_eq!(
            lean_mass_index_bands(Some(Sex::Female)),
            Some(expect_bands(11.0, 23.0, 15.0, 19.0, None, "Women"))
        );
        assert_eq!(lean_mass_index_bands(None), None);
        assert_eq!(
            waist_to_height_bands(),
            expect_bands(0.35, 0.75, 0.4, 0.5, Some(0.6), "Adults")
        );
    }

    #[test]
    fn standing_reads_each_edge() {
        let bands = expect_bands(0.0, 100.0, 10.0, 20.0, Some(30.0), "Test");
        assert_eq!(standing(9.9, &bands), Standing::Below);
        assert_eq!(standing(10.0, &bands), Standing::Within);
        assert_eq!(standing(20.0, &bands), Standing::Within);
        assert_eq!(standing(20.1, &bands), Standing::Above);
        assert_eq!(standing(29.9, &bands), Standing::Above);
        assert_eq!(standing(30.0, &bands), Standing::WellAbove);
        let no_very_high = expect_bands(0.0, 100.0, 10.0, 20.0, None, "Test");
        assert_eq!(standing(25.0, &no_very_high), Standing::Above);
    }

    #[test]
    fn a_scan_beats_an_estimate_within_a_day_and_otherwise_the_newest_wins() {
        let on = date(2026, 12, 20);
        let scan_at = ts("2026-12-10T12:00:00Z");
        let scan = reading(Metric::BodyFat, 22.0, scan_at, SCAN_SOURCE);
        let bands = body_fat_bands(Some(Sex::Male), Some(30));

        let mut later_scale =
            reading(Metric::BodyFat, 23.0, ts("2026-12-10T15:00:00Z"), "Withings Body+");
        later_scale.previous = Some(24.0);
        let inputs = CompositionInputs {
            sex: Some(Sex::Male),
            age: Some(30),
            latest: vec![later_scale],
            scans: vec![scan.clone()],
            ..Default::default()
        };
        let fat = compose(on, &inputs).body_fat.expect("a scan body fat");
        assert_eq!(fat.value, 22.0);
        assert_eq!(fat.source, FigureSource::Scan);
        assert_eq!(fat.at, Some(scan_at));
        assert_eq!(fat.device, "");
        assert_eq!(fat.previous, None);
        assert_eq!(fat.bands, bands);
        assert_eq!(fat.standing, Some(Standing::Above));

        let mut days_later_scale =
            reading(Metric::BodyFat, 25.0, ts("2026-12-13T12:00:00Z"), "Withings Body+");
        days_later_scale.previous = Some(24.0);
        let inputs = CompositionInputs {
            sex: Some(Sex::Male),
            age: Some(30),
            latest: vec![days_later_scale],
            scans: vec![scan.clone()],
            ..Default::default()
        };
        let fat = compose(on, &inputs).body_fat.expect("the scale body fat");
        assert_eq!(fat.value, 25.0);
        assert_eq!(fat.source, FigureSource::Reading);
        assert_eq!(fat.device, "Withings Body+");
        assert_eq!(fat.at, Some(ts("2026-12-13T12:00:00Z")));
        assert_eq!(fat.previous, Some(24.0));

        let inputs = CompositionInputs {
            sex: Some(Sex::Male),
            age: Some(30),
            latest: vec![reading(
                Metric::BodyFat,
                25.0,
                ts("2026-12-11T12:00:00Z"),
                "Withings Body+",
            )],
            scans: vec![scan],
            checkin: Some((ts("2026-12-13T12:00:00Z"), 19.5)),
            ..Default::default()
        };
        let fat = compose(on, &inputs).body_fat.expect("the check-in body fat");
        assert_eq!(fat.value, 19.5);
        assert_eq!(fat.source, FigureSource::Checkin);
        assert_eq!(fat.at, Some(ts("2026-12-13T12:00:00Z")));
        assert_eq!(fat.previous, None);
        assert_eq!(fat.device, "");
    }

    #[test]
    fn lean_mass_comes_from_the_scan_with_the_scan_body_fat() {
        let on = date(2026, 12, 20);
        let scan_at = ts("2026-12-10T12:00:00Z");
        let lean_at = ts("2026-12-10T13:00:00Z");
        let inputs = CompositionInputs {
            sex: Some(Sex::Male),
            age: Some(30),
            latest: vec![
                reading(Metric::BodyFat, 22.0, scan_at, SCAN_SOURCE),
                reading(Metric::LeanBodyMass, 72.0, ts("2026-12-15T12:00:00Z"), "Withings Body+"),
            ],
            scans: vec![
                reading(Metric::BodyFat, 22.0, scan_at, SCAN_SOURCE),
                reading(Metric::LeanBodyMass, 60.0, lean_at, SCAN_SOURCE),
            ],
            ..Default::default()
        };
        let got = compose(on, &inputs);
        assert_eq!(got.body_fat.as_ref().map(|f| f.source), Some(FigureSource::Scan));
        let lean = got.lean_mass.expect("lean mass from the scan");
        assert_eq!(lean.value, 60.0);
        assert_eq!(lean.source, FigureSource::Scan);
        assert_eq!(lean.at, Some(lean_at));
        assert_eq!(lean.device, "");
        assert_eq!(lean.previous, None);
    }

    #[test]
    fn lean_mass_is_worked_from_weight_and_body_fat_with_the_later_time() {
        let on = date(2026, 12, 20);
        let weight_at = ts("2026-12-10T08:00:00Z");
        let fat_at = ts("2026-12-12T08:00:00Z");
        let inputs = CompositionInputs {
            latest: vec![
                reading(Metric::Weight, 80.0, weight_at, "Withings Body+"),
                reading(Metric::BodyFat, 20.0, fat_at, "Withings Body+"),
            ],
            ..Default::default()
        };
        let lean = compose(on, &inputs).lean_mass.expect("worked lean mass");
        assert!(close(lean.value, 64.0));
        assert_eq!(lean.source, FigureSource::Worked);
        assert_eq!(lean.at, Some(fat_at));
        assert_eq!(lean.device, "");
        assert_eq!(lean.previous, None);

        let later_weight_at = ts("2026-12-14T08:00:00Z");
        let inputs = CompositionInputs {
            latest: vec![
                reading(Metric::Weight, 80.0, later_weight_at, "Withings Body+"),
                reading(Metric::BodyFat, 20.0, weight_at, "Withings Body+"),
            ],
            ..Default::default()
        };
        let lean = compose(on, &inputs).lean_mass.expect("worked lean mass");
        assert_eq!(lean.at, Some(later_weight_at));
    }

    #[test]
    fn an_older_lean_reading_gives_way_to_weight_and_body_fat() {
        let on = date(2026, 12, 20);
        let old_lean =
            reading(Metric::LeanBodyMass, 58.0, ts("2026-12-01T08:00:00Z"), "Withings Body+");
        let weight = reading(Metric::Weight, 80.0, ts("2026-12-10T08:00:00Z"), "Withings Body+");
        let fat = reading(Metric::BodyFat, 25.0, ts("2026-12-12T08:00:00Z"), "Withings Body+");

        let inputs = CompositionInputs {
            latest: vec![old_lean.clone(), weight, fat.clone()],
            ..Default::default()
        };
        let lean = compose(on, &inputs).lean_mass.expect("worked lean mass");
        assert!(close(lean.value, 60.0));
        assert_eq!(lean.source, FigureSource::Worked);
        assert_eq!(lean.at, Some(ts("2026-12-12T08:00:00Z")));

        let inputs = CompositionInputs { latest: vec![old_lean, fat], ..Default::default() };
        let lean = compose(on, &inputs).lean_mass.expect("the old lean reading");
        assert_eq!(lean.value, 58.0);
        assert_eq!(lean.source, FigureSource::Reading);
        assert_eq!(lean.device, "Withings Body+");
    }

    #[test]
    fn lean_mass_index_and_waist_to_height_are_worked_out() {
        let on = date(2026, 12, 20);
        let lean_at = ts("2026-12-10T08:00:00Z");
        let waist_at = ts("2026-12-11T08:00:00Z");
        let inputs = CompositionInputs {
            sex: Some(Sex::Male),
            age: Some(30),
            height_m: Some(1.75),
            latest: vec![
                reading(Metric::LeanBodyMass, 70.0, lean_at, "Withings Body+"),
                reading(Metric::WaistCircumference, 0.9, waist_at, "Tape"),
            ],
            ..Default::default()
        };
        let got = compose(on, &inputs);
        let lmi = got.lean_mass_index.expect("lean mass index");
        assert!(close(lmi.value, 70.0 / (1.75 * 1.75)));
        assert_eq!(lmi.source, FigureSource::Worked);
        assert_eq!(lmi.at, Some(lean_at));
        assert_eq!(lmi.bands, lean_mass_index_bands(Some(Sex::Male)));
        assert_eq!(lmi.standing, Some(Standing::Above));

        let ratio = got.waist_to_height.expect("waist to height");
        assert!(close(ratio.value, 0.9 / 1.75));
        assert_eq!(ratio.source, FigureSource::Worked);
        assert_eq!(ratio.at, Some(waist_at));
        assert_eq!(ratio.bands, Some(waist_to_height_bands()));
        assert_eq!(ratio.standing, Some(Standing::Above));
    }

    #[test]
    fn resting_energy_uses_katch_mcardle_then_mifflin_st_jeor() {
        expect_resting(
            resting_energy(Some(60.0), Some(80.0), Some(1.8), Some(40), Some(Sex::Male)),
            1666.0,
            RestingMethod::LeanMass,
        );
        expect_resting(
            resting_energy(None, Some(80.0), Some(1.8), Some(40), Some(Sex::Male)),
            1730.0,
            RestingMethod::Profile,
        );
        expect_resting(
            resting_energy(None, Some(80.0), Some(1.8), Some(40), Some(Sex::Female)),
            1564.0,
            RestingMethod::Profile,
        );
        assert_eq!(resting_energy(None, None, None, None, None), None);
        assert_eq!(resting_energy(None, Some(80.0), None, Some(40), Some(Sex::Male)), None);
        assert_eq!(resting_energy(None, Some(80.0), Some(1.8), Some(40), None), None);
        assert_eq!(resting_energy(Some(0.0), None, None, None, None), None);
    }

    #[test]
    fn suggested_targets_round_energy_to_50_and_protein_to_5() {
        let on = date(2026, 12, 20);
        let lean = reading(Metric::LeanBodyMass, 60.0, ts("2026-12-10T08:00:00Z"), SCAN_SOURCE);
        let inputs = CompositionInputs {
            latest: vec![lean.clone()],
            active_energy: Some(400.0),
            ..Default::default()
        };
        let got = compose(on, &inputs);
        assert_eq!(got.resting_method, Some(RestingMethod::LeanMass));
        assert_eq!(got.active_energy, Some(400.0));
        let resting = got.resting_energy.as_ref().expect("resting energy");
        assert!(close(resting.value, 1666.0));
        assert_eq!(resting.source, FigureSource::Worked);
        assert_eq!(got.suggested.kcal, Some(2250.0));
        assert_eq!(got.suggested.protein_g, Some(120.0));

        let inputs = CompositionInputs { latest: vec![lean.clone()], ..Default::default() };
        let got = compose(on, &inputs);
        assert_eq!(got.active_energy, None);
        assert_eq!(got.suggested.kcal, Some(2300.0));
        assert_eq!(got.suggested.protein_g, Some(120.0));

        let inputs = CompositionInputs {
            latest: vec![lean],
            active_energy: Some(500.0),
            ..Default::default()
        };
        assert_eq!(compose(on, &inputs).suggested.kcal, Some(2400.0));

        let inputs = CompositionInputs {
            latest: vec![reading(
                Metric::Weight,
                80.0,
                ts("2026-12-10T08:00:00Z"),
                "Withings Body+",
            )],
            ..Default::default()
        };
        let got = compose(on, &inputs);
        assert_eq!(got.lean_mass, None);
        assert_eq!(got.suggested.protein_g, Some(130.0));
        assert_eq!(got.suggested.kcal, None);
    }

    #[test]
    fn visceral_fat_and_bone_density_keep_source_and_previous() {
        let on = date(2026, 12, 20);
        let mut visceral =
            reading(Metric::VisceralFat, 1.2, ts("2026-12-10T12:00:00Z"), SCAN_SOURCE);
        visceral.previous = Some(1.3);
        let bone = reading(Metric::BoneDensity, 1.1, ts("2026-12-10T12:00:00Z"), "Withings Body+");
        let inputs = CompositionInputs { latest: vec![visceral, bone], ..Default::default() };
        let got = compose(on, &inputs);

        let visceral = got.visceral_fat.expect("visceral fat");
        assert_eq!(visceral.value, 1.2);
        assert_eq!(visceral.source, FigureSource::Scan);
        assert_eq!(visceral.device, "");
        assert_eq!(visceral.previous, Some(1.3));
        assert_eq!(visceral.bands, None);
        assert_eq!(visceral.standing, None);

        let bone = got.bone_density.expect("bone density");
        assert_eq!(bone.value, 1.1);
        assert_eq!(bone.source, FigureSource::Reading);
        assert_eq!(bone.device, "Withings Body+");
        assert_eq!(bone.previous, None);
        assert_eq!(bone.bands, None);
        assert_eq!(bone.standing, None);
    }

    #[test]
    fn last_scan_is_the_newest_scan_and_gaps_follow_enum_order() {
        let on = date(2026, 12, 20);
        let empty = compose(on, &CompositionInputs::default());
        assert_eq!(
            empty.gaps,
            vec![
                CompositionGap::Sex,
                CompositionGap::BirthDate,
                CompositionGap::Height,
                CompositionGap::Weight,
                CompositionGap::BodyFat,
                CompositionGap::Waist,
            ]
        );
        assert_eq!(empty.body_fat, None);
        assert_eq!(empty.lean_mass, None);
        assert_eq!(empty.lean_mass_index, None);
        assert_eq!(empty.waist_to_height, None);
        assert_eq!(empty.visceral_fat, None);
        assert_eq!(empty.bone_density, None);
        assert_eq!(empty.resting_energy, None);
        assert_eq!(empty.resting_method, None);
        assert_eq!(empty.active_energy, None);
        assert_eq!(empty.suggested, SuggestedTargets::default());
        assert_eq!(empty.last_scan, None);

        let older = ts("2026-12-01T12:00:00Z");
        let newer = ts("2026-12-12T12:00:00Z");
        let inputs = CompositionInputs {
            scans: vec![
                reading(Metric::BodyFat, 22.0, older, SCAN_SOURCE),
                reading(Metric::BoneDensity, 1.1, newer, SCAN_SOURCE),
            ],
            ..Default::default()
        };
        assert_eq!(compose(on, &inputs).last_scan, Some(newer));
    }

    /// A report row (name, value, unit) and the scan figure it should be.
    type ScanCase<'a> = (&'a str, f64, &'a str, Option<(Metric, f64)>);

    #[test]
    fn scan_reading_reads_whole_body_rows_from_a_dexa_report() {
        let cases: [ScanCase; 18] = [
            ("Total Body Fat %", 34.1, "%", Some((Metric::BodyFat, 34.1))),
            ("Fat-Free Mass", 52.0, "kg", Some((Metric::LeanBodyMass, 52.0))),
            ("Fat Free Mass", 52.0, "kg", Some((Metric::LeanBodyMass, 52.0))),
            ("Total Fat Mass", 25.0, "kg", None),
            ("Body Fat", 0.341, "%", Some((Metric::BodyFat, 34.1))),
            ("Visceral Fat", 2.61, "lbs", Some((Metric::VisceralFat, 1.183_876_085_7))),
            ("VAT Mass", 640.0, "g", Some((Metric::VisceralFat, 0.64))),
            ("Total Lean Mass", 47.2, "kg", Some((Metric::LeanBodyMass, 47.2))),
            ("Lean Mass", 104.0, "lb", Some((Metric::LeanBodyMass, 47.173_606_48))),
            ("Total BMD", 1.10, "g/cm²", Some((Metric::BoneDensity, 1.10))),
            ("Arms Fat %", 20.0, "%", None),
            ("Lean + BMC", 47.0, "kg", None),
            ("ALMI", 7.5, "kg/m²", None),
            ("Visceral fat", 2.61, "", None),
            ("TSH", 2.1, "mIU/L", None),
            ("Spine BMD", 1.1, "g/cm²", None),
            ("Total Body Fat %", 95.0, "%", None),
            ("Elevated Fat %", 25.0, "%", Some((Metric::BodyFat, 25.0))),
        ];
        for (name, value, unit, expected) in cases {
            let got = scan_reading(&lab(name, Some(value), unit));
            match expected {
                Some((metric, want)) => {
                    let (got_metric, got_value) =
                        got.unwrap_or_else(|| panic!("{name} was refused"));
                    assert_eq!(got_metric, metric, "{name}");
                    assert!(close(got_value, want), "{name}: {got_value} vs {want}");
                }
                None => assert_eq!(got, None, "{name} should be refused"),
            }
        }
        assert_eq!(scan_reading(&lab("Total Lean Mass", None, "kg")), None);
        assert_eq!(scan_reading(&lab("Total Lean Mass", Some(f64::NAN), "kg")), None);
    }
}
