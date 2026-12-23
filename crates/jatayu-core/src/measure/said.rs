//! Measured numbers on their way into words: a brief, the dream, a goal's
//! progress. A median is said as one number of so many meetings, and never
//! added up.

use super::{Point, reduce};
use crate::plan::TargetLine;
use crate::tracker::{Aggregate, Tally, Tracker, format_number};

/// A target's line, and for a measured tracker how many points its period has:
/// with none its value is nought and means nothing.
pub(crate) struct CountedTarget {
    pub line: TargetLine,
    pub points: Option<u32>,
}

/// Some points as one number, and how many it is made of; `None` for none.
///
/// `points` are in the order they happened. Where they were not all measured
/// one way, only those measured as the latest was are counted: two ways are
/// never one median. What adds up counts them all. See [`Point::like_for`].
pub(crate) fn one_number(points: &[&Point], stat: Aggregate) -> Option<(f64, u32)> {
    let latest = points.last()?;
    let values: Vec<f64> = match latest.like_for(stat) {
        Some(like) => {
            points.iter().filter(|p| p.like_for(stat) == Some(like)).map(|p| p.value).collect()
        }
        None => vec![latest.value],
    };
    let count = u32::try_from(values.len()).unwrap_or(u32::MAX);
    Some((reduce(&values, stat)?, count))
}

/// A measured tracker's number in words: `142 wpm, 6 meetings`.
pub(crate) fn measured_words(tracker: &Tracker, value: f64, points: u32, tally: Tally) -> String {
    if points == 0 {
        return "nothing measured".into();
    }
    let number = match tally {
        Tally::Days => {
            format!("{} day{}", format_number(value), if value == 1.0 { "" } else { "s" })
        }
        // A median of several is not worth more than one decimal place.
        Tally::Value => tracker.format_value((value * 10.0).round() / 10.0),
    };
    let event = tracker.source.measure().map_or("time", |info| info.event);
    format!("{number}, {points} {event}{}", if points == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tracker::{TrackerKind, TrackerSource};
    use jiff::civil::date;
    use std::collections::BTreeMap;

    fn point(value: f64, method: &str) -> Point {
        Point {
            measure: "meetings.pace".into(),
            tracker_id: None,
            value,
            date: date(2026, 12, 21),
            at: None,
            until: None,
            method: Some(method.into()),
            context: BTreeMap::new(),
            origin: None,
        }
    }

    #[test]
    fn only_what_was_measured_as_the_latest_was_is_one_number() {
        let points = [point(100.0, "old"), point(150.0, "new"), point(170.0, "new")];
        let all: Vec<&Point> = points.iter().collect();
        assert_eq!(one_number(&all, Aggregate::Median), Some((160.0, 2)));
        assert_eq!(one_number(&[], Aggregate::Median), None);
    }

    #[test]
    fn what_adds_up_counts_every_one_of_them() {
        let points = [point(40.0, "old"), point(30.0, "old"), point(20.0, "new")]
            .map(|p| Point { measure: "meetings.minutes".into(), ..p });
        let all: Vec<&Point> = points.iter().collect();
        assert_eq!(one_number(&all, Aggregate::Sum), Some((90.0, 3)));
        assert_eq!(one_number(&all, Aggregate::Median), Some((20.0, 1)));
    }

    #[test]
    fn a_measured_number_is_said_with_its_unit_and_its_meetings() {
        let mut pace = Tracker::new("Pace", TrackerKind::Amount).with_unit("wpm");
        pace.source = TrackerSource::Measure { measure: "meetings.pace".into(), only: Vec::new() };
        assert_eq!(measured_words(&pace, 142.04, 6, Tally::Value), "142 wpm, 6 meetings");
        assert_eq!(measured_words(&pace, 1.0, 1, Tally::Days), "1 day, 1 meeting");
        assert_eq!(measured_words(&pace, 0.0, 0, Tally::Value), "nothing measured");
    }
}
