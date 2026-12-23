//! Storage for observations: what an app wrote down about one event. See
//! [`crate::measure`].
//!
//! In the clear are the origin's kind and id, the app and the day: that a
//! transcript was measured on a day, which `transcripts` and `recordings`
//! already show. The numbers and what was true at the time are sealed.
//!
//! An observation made from a transcript is written with it, by
//! [`MeetingStore::put_transcript`](super::meetings::MeetingStore::put_transcript).
//! [`ObservationStore::put_observation`] is for one with no record here to be
//! written with: an import.

use crate::error::Result;
use crate::measure::{Observation, ObservationQuery, Origin};

pub trait ObservationStore: Send + Sync {
    /// In order of the time they began. One this build cannot read is left
    /// out, never an error: a later version may have written it.
    fn list_observations(&self, query: &ObservationQuery) -> Result<Vec<Observation>>;

    fn get_observation(&self, origin: &Origin) -> Result<Option<Observation>>;

    /// Insert or replace, by its origin.
    fn put_observation(&self, observation: &Observation) -> Result<()>;

    /// Deleting one that is not there is not an error.
    fn delete_observation(&self, origin: &Origin) -> Result<()>;
}
