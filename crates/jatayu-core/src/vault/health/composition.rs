//! Body composition from what the vault holds: the readings, the newest
//! body scan's, the newest check-in's body fat, the profile and the recent
//! active energy, handed to [`crate::health::composition::compose`].

use super::data::{day_bounds, latest_before_from, mean_of, minus_days};
use crate::error::Result;
use crate::health::composition::{ACTIVE_DAYS, SCAN_SOURCE};
use crate::health::{BodyComposition, CompositionInputs, Latest, Metric, Stat};
use crate::vault::Vault;
use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp};

/// How far back a scan source is read: a scan older than about three years
/// is not a current figure, and the walk back must stay bounded on a series
/// with years of a scale's readings.
const SCAN_LOOKBACK_DAYS: i64 = 1100;

impl Vault {
    /// The newest sample of each of `metrics` filed under `source` (matched
    /// without regard to case or surrounding space) at or before the end of
    /// `on` in the person's zone, with that source's value a month before it.
    /// Metrics with nothing from that source are left out.
    pub fn health_latest_from(
        &self,
        metrics: &[Metric],
        on: Date,
        source: &str,
    ) -> Result<Vec<Latest>> {
        let (_, end) = day_bounds(on, on, &self.zone());
        let floor = end
            .checked_sub(SignedDuration::from_hours(SCAN_LOOKBACK_DAYS * 24))
            .unwrap_or(Timestamp::MIN);
        latest_before_from(self, metrics, end, floor, source)
    }

    /// The body's composition as of the end of `on`.
    pub fn body_composition(&self, on: Date) -> Result<BodyComposition> {
        let zone = self.zone();
        let (_, end) = day_bounds(on, on, &zone);
        let settings = self.health_settings()?;
        let profile = &settings.profile;
        let latest = self.health_latest(
            &[
                Metric::Weight,
                Metric::BodyFat,
                Metric::LeanBodyMass,
                Metric::WaistCircumference,
                Metric::VisceralFat,
                Metric::BoneDensity,
            ],
            on,
        )?;
        let height_m = match profile.height_cm {
            Some(cm) => Some(cm / 100.0),
            None => self
                .health_latest(&[Metric::Height], on)?
                .into_iter()
                .next()
                .map(|latest| latest.value),
        };
        let scans = self.health_latest_from(
            &[Metric::BodyFat, Metric::LeanBodyMass, Metric::VisceralFat, Metric::BoneDensity],
            on,
            SCAN_SOURCE,
        )?;
        let checkin = self
            .list_body_checkins(None, Some(end))?
            .into_iter()
            .filter_map(|checkin| checkin.body_fat_pct.map(|pct| (checkin.at, pct)))
            .max_by_key(|(at, _)| *at);
        let daily = self.health_daily(
            Metric::ActiveEnergy,
            Stat::Sum,
            minus_days(on, ACTIVE_DAYS - 1),
            on,
            "",
        )?;
        let active_energy = mean_of(daily.values().copied().filter(|value| *value > 0.0));
        let inputs = CompositionInputs {
            sex: profile.sex,
            age: profile.age_on(on),
            height_m,
            latest,
            scans,
            checkin,
            active_energy,
        };
        Ok(crate::health::composition::compose(on, &inputs))
    }
}
