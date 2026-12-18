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
        self.photos.truncate(MAX_PHOTOS);
        let mut seen = std::collections::HashSet::new();
        if !self.photos.iter().all(|photo| seen.insert(photo.file)) {
            return Err(Error::Invalid("a check-in's photos must be different files".into()));
        }
        Ok(())
    }
}

/// What a model read from a check-in's photos; the person reviews it before saving.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct BodyEstimate {
    pub body_fat_pct: Option<f64>,
    pub sizes: BTreeMap<SizeGroup, f64>,
    pub summary: String,
    /// Things that made the photos hard to read ("The back photo is too dark").
    pub problems: Vec<String>,
    /// The check-in compared against, if any.
    pub compared_with: Option<BodyCheckinId>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;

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
