//! Everything that can be measured, said once: its name, its unit, how
//! several values become one, whose data it is.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use super::context;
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
    /// Is it kept as observations, rather than worked out from an app's own
    /// records? A tracker can then follow it with
    /// [`TrackerSource::Measure`](crate::tracker::TrackerSource::Measure).
    pub observed: bool,
    /// What one of its points is of, in a sentence: a "meeting".
    pub event: &'static str,
    /// What an event of it is known by: the keys of [`context`] a tracker may
    /// be narrowed by, and a change may be put down to.
    pub known_by: &'static [&'static str],
    /// The one of `known_by` its values only mean something within. A loudness
    /// says as much about the microphone as about the voice, so two of them
    /// are never put into one number.
    pub within: Option<&'static str>,
    /// Is it put forward to be followed? False while it is kept and nobody
    /// has yet checked that it says anything.
    pub offered: bool,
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
    /// See [`MeasureInfo::observed`], and the fields of the same names.
    pub observed: bool,
    pub event: String,
    pub known_by: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<String>,
}

impl MeasureInfo {
    pub fn is_observed(&self) -> bool {
        self.observed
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
            observed: self.observed,
            event: self.event.into(),
            known_by: self.known_by.iter().map(ToString::to_string).collect(),
            within: self.within.map(Into::into),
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

/// What a meeting is known by.
const MEETING: &[&str] = &[
    context::MIC,
    context::MACHINE,
    context::GROUP,
    context::SERIES,
    context::PLACE,
    context::CALL_APP,
    context::LANGUAGE,
    context::RECOGNISER,
];

/// Every measure there is.
///
/// An app with numbers of its own to keep adds its rows here and writes an
/// [`Observation`](super::Observation) with each record they come from. The
/// trackers, charts, targets, experiments and permissions read the rest from
/// the row.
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
        observed: false,
        event: "day",
        known_by: &[],
        within: None,
        offered: true,
        unprompted: true,
    };
    let spoken = |key, name, unit, stat, range| MeasureInfo {
        observed: true,
        event: "meeting",
        known_by: MEETING,
        ..row(key, name, unit, stat, range, Domain::Meetings, Grain::Event)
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
        MeasureInfo {
            within: Some(context::MIC),
            ..spoken(meetings::LOUDNESS, "Loudness", "dB", Median, (-60.0, 0.0))
        },
        spoken(meetings::LOUDNESS_RANGE, "Loudness range", "dB", Median, (0.0, 60.0)),
        // Kept, since the sound it comes from is not, and not yet set against
        // a voice anybody listened to.
        MeasureInfo {
            offered: false,
            ..spoken(meetings::PITCH_RANGE, "Pitch range", "semitones", Median, (0.0, 36.0))
        },
        spoken(meetings::MINUTES, "Minutes speaking", "min", Sum, (0.0, 1_440.0)),
        spoken(meetings::SHARE, "Share of the talking", "%", Median, (0.0, 100.0)),
        score(eloquence::OVERALL, "Eloquence"),
        score(eloquence::CLARITY, "Clarity"),
        score(eloquence::CONCISION, "Concision"),
        score(eloquence::STRUCTURE, "Structure"),
        score(eloquence::WORDING, "Word choice"),
        row(TIME, "Time spent", "min", Sum, any, Domain::Tasks, Grain::Day),
        row(FINISHED, "Finished in the library", "", Sum, any, Domain::Library, Grain::Day),
        row(SCREEN_TIME, "Screen time", "min", Sum, any, Domain::ScreenTime, Grain::Day),
        row(TASKS_DONE, "Tasks finished", "tasks", Sum, any, Domain::Tasks, Grain::Day),
    ];
    for (measure, name) in [
        (WorkoutMeasure::Sessions, "Workouts"),
        (WorkoutMeasure::Minutes, "Workout minutes"),
        (WorkoutMeasure::Kilometres, "Workout distance"),
    ] {
        let unit = measure.unit();
        all.push(MeasureInfo {
            event: "workout",
            known_by: &[context::ACTIVITY],
            ..row(workout_key(measure), name, unit, Sum, any, Domain::Health, Grain::Event)
        });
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
            observed: false,
            event: "day",
            known_by: &[],
            within: None,
            offered: true,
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
    fn what_a_row_says_of_its_events_holds_together() {
        for info in catalogue() {
            assert!(info.known_by.iter().all(|k| context::ALL.contains(k)), "{}", info.key);
            assert!(info.within.is_none_or(|k| info.known_by.contains(&k)), "{}", info.key);
            assert!(!info.observed || info.grain == Grain::Event, "{}", info.key);
            assert_eq!(info.event == "day", info.grain == Grain::Day, "{}", info.key);
        }
    }

    #[test]
    fn only_scores_are_kept_from_being_brought_up() {
        for info in catalogue() {
            let score = eloquence::ALL.contains(&info.key.as_ref());
            assert_eq!(info.unprompted, !score, "{}", info.key);
        }
    }
}
