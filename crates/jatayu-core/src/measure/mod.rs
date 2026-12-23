//! Measures: one way to say what can be measured, to keep what was, and to
//! read any of it. The design is `docs/plans/measures.md`.
//!
//! Four things, and which is which matters:
//!
//! - A **measure** ([`MeasureInfo`]) is what can be measured, written in code:
//!   "speaking pace", in words a minute, whose several values become one by
//!   their median, and which is Meetings' data. The list is [`catalogue`].
//! - An **observation** ([`Observation`]) is what an app wrote down about one
//!   event: all its numbers together, with what was true at the time. Sealed,
//!   one row an event. Only an app that has nowhere else to keep its numbers
//!   writes one; a workout or a finished task is worked out from its own
//!   record when asked, and never copied.
//! - A **tracker** ([`crate::tracker::Tracker`]) is what the person follows.
//! - A **point** ([`Point`]) is how any of it is read, and is never stored.
//!
//! Nothing summarised is stored either: a day's median is worked out by
//! [`summary`] when somebody asks.
//!
//! Everything is read through one door, `Vault::measured` and the tracker
//! calls beside it, each of which takes an [`Access`]: who is asking, and
//! whether anybody asked at all.

mod access;
mod catalogue;
pub mod compare;
mod observation;
mod point;
mod said;

pub use access::Access;
pub(crate) use catalogue::of_stat;
pub use catalogue::{
    FINISHED, Grain, MeasureEntry, MeasureInfo, SCREEN_TIME, TASKS_DONE, TIME, catalogue,
    eloquence, find, health_key, meetings, workout_key,
};
pub use observation::{
    Circumstance, Observation, ObservationQuery, ObservedValue, Only, Origin, Projection, context,
    observation_aad,
};
pub use point::{Bucket, Follow, Point, PointQuery, Summary, median, quantile, reduce, summary};
pub(crate) use said::{CountedTarget, measured_words, one_number};
