//! Vitamins, minerals and the rest of what a food holds beyond energy and the
//! macronutrients: their names in [`Nutrients::extra`](super::Nutrients::extra),
//! their units, and how much a day calls for.
//!
//! # Names
//!
//! A key is the nutrient and its unit, `calcium_mg`, `vitamin_d_ug`: the unit is
//! part of the name so that a value can never be read in the wrong one. These
//! are the columns of the reference table ([`super::reference`]) after its first
//! eight, which are `Nutrients`' own fields.
//!
//! # How much a day calls for
//!
//! [`DailyValues`] picks the yardstick. The default is the US food label's
//! Daily Values (FDA, 2016 rule): one number for every adult, set high enough
//! for most -- 18 mg of iron, which a man needs less than half of. The others
//! are the National Academies' Dietary Reference Intakes (RDA, or AI where
//! there is no RDA) for an adult man or woman, under 51 or 51 and over; where
//! the 19-30 and 31-50 bands differ (magnesium) the 31-50 value is used.
//! Pregnancy and breastfeeding are not covered.
//!
//! A [`MicroKind::Limit`] is a most, not a least: sodium, cholesterol.
//! [`MicroKind::Info`] has no daily figure and is only shown: caffeine,
//! alcohol.
//!
//! Upper limits are the National Academies' Tolerable Upper Intake Levels for
//! adults (National Academies), apart from vitamin A. Some apply to a total
//! (food plus supplements), others only to supplements; [`over_upper`] reads
//! the scope. Vitamin A has no upper limit here on purpose: its limit is for
//! preformed retinol only, which a total in RAE does not separate, so a
//! warning would be wrong more often than right.

use serde::{Deserialize, Serialize};

/// Whose daily figures to measure against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum DailyValues {
    /// The food label's Daily Values: one figure for every adult.
    #[default]
    Label,
    ManUnder51,
    Man51Plus,
    WomanUnder51,
    Woman51Plus,
}

impl DailyValues {
    pub const ALL: [DailyValues; 5] = [
        DailyValues::Label,
        DailyValues::ManUnder51,
        DailyValues::Man51Plus,
        DailyValues::WomanUnder51,
        DailyValues::Woman51Plus,
    ];

    /// How a person reads it: "an adult man under 51".
    pub fn words(self) -> &'static str {
        match self {
            DailyValues::Label => "the food label's Daily Values",
            DailyValues::ManUnder51 => "an adult man under 51",
            DailyValues::Man51Plus => "a man 51 or older",
            DailyValues::WomanUnder51 => "an adult woman under 51",
            DailyValues::Woman51Plus => "a woman 51 or older",
        }
    }

    /// The yardstick for a person: no sex is the food label's Daily Values;
    /// otherwise the adult figure for their sex, under 51 with no age or an
    /// age under 51, and 51 and over for 51 or more.
    pub fn for_person(sex: Option<super::Sex>, age: Option<u32>) -> DailyValues {
        match sex {
            None => DailyValues::Label,
            Some(super::Sex::Female) => match age {
                Some(age) if age >= 51 => DailyValues::Woman51Plus,
                _ => DailyValues::WomanUnder51,
            },
            Some(super::Sex::Male) => match age {
                Some(age) if age >= 51 => DailyValues::Man51Plus,
                _ => DailyValues::ManUnder51,
            },
        }
    }

    fn column(self) -> usize {
        match self {
            DailyValues::Label => 0,
            DailyValues::ManUnder51 => 1,
            DailyValues::Man51Plus => 2,
            DailyValues::WomanUnder51 => 3,
            DailyValues::Woman51Plus => 4,
        }
    }
}

/// What kind of nutrient, for grouping on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum MicroGroup {
    Vitamin,
    Mineral,
    Other,
}

/// Which way a daily figure points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum MicroKind {
    /// Enough is the aim: the daily figure is a least.
    Aim,
    /// Less is the aim: the daily figure is a most.
    Limit,
    /// No daily figure; shown as an amount.
    Info,
}

/// What an upper limit counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum UpperScope {
    /// Food plus supplements.
    Total,
    /// Supplements alone.
    SupplementsOnly,
}

/// The adult upper limit, under 51 and from 51.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Upper {
    pub under_51: f64,
    pub from_51: f64,
    pub scope: UpperScope,
}

impl Upper {
    /// The limit for `values`; the food label's yardstick uses `under_51`.
    pub fn limit(&self, values: DailyValues) -> f64 {
        match values {
            DailyValues::Man51Plus | DailyValues::Woman51Plus => self.from_51,
            _ => self.under_51,
        }
    }
}

/// [`Upper`] as the wire sends it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct UpperInfo {
    pub under_51: f64,
    pub from_51: f64,
    pub scope: UpperScope,
}

/// One nutrient the app knows beyond the macronutrients.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Micro {
    /// Its key in [`Nutrients::extra`](super::Nutrients::extra).
    pub key: &'static str,
    /// "Vitamin B12".
    pub label: &'static str,
    /// "mg", "µg" or "g".
    pub unit: &'static str,
    pub group: MicroGroup,
    pub kind: MicroKind,
    /// Per [`DailyValues`], in [`DailyValues::column`] order: label, man
    /// under 51, man 51+, woman under 51, woman 51+. Empty for
    /// [`MicroKind::Info`].
    daily: &'static [f64],
    pub upper: Option<Upper>,
}

impl Micro {
    /// The day's figure for `values`, or `None` when it has none.
    pub fn daily(&self, values: DailyValues) -> Option<f64> {
        self.daily.get(values.column()).copied()
    }
}

const fn micro(
    key: &'static str,
    label: &'static str,
    unit: &'static str,
    group: MicroGroup,
    kind: MicroKind,
    daily: &'static [f64],
) -> Micro {
    Micro { key, label, unit, group, kind, daily, upper: None }
}

const fn upper(under_51: f64, from_51: f64, scope: UpperScope) -> Upper {
    Upper { under_51, from_51, scope }
}

const fn limited(
    key: &'static str,
    label: &'static str,
    unit: &'static str,
    group: MicroGroup,
    kind: MicroKind,
    daily: &'static [f64],
    upper: Upper,
) -> Micro {
    Micro { key, label, unit, group, kind, daily, upper: Some(upper) }
}

use MicroGroup::{Mineral, Other, Vitamin};
use MicroKind::{Aim, Info, Limit};
use UpperScope::{SupplementsOnly, Total};

/// Every nutrient beyond the macronutrients, in the order they are shown.
/// Daily figures: label DV, man <51, man 51+, woman <51, woman 51+.
/// Upper limits: National Academies adult TULs, under 51 and 51+.
/// Vitamin A has no upper limit here: its limit is for preformed retinol
/// only, which a total in RAE does not separate.
pub const MICROS: &[Micro] = &[
    micro("vitamin_a_ug", "Vitamin A", "µg", Vitamin, Aim, &[900.0, 900.0, 900.0, 700.0, 700.0]),
    limited(
        "vitamin_c_mg",
        "Vitamin C",
        "mg",
        Vitamin,
        Aim,
        &[90.0, 90.0, 90.0, 75.0, 75.0],
        upper(2000.0, 2000.0, Total),
    ),
    limited(
        "vitamin_d_ug",
        "Vitamin D",
        "µg",
        Vitamin,
        Aim,
        &[20.0, 15.0, 15.0, 15.0, 15.0],
        upper(100.0, 100.0, Total),
    ),
    limited(
        "vitamin_e_mg",
        "Vitamin E",
        "mg",
        Vitamin,
        Aim,
        &[15.0, 15.0, 15.0, 15.0, 15.0],
        upper(1000.0, 1000.0, SupplementsOnly),
    ),
    micro("vitamin_k_ug", "Vitamin K", "µg", Vitamin, Aim, &[120.0, 120.0, 120.0, 90.0, 90.0]),
    micro("thiamin_mg", "Thiamin (B1)", "mg", Vitamin, Aim, &[1.2, 1.2, 1.2, 1.1, 1.1]),
    micro("riboflavin_mg", "Riboflavin (B2)", "mg", Vitamin, Aim, &[1.3, 1.3, 1.3, 1.1, 1.1]),
    limited(
        "niacin_mg",
        "Niacin (B3)",
        "mg",
        Vitamin,
        Aim,
        &[16.0, 16.0, 16.0, 14.0, 14.0],
        upper(35.0, 35.0, SupplementsOnly),
    ),
    limited(
        "vitamin_b6_mg",
        "Vitamin B6",
        "mg",
        Vitamin,
        Aim,
        &[1.7, 1.3, 1.7, 1.3, 1.5],
        upper(100.0, 100.0, Total),
    ),
    limited(
        "folate_ug",
        "Folate",
        "µg",
        Vitamin,
        Aim,
        &[400.0, 400.0, 400.0, 400.0, 400.0],
        upper(1000.0, 1000.0, SupplementsOnly),
    ),
    micro("vitamin_b12_ug", "Vitamin B12", "µg", Vitamin, Aim, &[2.4, 2.4, 2.4, 2.4, 2.4]),
    limited(
        "choline_mg",
        "Choline",
        "mg",
        Vitamin,
        Aim,
        &[550.0, 550.0, 550.0, 425.0, 425.0],
        upper(3500.0, 3500.0, Total),
    ),
    limited(
        "calcium_mg",
        "Calcium",
        "mg",
        Mineral,
        Aim,
        &[1300.0, 1000.0, 1000.0, 1000.0, 1200.0],
        upper(2500.0, 2000.0, Total),
    ),
    limited(
        "iron_mg",
        "Iron",
        "mg",
        Mineral,
        Aim,
        &[18.0, 8.0, 8.0, 18.0, 8.0],
        upper(45.0, 45.0, Total),
    ),
    limited(
        "magnesium_mg",
        "Magnesium",
        "mg",
        Mineral,
        Aim,
        &[420.0, 420.0, 420.0, 320.0, 320.0],
        upper(350.0, 350.0, SupplementsOnly),
    ),
    limited(
        "phosphorus_mg",
        "Phosphorus",
        "mg",
        Mineral,
        Aim,
        &[1250.0, 700.0, 700.0, 700.0, 700.0],
        upper(4000.0, 4000.0, Total),
    ),
    micro(
        "potassium_mg",
        "Potassium",
        "mg",
        Mineral,
        Aim,
        &[4700.0, 3400.0, 3400.0, 2600.0, 2600.0],
    ),
    limited(
        "zinc_mg",
        "Zinc",
        "mg",
        Mineral,
        Aim,
        &[11.0, 11.0, 11.0, 8.0, 8.0],
        upper(40.0, 40.0, Total),
    ),
    limited(
        "copper_mg",
        "Copper",
        "mg",
        Mineral,
        Aim,
        &[0.9, 0.9, 0.9, 0.9, 0.9],
        upper(10.0, 10.0, Total),
    ),
    limited(
        "selenium_ug",
        "Selenium",
        "µg",
        Mineral,
        Aim,
        &[55.0, 55.0, 55.0, 55.0, 55.0],
        upper(400.0, 400.0, Total),
    ),
    micro(
        "cholesterol_mg",
        "Cholesterol",
        "mg",
        Other,
        Limit,
        &[300.0, 300.0, 300.0, 300.0, 300.0],
    ),
    micro("caffeine_mg", "Caffeine", "mg", Other, Info, &[]),
    micro("alcohol_g", "Alcohol", "g", Other, Info, &[]),
];

/// How much `food + supplements` (or supplements alone, by the limit's
/// scope) is over `key`'s upper limit for `values`, if it is.
pub fn over_upper(key: &str, food: f64, supplements: f64, values: DailyValues) -> Option<f64> {
    let upper = find(key)?.upper?;
    let amount = match upper.scope {
        UpperScope::Total => food + supplements,
        UpperScope::SupplementsOnly => supplements,
    };
    let over = amount - upper.limit(values);
    (over > 0.0).then_some(over)
}

/// The nutrient called `key`, if the app knows it.
pub fn find(key: &str) -> Option<&'static Micro> {
    MICROS.iter().find(|m| m.key == key)
}

/// What the `nutrient_catalog` command answers for one nutrient: everything
/// the interface needs to draw it against any of the [`DailyValues`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MicroInfo {
    pub key: String,
    pub label: String,
    pub unit: String,
    pub group: MicroGroup,
    pub kind: MicroKind,
    /// The day's figure under each [`DailyValues`]; empty for
    /// [`MicroKind::Info`].
    pub daily: std::collections::BTreeMap<String, f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upper: Option<UpperInfo>,
}

/// [`MICROS`] as [`MicroInfo`], in order.
pub fn catalog() -> Vec<MicroInfo> {
    MICROS
        .iter()
        .map(|m| MicroInfo {
            key: m.key.to_string(),
            label: m.label.to_string(),
            unit: m.unit.to_string(),
            group: m.group,
            kind: m.kind,
            daily: DailyValues::ALL
                .iter()
                .filter_map(|v| {
                    let key = serde_json::to_value(v).ok()?.as_str()?.to_string();
                    Some((key, m.daily(*v)?))
                })
                .collect(),
            upper: m.upper.map(|u| UpperInfo {
                under_51: u.under_51,
                from_51: u.from_51,
                scope: u.scope,
            }),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_aim_and_limit_has_a_figure_for_every_yardstick_and_info_has_none() {
        for m in MICROS {
            match m.kind {
                MicroKind::Info => assert!(m.daily.is_empty(), "{}", m.key),
                _ => {
                    assert_eq!(m.daily.len(), DailyValues::ALL.len(), "{}", m.key);
                    assert!(m.daily.iter().all(|v| *v > 0.0), "{}", m.key);
                }
            }
        }
    }

    #[test]
    fn keys_are_unique_and_carry_their_unit() {
        let mut seen = std::collections::HashSet::new();
        for m in MICROS {
            assert!(seen.insert(m.key), "{} twice", m.key);
            let suffix = match m.unit {
                "mg" => "_mg",
                "µg" => "_ug",
                "g" => "_g",
                other => panic!("unit {other}"),
            };
            assert!(m.key.ends_with(suffix), "{}", m.key);
        }
    }

    #[test]
    fn a_man_needs_less_iron_than_the_label_says() {
        let iron = find("iron_mg").unwrap();
        assert_eq!(iron.daily(DailyValues::Label), Some(18.0));
        assert_eq!(iron.daily(DailyValues::ManUnder51), Some(8.0));
        assert_eq!(find("caffeine_mg").unwrap().daily(DailyValues::Label), None);
    }

    #[test]
    fn upper_limits_read_their_scope_and_yardstick() {
        // Vitamin C is a total: food and supplements add up.
        assert_eq!(over_upper("vitamin_c_mg", 1800.0, 100.0, DailyValues::ManUnder51), None);
        assert_eq!(over_upper("vitamin_c_mg", 1900.0, 200.0, DailyValues::ManUnder51), Some(100.0));
        // Magnesium is supplements only: food does not count.
        assert_eq!(over_upper("magnesium_mg", 500.0, 100.0, DailyValues::ManUnder51), None);
        assert_eq!(over_upper("magnesium_mg", 500.0, 400.0, DailyValues::ManUnder51), Some(50.0));
        // Calcium falls from 2500 to 2000 at 51, and the label uses under 51.
        assert_eq!(over_upper("calcium_mg", 2300.0, 0.0, DailyValues::ManUnder51), None);
        assert_eq!(over_upper("calcium_mg", 2300.0, 0.0, DailyValues::Man51Plus), Some(300.0));
        assert_eq!(over_upper("calcium_mg", 2300.0, 0.0, DailyValues::Label), None);
        // Vitamin A deliberately has no upper limit here.
        assert_eq!(over_upper("vitamin_a_ug", 9000.0, 9000.0, DailyValues::ManUnder51), None);

        let catalogued = catalog();
        let calcium = catalogued.iter().find(|m| m.key == "calcium_mg").unwrap();
        let u = calcium.upper.as_ref().unwrap();
        assert_eq!((u.under_51, u.from_51, u.scope), (2500.0, 2000.0, UpperScope::Total));
    }

    #[test]
    fn the_catalog_names_every_yardstick_as_the_wire_does() {
        let iron = catalog().into_iter().find(|m| m.key == "iron_mg").unwrap();
        assert_eq!(iron.daily.get("manUnder51"), Some(&8.0));
        assert_eq!(iron.daily.len(), 5);
    }
}
