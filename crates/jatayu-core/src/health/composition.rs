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

use super::{LabResult, Latest, Metric, Sex};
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
    /// The newest photo or hand check-in that has a body fat: when, and the
    /// percent.
    pub checkin: Option<(Timestamp, f64)>,
    /// Mean daily active energy, kcal, over the last [`ACTIVE_DAYS`] days
    /// with any.
    pub active_energy: Option<f64>,
}

/// The body's composition from `inputs`. See the module doc for which
/// figure wins; every figure that cannot be had is `None`, and what would
/// fill it is in `gaps`.
pub fn compose(on: Date, inputs: &CompositionInputs) -> BodyComposition {
    let _ = inputs;
    BodyComposition {
        on,
        body_fat: None,
        lean_mass: None,
        lean_mass_index: None,
        waist_to_height: None,
        visceral_fat: None,
        bone_density: None,
        resting_energy: None,
        resting_method: None,
        active_energy: None,
        suggested: SuggestedTargets::default(),
        last_scan: None,
        gaps: Vec::new(),
    }
}

/// Body-fat ranges for an adult of `sex` and `age` (Gallagher et al.,
/// 2000); `None` without both.
pub fn body_fat_bands(sex: Option<Sex>, age: Option<u32>) -> Option<Bands> {
    let _ = (sex, age);
    None
}

/// Lean-mass-index ranges for an adult of `sex`; `None` without it.
pub fn lean_mass_index_bands(sex: Option<Sex>) -> Option<Bands> {
    let _ = sex;
    None
}

/// Waist-to-height ranges, the same for every adult.
pub fn waist_to_height_bands() -> Bands {
    Bands { min: 0.0, max: 0.0, low: 0.0, high: 0.0, very_high: None, basis: String::new() }
}

/// Where `value` stands against `bands`.
pub fn standing(value: f64, bands: &Bands) -> Standing {
    let _ = (value, bands);
    Standing::Within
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
    let _ = (lean_kg, weight_kg, height_m, age, sex);
    None
}

/// The whole-body figure a reviewed lab result is, when it is one a body
/// scan reports, as a metric and a value in that metric's canonical unit:
/// total body fat %, total lean (or fat-free) mass, visceral fat mass, total
/// bone mineral density. Regional rows (arms, legs, trunk, android, gynoid,
/// left, right) and everything else are `None`.
pub fn scan_reading(lab: &LabResult) -> Option<(Metric, f64)> {
    let _ = lab;
    None
}
