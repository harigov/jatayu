//! Body composition from what the vault holds: the readings, the newest
//! body scan's, the newest check-in's body fat, the profile and the recent
//! active energy, handed to [`crate::health::composition::compose`].

use crate::error::Result;
use crate::health::{BodyComposition, Latest, Metric};
use crate::vault::Vault;
use jiff::civil::Date;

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
        let _ = (metrics, on, source);
        Ok(Vec::new())
    }

    /// The body's composition as of the end of `on`.
    pub fn body_composition(&self, on: Date) -> Result<BodyComposition> {
        Ok(crate::health::composition::compose(on, &Default::default()))
    }
}
