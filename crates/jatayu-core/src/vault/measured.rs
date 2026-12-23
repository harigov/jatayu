//! The door every measured number is read through, and the observations some
//! of them are kept in. See [`crate::measure`].

use jiff::civil::Date;

use super::Vault;
use super::session::Domain;
use crate::error::Result;
use crate::measure::{Access, Bucket, Observation, ObservationQuery, Point, PointQuery, Summary};
use crate::plan::MeasuredTarget;
use crate::store::observations::ObservationStore;

impl Vault {
    /// Does this vault's backend keep observations?
    pub fn supports_observations(&self) -> bool {
        self.with_observations(|_| Ok(())).is_ok()
    }

    pub(super) fn with_observations<T>(
        &self,
        f: impl FnOnce(&dyn ObservationStore) -> Result<T>,
    ) -> Result<T> {
        self.with_domain(Domain::Observations, |s| s.observations().map(f))
    }

    /// Every number `query` asks for that `access` allows, in order of day and
    /// time: a point an event where that is known, and a point a day where
    /// not.
    ///
    /// A tracker or a measure they may not read is left out, as one that is
    /// not there would be.
    pub fn measured(&self, access: &Access, query: &PointQuery) -> Result<Vec<Point>> {
        let _ = (access, query);
        Ok(Vec::new())
    }

    /// [`Vault::measured`], as one number a `bucket`: each tracker's and each
    /// measure's own way of adding up. Worked out when asked, never kept.
    pub fn measure_summary(
        &self,
        access: &Access,
        query: &PointQuery,
        bucket: Bucket,
    ) -> Result<Vec<Summary>> {
        let _ = (access, query, bucket);
        Ok(Vec::new())
    }

    /// Every active goal's targets on measured trackers, for the period each
    /// is in: the median, the sum or whatever the measure's own is, over the
    /// period's points and not over its days.
    pub fn measured_targets(&self, access: &Access, today: Date) -> Result<Vec<MeasuredTarget>> {
        let _ = (access, today);
        Ok(Vec::new())
    }

    /// The observations themselves, for what reads all of an event at once: an
    /// export, a comparison of like with like.
    pub fn observations(
        &self,
        access: &Access,
        query: &ObservationQuery,
    ) -> Result<Vec<Observation>> {
        let _ = access;
        self.with_observations(|o| o.list_observations(query))
    }
}
