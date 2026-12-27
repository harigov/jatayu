//! Body check-ins: a dated look at the body -- photos and what a model read
//! from them, or sizes set by hand -- and the estimate the person reviews
//! before saving it.
//!
//! A size is -1..1: the group's apparent size against an average untrained
//! adult of the same sex and height. Moving one group is a guess, so the
//! model is asked what changed and the person can nudge every number before
//! it is kept.

use super::mind::BodyRegion;
use crate::error::{Error, Result};
use crate::id::{BodyCheckinId, FileId};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::Offset;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The most photos one check-in may carry.
pub const MAX_PHOTOS: usize = 6;
/// The lowest and highest body fat a check-in may hold, in percent.
pub const MIN_BODY_FAT_PCT: f64 = 2.0;
pub const MAX_BODY_FAT_PCT: f64 = 70.0;

/// One of the nine groups the body's shape is sized by (see the plan's table).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum SizeGroup {
    Chest,
    Back,
    Shoulders,
    Arms,
    Forearms,
    Waist,
    Glutes,
    Thighs,
    Calves,
}

impl SizeGroup {
    /// Fixed order everywhere: the plan's table, then lists and prompts.
    pub const ALL: [SizeGroup; 9] = [
        SizeGroup::Chest,
        SizeGroup::Back,
        SizeGroup::Shoulders,
        SizeGroup::Arms,
        SizeGroup::Forearms,
        SizeGroup::Waist,
        SizeGroup::Glutes,
        SizeGroup::Thighs,
        SizeGroup::Calves,
    ];

    /// The camelCase word serde uses.
    pub fn key(self) -> &'static str {
        match self {
            SizeGroup::Chest => "chest",
            SizeGroup::Back => "back",
            SizeGroup::Shoulders => "shoulders",
            SizeGroup::Arms => "arms",
            SizeGroup::Forearms => "forearms",
            SizeGroup::Waist => "waist",
            SizeGroup::Glutes => "glutes",
            SizeGroup::Thighs => "thighs",
            SizeGroup::Calves => "calves",
        }
    }

    /// The name a person reads.
    pub fn label(self) -> &'static str {
        match self {
            SizeGroup::Chest => "Chest",
            SizeGroup::Back => "Back",
            SizeGroup::Shoulders => "Shoulders",
            SizeGroup::Arms => "Arms",
            SizeGroup::Forearms => "Forearms",
            SizeGroup::Waist => "Waist",
            SizeGroup::Glutes => "Glutes",
            SizeGroup::Thighs => "Thighs",
            SizeGroup::Calves => "Calves",
        }
    }

    /// The body regions a group colours on the mesh.
    pub fn regions(self) -> &'static [BodyRegion] {
        match self {
            SizeGroup::Chest => &[BodyRegion::Chest],
            SizeGroup::Back => &[BodyRegion::Lats, BodyRegion::MiddleBack],
            SizeGroup::Shoulders => &[BodyRegion::Shoulders],
            SizeGroup::Arms => &[BodyRegion::Biceps, BodyRegion::Triceps],
            SizeGroup::Forearms => &[BodyRegion::Forearms],
            SizeGroup::Waist => &[BodyRegion::Abdominals],
            SizeGroup::Glutes => &[BodyRegion::Glutes],
            SizeGroup::Thighs => &[
                BodyRegion::Quadriceps,
                BodyRegion::Hamstrings,
                BodyRegion::Adductors,
                BodyRegion::Abductors,
            ],
            SizeGroup::Calves => &[BodyRegion::Calves],
        }
    }
}

/// Which way the person was facing in a check-in photo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum PhotoView {
    Front,
    Side,
    Back,
}

/// One photo kept with a check-in, and the view it shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CheckinPhoto {
    pub file: FileId,
    pub view: PhotoView,
}

/// How a check-in was made: from photos, or by setting the sizes by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum CheckinSource {
    Photos,
    Hand,
}

/// Where a check-in's body fat came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum BodyFatFrom {
    /// The person gave the number.
    Typed,
    /// A model judged it.
    Model {
        #[serde(default)]
        name: String,
    },
    /// Copied from a body scan's reading.
    Scan,
    /// Copied from an earlier check-in: `from` is the day it was first had.
    Carried { from: Date },
}

/// A dated look at the body: photos and what was read from them, or sizes set
/// by hand. The 3D body is shaped by the newest one on or before the day drawn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BodyCheckin {
    pub id: BodyCheckinId,
    pub at: Timestamp,
    pub offset_min: i16,
    pub source: CheckinSource,
    #[serde(default)]
    pub photos: Vec<CheckinPhoto>,
    #[serde(default)]
    pub body_fat_pct: Option<f64>,
    /// Where `body_fat_pct` came from; `None` is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_fat_from: Option<BodyFatFrom>,
    #[serde(default)]
    pub sizes: BTreeMap<SizeGroup, f64>,
    /// The model's one or two sentences on what changed, kept with the record.
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub note: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl BodyCheckin {
    /// Keep every number inside what a body can be: sizes clamped to -1..1
    /// with non-finite ones dropped, body fat bounded, photos capped at six
    /// and no file named twice.
    pub fn validate(&mut self) -> Result<()> {
        self.sizes.retain(|_, size| size.is_finite());
        for size in self.sizes.values_mut() {
            *size = size.clamp(-1.0, 1.0);
        }
        self.body_fat_pct = self
            .body_fat_pct
            .filter(|pct| pct.is_finite())
            .map(|pct| pct.clamp(MIN_BODY_FAT_PCT, MAX_BODY_FAT_PCT));
        if self.body_fat_pct.is_none() {
            self.body_fat_from = None;
        }
        self.photos.truncate(MAX_PHOTOS);
        let mut seen = std::collections::HashSet::new();
        if !self.photos.iter().all(|photo| seen.insert(photo.file)) {
            return Err(Error::Invalid("a check-in's photos must be different files".into()));
        }
        Ok(())
    }

    /// The day the body fat was first had: the one it was carried from, else
    /// the check-in's own where it was made.
    fn body_fat_day(&self) -> Date {
        if let Some(BodyFatFrom::Carried { from }) = self.body_fat_from {
            return from;
        }
        Offset::from_seconds(i32::from(self.offset_min) * 60)
            .unwrap_or(Offset::UTC)
            .to_datetime(self.at)
            .date()
    }

    /// The body fat and when it was had, for choosing the newest figure. A
    /// carried number is as old as the day it came from (its noon), so it is
    /// not taken for newer than a measurement made since.
    pub fn body_fat_reading(&self) -> Option<(Timestamp, f64)> {
        let pct = self.body_fat_pct?;
        let at = match self.body_fat_from {
            Some(BodyFatFrom::Carried { from }) => {
                Offset::from_seconds(i32::from(self.offset_min) * 60)
                    .unwrap_or(Offset::UTC)
                    .to_timestamp(from.at(12, 0, 0, 0))
                    .map_or(self.at, |noon| noon.min(self.at))
            }
            _ => self.at,
        };
        Some((at, pct))
    }
}

/// What a model read from a check-in's photos; the person reviews it before saving.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BodyEstimate {
    pub body_fat_pct: Option<f64>,
    /// Where `body_fat_pct` came from, to be saved with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_fat_from: Option<BodyFatFrom>,
    pub sizes: BTreeMap<SizeGroup, f64>,
    pub summary: String,
    /// Things that made the photos hard to read ("The back photo is too dark").
    pub problems: Vec<String>,
    /// The check-in compared against, if any.
    pub compared_with: Option<BodyCheckinId>,
}

/// Fills what a new check-in leaves out from the one before it, so a group
/// the photos did not show (a front photo hides the back) keeps its last
/// size rather than falling back to average, and the body fat carries on,
/// marked with the day it was first had. Answers the groups it filled.
pub fn carry_forward(
    sizes: &mut BTreeMap<SizeGroup, f64>,
    body_fat_pct: &mut Option<f64>,
    body_fat_from: &mut Option<BodyFatFrom>,
    earlier: &BodyCheckin,
) -> Vec<SizeGroup> {
    let mut filled = Vec::new();
    for (group, size) in &earlier.sizes {
        if size.is_finite() && !sizes.contains_key(group) {
            sizes.insert(*group, size.clamp(-1.0, 1.0));
            filled.push(*group);
        }
    }
    if body_fat_pct.is_none()
        && let Some(pct) = earlier.body_fat_pct.filter(|pct| pct.is_finite())
    {
        *body_fat_pct = Some(pct);
        *body_fat_from = Some(BodyFatFrom::Carried { from: earlier.body_fat_day() });
    }
    filled
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;

    #[test]
    fn what_a_check_in_leaves_out_carries_on_from_the_one_before() {
        let now = Timestamp::now();
        let earlier = BodyCheckin {
            id: BodyCheckinId::new(),
            at: now,
            offset_min: 0,
            source: CheckinSource::Photos,
            photos: Vec::new(),
            body_fat_pct: Some(20.0),
            body_fat_from: Some(BodyFatFrom::Typed),
            sizes: BTreeMap::from([
                (SizeGroup::Back, 0.4),
                (SizeGroup::Arms, 0.2),
                (SizeGroup::Calves, 0.3),
            ]),
            summary: String::new(),
            note: String::new(),
            created_at: now,
            updated_at: now,
        };
        let mut sizes = BTreeMap::from([(SizeGroup::Arms, 0.3)]);
        let mut fat = None;
        let mut from = None;
        let filled = carry_forward(&mut sizes, &mut fat, &mut from, &earlier);
        assert_eq!(filled, vec![SizeGroup::Back, SizeGroup::Calves]);
        assert_eq!(sizes.get(&SizeGroup::Arms), Some(&0.3), "what was read is kept");
        assert_eq!(sizes.get(&SizeGroup::Back), Some(&0.4));
        assert_eq!(fat, Some(20.0));
        assert_eq!(from, Some(BodyFatFrom::Carried { from: earlier.body_fat_day() }));

        let mut fat = Some(18.0);
        let mut from = Some(BodyFatFrom::Typed);
        carry_forward(&mut sizes, &mut fat, &mut from, &earlier);
        assert_eq!(fat, Some(18.0), "a body fat that was read is kept");
        assert_eq!(from, Some(BodyFatFrom::Typed));
    }

    #[test]
    fn a_body_fat_carried_on_is_as_old_as_the_day_it_came_from() {
        let at: Timestamp = "2026-12-20T09:00:00Z".parse().unwrap();
        let mut first = BodyCheckin {
            id: BodyCheckinId::new(),
            at: "2026-06-01T09:00:00Z".parse().unwrap(),
            offset_min: 0,
            source: CheckinSource::Hand,
            photos: Vec::new(),
            body_fat_pct: Some(22.0),
            body_fat_from: Some(BodyFatFrom::Typed),
            sizes: BTreeMap::new(),
            summary: String::new(),
            note: String::new(),
            created_at: at,
            updated_at: at,
        };
        assert_eq!(first.body_fat_reading(), Some((first.at, 22.0)));

        // Carried twice over, it still dates from June.
        for _ in 0..2 {
            let (mut fat, mut from) = (None, None);
            carry_forward(&mut BTreeMap::new(), &mut fat, &mut from, &first);
            first = BodyCheckin { at, body_fat_pct: fat, body_fat_from: from, ..first };
        }
        let noon: Timestamp = "2026-06-01T12:00:00Z".parse().unwrap();
        assert_eq!(first.body_fat_reading(), Some((noon, 22.0)));
    }

    #[test]
    fn the_groups_are_in_the_plans_order_and_name_their_regions() {
        assert_eq!(SizeGroup::ALL.len(), 9);
        for (position, group) in SizeGroup::ALL.iter().enumerate() {
            assert_eq!(
                serde_json::to_string(group).unwrap(),
                format!("\"{}\"", group.key()),
                "{group:?}"
            );
            assert!(!group.label().is_empty());
            assert!(!group.regions().is_empty(), "{group:?}");
            assert!(
                SizeGroup::ALL[..position].iter().all(|other| other < group),
                "{group:?} is out of order"
            );
        }
        assert_eq!(SizeGroup::Back.regions(), &[BodyRegion::Lats, BodyRegion::MiddleBack]);
    }

    #[test]
    fn validation_clamps_sizes_bounds_body_fat_caps_photos_and_refuses_duplicates() {
        let now = Timestamp::from_second(1_800_000_000).unwrap();
        let mut checkin = BodyCheckin {
            id: BodyCheckinId::new(),
            at: now,
            offset_min: 0,
            source: CheckinSource::Photos,
            photos: (0..8)
                .map(|_| CheckinPhoto { file: FileId::new(), view: PhotoView::Front })
                .collect(),
            body_fat_pct: Some(99.0),
            body_fat_from: None,
            sizes: BTreeMap::from([
                (SizeGroup::Chest, 3.0),
                (SizeGroup::Arms, -3.0),
                (SizeGroup::Waist, f64::NAN),
            ]),
            summary: String::new(),
            note: String::new(),
            created_at: now,
            updated_at: now,
        };
        checkin.validate().unwrap();
        assert_eq!(checkin.photos.len(), MAX_PHOTOS);
        assert_eq!(checkin.body_fat_pct, Some(MAX_BODY_FAT_PCT));
        assert_eq!(checkin.sizes.get(&SizeGroup::Chest), Some(&1.0));
        assert_eq!(checkin.sizes.get(&SizeGroup::Arms), Some(&-1.0));
        assert!(!checkin.sizes.contains_key(&SizeGroup::Waist));

        let mut duplicate = BodyCheckin { photos: Vec::new(), ..checkin };
        let file = FileId::new();
        duplicate.photos = vec![
            CheckinPhoto { file, view: PhotoView::Front },
            CheckinPhoto { file, view: PhotoView::Side },
        ];
        assert!(matches!(duplicate.validate(), Err(Error::Invalid(_))));
    }
}
