//! How a number is read: a point, and what several points come to.

use std::collections::BTreeMap;

use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use super::{Circumstance, Only, Origin, find};
use crate::id::TrackerId;
use crate::tracker::{Aggregate, Period};

/// One number, when it was, and what it came from. Never stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    /// The measure's key; empty for a tracker filled in by hand, which is its
    /// own measure.
    pub measure: String,
    /// The tracker it was asked for through, if it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracker_id: Option<TrackerId>,
    pub value: f64,
    pub date: Date,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<Timestamp>,
    /// Points with different methods are never put into one number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub context: BTreeMap<String, Circumstance>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
}

/// What two points share when their values may be put into one number: how they
/// were measured, and the circumstance their measure only means something
/// within, where it has one.
pub(crate) type Like<'a> = (Option<&'a str>, Option<&'a str>);

impl Point {
    /// `None` for a point that is like no other: one of a measure kept within
    /// a circumstance that is not known, or that changed part way. Two
    /// unknown microphones are not the same one.
    pub(crate) fn like(&self) -> Option<Like<'_>> {
        let within = match find(&self.measure).and_then(|info| info.within) {
            None => None,
            Some(key) => match self.context.get(key) {
                Some(Circumstance::Text(name)) => Some(name.as_str()),
                _ => return None,
            },
        };
        Some((self.method.as_deref(), within))
    }

    /// [`Point::like`], for points about to be made one number by `stat`. An
    /// amount adds up every event, however each was measured: leaving some out
    /// would only make it short. One kept within a circumstance is still held
    /// to it.
    pub(crate) fn like_for(&self, stat: Aggregate) -> Option<Like<'_>> {
        let within = find(&self.measure).and_then(|info| info.within);
        if stat == Aggregate::Sum && within.is_none() {
            return Some((None, None));
        }
        self.like()
    }
}

/// A measure to read without a tracker for it, and what must have been true.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Follow {
    pub measure: String,
    #[serde(default)]
    pub only: Vec<Only>,
}

/// What to read: some trackers, some measures, or both. Days are inclusive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PointQuery {
    pub from: Date,
    pub to: Date,
    #[serde(default)]
    pub trackers: Vec<TrackerId>,
    #[serde(default)]
    pub measures: Vec<Follow>,
}

impl PointQuery {
    pub fn of_tracker(id: TrackerId, from: Date, to: Date) -> Self {
        Self { from, to, trackers: vec![id], measures: Vec::new() }
    }

    pub fn of_measure(key: &str, from: Date, to: Date) -> Self {
        let follow = Follow { measure: key.into(), only: Vec::new() };
        Self { from, to, trackers: Vec::new(), measures: vec![follow] }
    }
}

/// The span one number of a summary covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Bucket {
    Day,
    /// From Monday.
    Week,
    Month,
    Quarter,
    Year,
}

impl Bucket {
    pub fn start_of(self, day: Date) -> Date {
        match self {
            Bucket::Day => day,
            Bucket::Week => Period::Week.start_of(day),
            Bucket::Month => Period::Month.start_of(day),
            Bucket::Quarter => Period::Quarter.start_of(day),
            Bucket::Year => Period::Year.start_of(day),
        }
    }
}

/// What a day's, a week's or a month's points come to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub measure: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracker_id: Option<TrackerId>,
    /// The span's first day.
    pub from: Date,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    /// The one circumstance its points share, for a measure kept within one:
    /// the microphone of a loudness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<String>,
    pub value: f64,
    /// How many points it is made of.
    pub count: u32,
}

/// `points` as one number a `bucket`, in order of day: per measure, per
/// tracker, and per way of measuring -- a median never spans two, so a day
/// that has both has two. A point like no other ([`Point::like`]) is in none:
/// it can be drawn, and not counted. What adds up is one number however it was
/// measured, and names no method.
///
/// `stat` answers how each measure's values become one.
pub fn summary(
    points: &[Point],
    stat: impl Fn(&Point) -> Aggregate,
    bucket: Bucket,
) -> Vec<Summary> {
    type Key<'a> = (Date, &'a str, Option<TrackerId>, Like<'a>);
    let mut held: BTreeMap<Key<'_>, Vec<&Point>> = BTreeMap::new();
    for p in points {
        let Some(like) = p.like_for(stat(p)) else { continue };
        let key = (bucket.start_of(p.date), p.measure.as_str(), p.tracker_id, like);
        held.entry(key).or_default().push(p);
    }
    held.into_iter()
        .filter_map(|((from, measure, tracker_id, (method, within)), mut points)| {
            points.sort_by_key(|p| (p.date, p.at));
            let values: Vec<f64> = points.iter().map(|p| p.value).collect();
            Some(Summary {
                measure: measure.into(),
                tracker_id,
                from,
                method: method.map(Into::into),
                within: within.map(Into::into),
                value: reduce(&values, stat(points[0]))?,
                count: u32::try_from(values.len()).unwrap_or(u32::MAX),
            })
        })
        .collect()
}

/// Several values as one; `None` for none at all. `values` are in the order
/// they happened, which only [`Aggregate::Last`] looks at.
pub fn reduce(values: &[f64], stat: Aggregate) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    Some(match stat {
        Aggregate::Count => values.len() as f64,
        Aggregate::Sum => values.iter().sum(),
        Aggregate::Mean => values.iter().sum::<f64>() / values.len() as f64,
        Aggregate::Median => median(values)?,
        Aggregate::Min => values.iter().copied().fold(f64::INFINITY, f64::min),
        Aggregate::Max => values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        Aggregate::Last => *values.last()?,
    })
}

/// The middle value, or halfway between the middle two.
pub fn median(values: &[f64]) -> Option<f64> {
    quantile(values, 0.5)
}

/// The value `q` (0 to 1) of the way up `values`, between the two nearest;
/// `None` for none at all.
pub fn quantile(values: &[f64], q: f64) -> Option<f64> {
    let mut sorted: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    sorted.sort_by(f64::total_cmp);
    let last = sorted.len().checked_sub(1)?;
    let at = q.clamp(0.0, 1.0) * last as f64;
    let (low, high) = (sorted[at.floor() as usize], sorted[at.ceil() as usize]);
    Some(low + (high - low) * at.fract())
}

#[cfg(test)]
mod tests {
    use super::super::{context, meetings};
    use super::*;
    use jiff::civil::date;

    fn point(day: Date, value: f64, method: &str) -> Point {
        Point {
            measure: "meetings.pace".into(),
            tracker_id: None,
            value,
            date: day,
            at: None,
            until: None,
            method: Some(method.into()),
            context: BTreeMap::new(),
            origin: None,
        }
    }

    #[test]
    fn a_day_is_the_median_of_its_meetings_and_a_week_of_its_meetings_too() {
        let (mon, tue) = (date(2026, 12, 21), date(2026, 12, 22));
        let points = [
            point(mon, 100.0, "a"),
            point(mon, 200.0, "a"),
            point(mon, 120.0, "a"),
            point(tue, 160.0, "a"),
        ];
        let days = summary(&points, |_| Aggregate::Median, Bucket::Day);
        assert_eq!(
            days.iter().map(|d| (d.from, d.value, d.count)).collect::<Vec<_>>(),
            [(mon, 120.0, 3), (tue, 160.0, 1)]
        );
        // Of four meetings, not of two days' medians (which would be 140 too
        // here only by luck of the numbers): 120 and 160 are the middle two.
        let week = summary(&points, |_| Aggregate::Median, Bucket::Week);
        assert_eq!((week.len(), week[0].from, week[0].value, week[0].count), (1, mon, 140.0, 4));
    }

    #[test]
    fn two_ways_of_measuring_are_never_one_number() {
        let day = date(2026, 12, 21);
        let points = [point(day, 100.0, "lines.1"), point(day, 180.0, "voiced.1")];
        let days = summary(&points, |_| Aggregate::Median, Bucket::Day);
        assert_eq!(days.iter().map(|d| d.value).collect::<Vec<_>>(), [100.0, 180.0]);
    }

    #[test]
    fn two_microphones_are_never_one_loudness_and_an_unknown_one_is_in_none() {
        let day = date(2026, 12, 21);
        let loud = |value: f64, mic: Option<&str>| {
            let mut p = Point { measure: meetings::LOUDNESS.into(), ..point(day, value, "a") };
            p.context.extend(mic.map(|m| (context::MIC.to_string(), Circumstance::from(m))));
            p
        };
        let points = [
            loud(-20.0, Some("Desk")),
            loud(-22.0, Some("Desk")),
            loud(-30.0, Some("Headset")),
            loud(-40.0, None),
            loud(-41.0, None),
        ];
        let days = summary(&points, |_| Aggregate::Median, Bucket::Day);
        assert_eq!(
            days.iter().map(|d| (d.within.as_deref(), d.value, d.count)).collect::<Vec<_>>(),
            [(Some("Desk"), -21.0, 2), (Some("Headset"), -30.0, 1)]
        );
        // The same of a pace says nothing about the pace.
        let paces = points.map(|p| Point { measure: meetings::PACE.into(), ..p });
        assert_eq!(summary(&paces, |_| Aggregate::Median, Bucket::Day).len(), 1);
    }

    #[test]
    fn minutes_add_up_however_each_meeting_was_timed() {
        let day = date(2026, 12, 21);
        let minutes = [(40.0, "lines.1"), (30.0, "lines.1"), (20.0, "voiced.1")]
            .map(|(v, m)| Point { measure: meetings::MINUTES.into(), ..point(day, v, m) });
        let days = summary(&minutes, |_| Aggregate::Sum, Bucket::Day);
        assert_eq!(days.len(), 1);
        assert_eq!((days[0].value, days[0].count, days[0].method.as_deref()), (90.0, 3, None));
        // A median of the same meetings still never spans the two.
        assert_eq!(summary(&minutes, |_| Aggregate::Median, Bucket::Day).len(), 2);
    }

    #[test]
    fn values_become_one_as_their_measure_says() {
        let values = [3.0, 9.0, 4.0, 4.0];
        let of = |stat| reduce(&values, stat).unwrap();
        assert_eq!(of(Aggregate::Sum), 20.0);
        assert_eq!(of(Aggregate::Count), 4.0);
        assert_eq!(of(Aggregate::Mean), 5.0);
        assert_eq!(of(Aggregate::Median), 4.0);
        assert_eq!((of(Aggregate::Min), of(Aggregate::Max), of(Aggregate::Last)), (3.0, 9.0, 4.0));
        assert_eq!(reduce(&[], Aggregate::Sum), None);
        assert_eq!(quantile(&[1.0, 2.0, 3.0, 4.0, 5.0], 0.25), Some(2.0));
    }
}
