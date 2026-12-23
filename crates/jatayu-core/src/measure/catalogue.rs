//! Everything that can be measured, said once: its name, its unit, how
//! several values become one, whose data it is.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::agent::tools::Domain;
use crate::health::{Metric, Stat};
use crate::tracker::{Aggregate, WorkoutMeasure};

/// How finely a measure is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Grain {
    /// A point for every event: a meeting, a workout.
    Event,
    /// A point a day.
    Day,
}

/// One thing that can be measured.
#[derive(Debug, Clone, PartialEq)]
pub struct MeasureInfo {
    /// `meetings.pace`. Never changes once shipped: it is stored on trackers
    /// and in observations.
    pub key: Cow<'static, str>,
    pub name: &'static str,
    pub unit: &'static str,
    /// How several become one.
    pub stat: Aggregate,
    /// What it can be. A value outside is dropped and logged, never clamped:
    /// a wrong number moved to the edge of the range is still wrong.
    pub range: (f64, f64),
    /// Whose data it is, and so who may read it.
    pub domain: Domain,
    pub grain: Grain,
    /// May the assistant bring it up by itself? False for scores.
    pub unprompted: bool,
}

/// [`MeasureInfo`] as the interface is told it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeasureEntry {
    pub key: String,
    pub name: String,
    pub unit: String,
    pub stat: Aggregate,
    pub low: f64,
    pub high: f64,
    /// The app it comes from, as a person calls it: "Meetings".
    pub app: String,
    pub grain: Grain,
    /// Kept as observations, so a tracker can follow it with
    /// [`TrackerSource::Measure`](crate::tracker::TrackerSource::Measure).
    pub observed: bool,
}

impl MeasureInfo {
    /// Is this kept as observations, rather than worked out from an app's own
    /// records?
    pub fn is_observed(&self) -> bool {
        self.key.starts_with("meetings.")
    }

    pub fn in_range(&self, value: f64) -> bool {
        value.is_finite() && value >= self.range.0 && value <= self.range.1
    }

    pub fn entry(&self) -> MeasureEntry {
        MeasureEntry {
            key: self.key.to_string(),
            name: self.name.into(),
            unit: self.unit.into(),
            stat: self.stat,
            low: self.range.0,
            high: self.range.1,
            app: self.domain.label().into(),
            grain: self.grain,
            observed: self.is_observed(),
        }
    }
}

/// How the owner spoke in a meeting. See `crate::meeting::speaking`.
pub mod meetings {
    pub const PACE: &str = "meetings.pace";
    pub const PAUSES: &str = "meetings.pauses";
    pub const LOUDNESS: &str = "meetings.loudness";
    pub const LOUDNESS_RANGE: &str = "meetings.loudness_range";
    pub const PITCH_RANGE: &str = "meetings.pitch_range";
    pub const MINUTES: &str = "meetings.minutes";
    pub const SHARE: &str = "meetings.share";
}

/// How well they put it. See `crate::meeting::eloquence`.
pub mod eloquence {
    /// The mean of the four below.
    pub const OVERALL: &str = "meetings.eloquence";
    pub const CLARITY: &str = "meetings.clarity";
    pub const CONCISION: &str = "meetings.concision";
    pub const STRUCTURE: &str = "meetings.structure";
    pub const WORDING: &str = "meetings.wording";
    pub const ALL: [&str; 5] = [OVERALL, CLARITY, CONCISION, STRUCTURE, WORDING];
}

pub const TIME: &str = "time.minutes";
pub const FINISHED: &str = "library.finished";
pub const SCREEN_TIME: &str = "screentime.minutes";
pub const TASKS_DONE: &str = "tasks.done";

pub fn health_key(metric: Metric) -> String {
    format!("health.{}", metric.key())
}

pub fn workout_key(measure: WorkoutMeasure) -> &'static str {
    match measure {
        WorkoutMeasure::Sessions => "workouts.sessions",
        WorkoutMeasure::Minutes => "workouts.minutes",
        WorkoutMeasure::Kilometres => "workouts.kilometres",
    }
}

/// Every measure there is.
pub fn catalogue() -> &'static [MeasureInfo] {
    static ALL: LazyLock<Vec<MeasureInfo>> = LazyLock::new(build);
    &ALL
}

pub fn find(key: &str) -> Option<&'static MeasureInfo> {
    static BY_KEY: LazyLock<HashMap<&'static str, &'static MeasureInfo>> =
        LazyLock::new(|| catalogue().iter().map(|m| (m.key.as_ref(), m)).collect());
    BY_KEY.get(key).copied()
}

fn build() -> Vec<MeasureInfo> {
    let row = |key: &'static str,
               name: &'static str,
               unit: &'static str,
               stat: Aggregate,
               range: (f64, f64),
               domain: Domain,
               grain: Grain| MeasureInfo {
        key: Cow::Borrowed(key),
        name,
        unit,
        stat,
        range,
        domain,
        grain,
        unprompted: true,
    };
    let spoken = |key, name, unit, stat, range| {
        row(key, name, unit, stat, range, Domain::Meetings, Grain::Event)
    };
    let score = |key, name| MeasureInfo {
        unprompted: false,
        ..spoken(key, name, "", Aggregate::Median, (1.0, 10.0))
    };
    let any = (0.0, f64::MAX);
    use Aggregate::{Median, Sum};
    let mut all = vec![
        spoken(meetings::PACE, "Speaking pace", "wpm", Median, (40.0, 400.0)),
        spoken(meetings::PAUSES, "Pauses", "%", Median, (0.0, 90.0)),
        spoken(meetings::LOUDNESS, "Loudness", "dB", Median, (-60.0, 0.0)),
        spoken(meetings::LOUDNESS_RANGE, "Loudness range", "dB", Median, (0.0, 60.0)),
        spoken(meetings::PITCH_RANGE, "Pitch range", "semitones", Median, (0.0, 36.0)),
        spoken(meetings::MINUTES, "Minutes speaking", "min", Sum, (0.0, 1_440.0)),
        spoken(meetings::SHARE, "Share of the talking", "%", Median, (0.0, 100.0)),
        score(eloquence::OVERALL, "Eloquence"),
        score(eloquence::CLARITY, "Clarity"),
        score(eloquence::CONCISION, "Concision"),
        score(eloquence::STRUCTURE, "Structure"),
        score(eloquence::WORDING, "Word choice"),
        row(TIME, "Time spent", "min", Sum, any, Domain::Calendars, Grain::Day),
        row(FINISHED, "Finished in the library", "", Sum, any, Domain::Library, Grain::Day),
        row(SCREEN_TIME, "Screen time", "min", Sum, any, Domain::ScreenTime, Grain::Day),
        row(TASKS_DONE, "Tasks finished", "tasks", Sum, any, Domain::Tasks, Grain::Day),
    ];
    for (measure, name) in [
        (WorkoutMeasure::Sessions, "Workouts"),
        (WorkoutMeasure::Minutes, "Workout minutes"),
        (WorkoutMeasure::Kilometres, "Workout distance"),
    ] {
        all.push(row(
            workout_key(measure),
            name,
            measure.unit(),
            Sum,
            any,
            Domain::Health,
            Grain::Event,
        ));
    }
    all.extend(Metric::ALL.iter().map(|metric| {
        let info = metric.info();
        MeasureInfo {
            key: Cow::Owned(health_key(*metric)),
            name: info.name,
            unit: crate::tracker::health_unit(*metric),
            stat: of_stat(info.stat),
            range: (info.min, info.max),
            domain: Domain::Health,
            grain: Grain::Day,
            unprompted: true,
        }
    }));
    all
}

/// [`Stat`] is stored, and has an `Auto`; this is what it comes to. A share in
/// range is averaged over days, never added up.
pub(crate) fn of_stat(stat: Stat) -> Aggregate {
    match stat {
        Stat::Sum => Aggregate::Sum,
        Stat::Count => Aggregate::Count,
        Stat::Min => Aggregate::Min,
        Stat::Max => Aggregate::Max,
        Stat::Last => Aggregate::Last,
        Stat::Auto | Stat::Mean | Stat::InRange { .. } => Aggregate::Mean,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_used_once_and_found() {
        let mut seen = std::collections::HashSet::new();
        for info in catalogue() {
            assert!(seen.insert(info.key.clone()), "{} is there twice", info.key);
            assert_eq!(find(&info.key).map(|m| m.name), Some(info.name));
            assert!(info.range.0 < info.range.1, "{}", info.key);
        }
        assert!(find("meetings.nonsense").is_none());
    }

    #[test]
    fn only_scores_are_kept_from_being_brought_up() {
        for info in catalogue() {
            let score = eloquence::ALL.contains(&info.key.as_ref());
            assert_eq!(info.unprompted, !score, "{}", info.key);
        }
    }
}
