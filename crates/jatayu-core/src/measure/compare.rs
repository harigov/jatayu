//! One stretch of events set against another, and against how much the same
//! measure moves by itself.
//!
//! Pure functions over points and dates, so the method is pinned by tests. The
//! vault only fetches what they are given.

use std::collections::{BTreeMap, BTreeSet};

use jiff::Span;
use jiff::civil::Date;
use jiff::tz::TimeZone;

use super::point::Like;
use super::{Circumstance, Point, context, find, median};
use crate::plan::{AlikeComparison, DateSpan, EventComparison, EventSample, UsualChange};

/// Events a side needs before anything is said about the change. Fewer and one
/// odd day still moves the median.
pub const MIN_EVENTS: usize = 10;
/// Days a side needs them on: ten meetings after one bad night are one night's
/// evidence.
pub const MIN_EVENT_DAYS: usize = 10;
/// Events an earlier stretch needs for its median to be worth setting against
/// its neighbour's. Half what a side needs, since there are many of these and
/// only how far they moved is used.
pub const MIN_STRETCH_EVENTS: usize = 5;
/// Days an earlier stretch needs them on, so that one busy day is not a
/// stretch.
pub const MIN_STRETCH_DAYS: usize = 3;
/// Moves between neighbouring stretches needed to say what is usual, which takes
/// one stretch more than that in a row: with five, "none of them moved this
/// far" happens by luck about one time in six.
pub const MIN_PAIRS: usize = 6;
/// How far back the usual is read from, before the first day compared. Further
/// back, a person's habits are not the ones they have now.
pub const HISTORY_DAYS: i64 = 730;
/// Events of one kind each side needs for that kind to be compared.
pub const MIN_ALIKE: usize = 3;
/// Kinds shown, the ones with most events first.
pub const MAX_ALIKE: usize = 4;
/// A share of the events that moved this far is worth saying, and so is this
/// much of them not being known.
const SHIFT: f64 = 0.20;
/// What floating point may be out by when two differences are the same one.
const SAME: f64 = 1e-9;

/// What is compared, and what only the caller can say about its points.
pub struct About<'a> {
    /// The measure's key.
    pub measure: &'a str,
    /// The zone a point happened in, for whether it was before noon.
    pub zone: &'a dyn Fn(&Point) -> TimeZone,
    /// What a recurring meeting is called, asked of its newest point.
    pub series: &'a dyn Fn(&Point) -> Option<String>,
}

fn counts<'a>(points: &[&'a Point]) -> BTreeMap<Like<'a>, usize> {
    let mut out = BTreeMap::new();
    for key in points.iter().filter_map(|p| p.like()) {
        *out.entry(key).or_insert(0) += 1;
    }
    out
}

fn commonest<'a>(counts: &BTreeMap<Like<'a>, usize>) -> Option<Like<'a>> {
    counts.iter().max_by_key(|(key, n)| (**n, **key)).map(|(key, _)| *key)
}

/// The one way both sides have most of between them.
fn shared<'a>(
    before: &BTreeMap<Like<'a>, usize>,
    during: &BTreeMap<Like<'a>, usize>,
) -> Option<Like<'a>> {
    before
        .iter()
        .filter_map(|(key, &b)| during.get(key).map(|&d| (*key, b + d, b.min(d))))
        .max_by_key(|&(key, total, smaller)| (total, smaller, key))
        .map(|(key, _, _)| key)
}

fn inside(span: DateSpan, day: Date) -> bool {
    day >= span.from && day <= span.to
}

fn of_like<'a>(points: &[&'a Point], key: Option<Like<'_>>) -> Vec<&'a Point> {
    let Some(key) = key else { return Vec::new() };
    points.iter().copied().filter(|p| p.like() == Some(key)).collect()
}

fn days_of(points: &[&Point]) -> usize {
    points.iter().map(|p| p.date).collect::<BTreeSet<_>>().len()
}

fn median_of(points: &[&Point]) -> Option<f64> {
    median(&points.iter().map(|p| p.value).collect::<Vec<_>>())
}

/// The median of each day that has a point.
fn day_medians(points: &[&Point]) -> Vec<f64> {
    let mut days: BTreeMap<Date, Vec<f64>> = BTreeMap::new();
    for p in points {
        days.entry(p.date).or_default().push(p.value);
    }
    days.values().filter_map(|values| median(values)).collect()
}

/// One number a day for each side of `events`, from the points its medians are
/// made of and no others, so that two ways of measuring never make one day.
pub fn daily(events: &EventComparison) -> (Vec<f64>, Vec<f64>) {
    let before: Vec<&Point> = events.before.points.iter().collect();
    let during: Vec<&Point> = events.during.points.iter().collect();
    let (in_before, in_during) = (counts(&before), counts(&during));
    let both = shared(&in_before, &in_during);
    let before_like = both.or_else(|| commonest(&in_before));
    let during_like = both.or_else(|| commonest(&in_during));
    (day_medians(&of_like(&before, before_like)), day_medians(&of_like(&during, during_like)))
}

/// `history`'s events before and during, and what the difference amounts to.
///
/// `history` is every point of the measure that may be looked at, in any
/// order: the two windows and whatever came before them.
pub fn events(
    about: &About<'_>,
    history: &[Point],
    before: DateSpan,
    during: DateSpan,
) -> EventComparison {
    let mut all: Vec<&Point> = history.iter().filter(|p| p.value.is_finite()).collect();
    all.sort_by_key(|p| (p.date, p.at));
    let side = |span| all.iter().copied().filter(|p| inside(span, p.date)).collect::<Vec<_>>();
    let (before_all, during_all) = (side(before), side(during));

    let (in_before, in_during) = (counts(&before_all), counts(&during_all));
    let both = shared(&in_before, &in_during);
    // With nothing in common each side still has a number of its own.
    let before_used = of_like(&before_all, both.or_else(|| commonest(&in_before)));
    let during_used = of_like(&during_all, both.or_else(|| commonest(&in_during)));
    let before_median = median_of(&before_used);
    let during_median = median_of(&during_used);
    let change = match (both, before_median, during_median) {
        (Some(_), Some(b), Some(d)) => Some(d - b),
        _ => None,
    };

    let usual = change.and_then(|change| {
        let history = of_like(&all, both);
        let length = crate::experiment::days_in(before).min(crate::experiment::days_in(during));
        usual(&history, before.from, i64::from(length), change)
    });
    let alike = if both.is_some() { alike(about, &before_used, &during_used) } else { Vec::new() };

    let noun = find(about.measure).map_or("event", |info| info.event);
    let apart = both.is_none() && !before_all.is_empty() && !during_all.is_empty();
    let too_few = if apart {
        let methods =
            |points: &[&Point]| points.iter().map(|p| p.method.clone()).collect::<BTreeSet<_>>();
        Some(if methods(&before_all).is_disjoint(&methods(&during_all)) {
            "measured two different ways before and during".to_string()
        } else {
            "no one microphone was heard both before and during".to_string()
        })
    } else {
        short_of(&before_used, noun, "before")
            .or_else(|| short_of(&during_used, noun, "during"))
            .or_else(|| {
                usual.is_none().then(|| format!("not enough earlier {noun}s to say what is usual"))
            })
    };

    let sample = |points: &[&Point], used: &[&Point], median| EventSample {
        days: u32::try_from(days_of(used)).unwrap_or(u32::MAX),
        median,
        points: points.iter().map(|&p| p.clone()).collect(),
    };
    EventComparison {
        before: sample(&before_all, &before_used, before_median),
        during: sample(&during_all, &during_used, during_median),
        change,
        usual,
        alike,
        else_changed: else_changed(about, &before_all, &during_all),
        too_few,
    }
}

fn short_of(points: &[&Point], noun: &str, side: &str) -> Option<String> {
    if points.len() < MIN_EVENTS {
        Some(format!("fewer than {MIN_EVENTS} {noun}s {side}"))
    } else if days_of(points) < MIN_EVENT_DAYS {
        Some(format!("{noun}s on fewer than {MIN_EVENT_DAYS} days {side}"))
    } else {
        None
    }
}

/// How far the median moved between neighbouring stretches of `length` days,
/// each set against the one before it, going back from the day before `from`.
///
/// A stretch with another on both sides is in two moves, so the moves are not
/// independent of one another. They are only counted, and their middle taken,
/// and neither assumes that they are; pairing them off instead would ask for
/// twice the past. A stretch with too little in it has no median, and the two
/// beside it are not neighbours, so no move is made across it.
fn usual(history: &[&Point], from: Date, length: i64, change: f64) -> Option<UsualChange> {
    if length <= 0 {
        return None;
    }
    let back = |days: i64| from.checked_sub(Span::new().days(days)).ok();
    // The median of the stretch `n` back from the newest, which is number 0.
    let median_of_stretch = |n: i64| {
        let (first, last) = (back((n + 1) * length)?, back(n * length + 1)?);
        let stretch: Vec<&Point> =
            history.iter().copied().filter(|p| p.date >= first && p.date <= last).collect();
        if stretch.len() < MIN_STRETCH_EVENTS || days_of(&stretch) < MIN_STRETCH_DAYS {
            return None;
        }
        median_of(&stretch)
    };
    let medians: Vec<Option<f64>> = (0..HISTORY_DAYS / length).map(median_of_stretch).collect();
    let moves: Vec<f64> =
        medians.windows(2).filter_map(|pair| Some((pair[0]? - pair[1]?).abs())).collect();
    if moves.len() < MIN_PAIRS {
        return None;
    }
    let as_big = moves.iter().filter(|&&m| m >= change.abs() - SAME).count();
    Some(UsualChange {
        stretches: u32::try_from(moves.len()).unwrap_or(u32::MAX),
        as_big: u32::try_from(as_big).unwrap_or(u32::MAX),
        typical: median(&moves)?,
    })
}

/// The same change among events of one kind, for each kind with enough on both
/// sides.
fn alike(about: &About<'_>, before: &[&Point], during: &[&Point]) -> Vec<AlikeComparison> {
    let mut found: Vec<(&str, &str, Vec<&Point>, Vec<&Point>)> = Vec::new();
    for key in [context::SERIES, context::GROUP, context::ACTIVITY] {
        let mut kinds: BTreeMap<&str, (Vec<&Point>, Vec<&Point>)> = BTreeMap::new();
        for (points, is_during) in [(before, false), (during, true)] {
            for &p in points {
                let Some(Circumstance::Text(value)) = p.context.get(key) else { continue };
                let kind = kinds.entry(value).or_default();
                if is_during { kind.1.push(p) } else { kind.0.push(p) }
            }
        }
        found.extend(
            kinds
                .into_iter()
                .filter(|(_, (b, d))| b.len() >= MIN_ALIKE && d.len() >= MIN_ALIKE)
                .map(|(value, (b, d))| (key, value, b, d)),
        );
    }
    // Stable, so kinds with as many events stay in the order they were found.
    found.sort_by_key(|(_, _, b, d)| std::cmp::Reverse(b.len() + d.len()));
    found
        .into_iter()
        .take(MAX_ALIKE)
        .filter_map(|(key, value, b, d)| {
            let (before, during) = (median_of(&b)?, median_of(&d)?);
            let newest = b.iter().chain(&d).copied().max_by_key(|p| (p.date, p.at))?;
            Some(AlikeComparison {
                kind: kind_name(about, key, value, newest),
                before_events: u32::try_from(b.len()).unwrap_or(u32::MAX),
                during_events: u32::try_from(d.len()).unwrap_or(u32::MAX),
                before,
                during,
                change: during - before,
            })
        })
        .collect()
}

fn kind_name(about: &About<'_>, key: &str, value: &str, newest: &Point) -> String {
    match key {
        context::SERIES => (about.series)(newest)
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| "the same recurring meeting".into()),
        context::GROUP => group_name(value).into(),
        _ => match value {
            "hiit" => "HIIT".into(),
            "other" => "Other workouts".into(),
            _ => {
                let words = value.replace('_', " ");
                let mut letters = words.chars();
                letters
                    .next()
                    .map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
            }
        },
    }
}

fn group_name(value: &str) -> &'static str {
    match value {
        context::GROUP_ONE => "one-to-one meetings",
        context::GROUP_SMALL => "small meetings",
        _ => "large meetings",
    }
}

/// One thing about the events that may have been different, and how it is put.
struct Aspect<'a> {
    /// The value of each event, `None` where it is not known.
    of: &'a dyn Fn(&Point) -> Option<String>,
    /// "on the AirPods", as it follows "More of them were".
    phrase: &'a dyn Fn(&str) -> String,
    /// As it goes before "is not known for 45% of them".
    unknown: &'a str,
}

/// What stands for a condition that changed part way. Not a name anything can
/// have, so it is never taken for one.
const MIXED: &str = "\u{0}mixed";

fn circumstance(p: &Point, key: &str) -> Option<String> {
    match p.context.get(key)? {
        Circumstance::Text(text) => Some(text.clone()),
        Circumstance::Flag(flag) => Some(flag.to_string()),
        Circumstance::Mixed => Some(MIXED.into()),
    }
}

/// A sentence for each thing about the events that was different enough to
/// matter.
fn else_changed(about: &About<'_>, before: &[&Point], during: &[&Point]) -> Vec<String> {
    if before.is_empty() || during.is_empty() {
        return Vec::new();
    }
    let mic = Aspect {
        of: &|p| circumstance(p, context::MIC),
        phrase: &|name| match name {
            MIXED => "on more than one microphone".into(),
            name => format!("on the microphone \u{201c}{name}\u{201d}"),
        },
        unknown: "Which microphone was used",
    };
    let method = Aspect {
        of: &|p| p.method.clone(),
        phrase: &|method| {
            match method {
                crate::meeting::speaking::PACE_VOICED => "measured from the sound",
                crate::meeting::speaking::PACE_LINES => "measured by the length of the lines",
                _ => "measured a different way",
            }
            .into()
        },
        unknown: "How they were measured",
    };
    let group = Aspect {
        of: &|p| circumstance(p, context::GROUP),
        phrase: &|group| match group {
            MIXED => "of changing size".into(),
            context::GROUP_ONE => "one-to-ones".into(),
            other => group_name(other).into(),
        },
        unknown: "How many people were there",
    };
    let place = Aspect {
        of: &|p| circumstance(p, context::PLACE),
        phrase: &|place| match place {
            context::PLACE_ROOM => "in a room".into(),
            context::PLACE_CALL => "on a call".into(),
            _ => "partly in a room and partly on a call".into(),
        },
        unknown: "Whether they were in a room or on a call",
    };
    let time = Aspect {
        of: &|p| {
            let hour = p.at?.to_zoned((about.zone)(p)).hour();
            Some(if hour < 12 { "in the morning" } else { "in the afternoon" }.into())
        },
        phrase: &|half| half.into(),
        unknown: "What time of day they were",
    };
    // A workout has no microphone or company, and saying they are not known
    // would say nothing.
    let info = find(about.measure);
    let known = |key: &str| info.is_some_and(|i| i.known_by.contains(&key));
    [
        (known(context::MIC), &mic),
        (info.is_some_and(|i| i.observed), &method),
        (known(context::GROUP), &group),
        (known(context::PLACE), &place),
        (true, &time),
    ]
    .into_iter()
    .filter(|(applies, _)| *applies)
    .filter_map(|(_, aspect)| sentence(aspect, before, during))
    .collect()
}

fn sentence(aspect: &Aspect<'_>, before: &[&Point], during: &[&Point]) -> Option<String> {
    let shares = |points: &[&Point]| {
        let mut held: BTreeMap<Option<String>, f64> = BTreeMap::new();
        for &p in points {
            *held.entry((aspect.of)(p)).or_default() += 1.0 / points.len() as f64;
        }
        held
    };
    let (was, is) = (shares(before), shares(during));
    let percent = |share: f64| (share * 100.0).round();
    let unknown = was.get(&None).copied().unwrap_or(0.0).max(is.get(&None).copied().unwrap_or(0.0));
    // What is not known comes first: a share that fell only because nobody
    // knows any more has not told us anything.
    if unknown >= SHIFT - SAME {
        return Some(format!("{} is not known for {}% of them.", aspect.unknown, percent(unknown)));
    }
    let values: BTreeSet<&String> = was.keys().chain(is.keys()).flatten().collect();
    let moves = values.into_iter().map(|value| {
        let key = Some(value.clone());
        let (b, d) = (was.get(&key).copied(), is.get(&key).copied());
        (value, b.unwrap_or(0.0), d.unwrap_or(0.0))
    });
    // The biggest move, told as a rise where a fall was as big.
    let (value, b, d) = moves.max_by(|x, y| {
        let size = |m: &(&String, f64, f64)| ((m.2 - m.1).abs() / SAME).round();
        size(x).total_cmp(&size(y)).then_with(|| (x.2 - x.1).total_cmp(&(y.2 - y.1)))
    })?;
    if (d - b).abs() < SHIFT - SAME {
        return None;
    }
    Some(format!(
        "{} of them were {}: {}%, from {}%.",
        if d > b { "More" } else { "Fewer" },
        (aspect.phrase)(value),
        percent(d),
        percent(b)
    ))
}

#[cfg(test)]
mod tests {
    use super::super::meetings;
    use super::*;
    use jiff::civil::date;

    const PACE: &str = meetings::PACE;

    fn point(day: Date, value: f64) -> Point {
        Point {
            measure: PACE.into(),
            tracker_id: None,
            value,
            date: day,
            at: Some(day.at(9, 0, 0, 0).to_zoned(TimeZone::UTC).unwrap().timestamp()),
            until: None,
            method: Some("voiced.1".into()),
            context: BTreeMap::new(),
            origin: None,
        }
    }

    fn with(mut p: Point, key: &str, value: &str) -> Point {
        p.context.insert(key.into(), value.into());
        p
    }

    fn method(mut p: Point, method: &str) -> Point {
        p.method = Some(method.into());
        p
    }

    fn on(first: Date, offset: i64) -> Date {
        first.checked_add(Span::new().days(offset)).unwrap()
    }

    /// One point a day for `days` days from `first`.
    fn run(first: Date, days: i64, value: f64) -> Vec<Point> {
        (0..days).map(|i| point(on(first, i), value)).collect()
    }

    fn span(from: Date, to: Date) -> DateSpan {
        DateSpan { from, to }
    }

    fn compare(measure: &str, points: &[Point], b: DateSpan, d: DateSpan) -> EventComparison {
        let about = About { measure, zone: &|_| TimeZone::UTC, series: &|_| None };
        let of_it = |p: &Point| Point { measure: measure.into(), ..p.clone() };
        events(&about, &points.iter().map(of_it).collect::<Vec<_>>(), b, d)
    }

    const BEFORE: DateSpan =
        DateSpan { from: Date::constant(2026, 6, 1), to: Date::constant(2026, 6, 10) };
    const DURING: DateSpan =
        DateSpan { from: Date::constant(2026, 6, 11), to: Date::constant(2026, 6, 20) };

    #[test]
    fn every_event_is_a_point_and_the_median_is_of_events_not_days() {
        let day = date(2026, 6, 2);
        let points = [
            point(day, 100.0),
            point(day, 110.0),
            point(day, 120.0),
            point(date(2026, 6, 3), 200.0),
            // Out of order, and outside both windows.
            point(date(2026, 6, 12), 150.0),
            point(date(2026, 6, 11), 130.0),
            point(date(2026, 6, 25), 999.0),
        ];
        let out = compare(PACE, &points, BEFORE, DURING);
        assert_eq!((out.before.days, out.before.points.len()), (2, 4));
        assert_eq!(out.before.median, Some(115.0), "halfway between 110 and 120");
        assert_eq!(out.during.median, Some(140.0));
        assert_eq!(out.change, Some(25.0));
        assert_eq!(out.during.points[0].value, 130.0);
        assert_eq!(out.too_few.as_deref(), Some("fewer than 10 meetings before"));
    }

    #[test]
    fn nothing_on_a_side_gives_no_change() {
        let points = run(BEFORE.from, 10, 100.0);
        let out = compare(PACE, &points, BEFORE, DURING);
        assert_eq!(out.during, EventSample::default());
        assert_eq!((out.change, out.usual), (None, None));
        assert!(out.else_changed.is_empty() && out.alike.is_empty());
        assert_eq!(out.too_few.as_deref(), Some("fewer than 10 meetings during"));
        let none = compare(PACE, &[], BEFORE, span(DURING.from, BEFORE.to));
        assert_eq!(none.too_few.as_deref(), Some("fewer than 10 meetings before"));
    }

    #[test]
    fn ten_meetings_on_nine_days_are_not_ten_days() {
        let mut points = run(BEFORE.from, 9, 100.0);
        points.push(point(BEFORE.from, 100.0));
        points.extend(run(DURING.from, 10, 100.0));
        let out = compare(PACE, &points, BEFORE, DURING);
        assert_eq!(out.too_few.as_deref(), Some("meetings on fewer than 10 days before"));
    }

    /// Stretches of ten days going back from the start of before, newest
    /// first, each holding five days at its value.
    fn history(values: &[f64]) -> Vec<Point> {
        values
            .iter()
            .enumerate()
            .flat_map(|(i, &value)| run(on(BEFORE.from, -10 * (i as i64 + 1)), 5, value))
            .collect()
    }

    fn windows(change: f64) -> Vec<Point> {
        let mut points = run(BEFORE.from, 10, 100.0);
        points.extend(run(DURING.from, 10, 100.0 + change));
        points
    }

    #[test]
    fn a_change_is_set_against_neighbouring_stretches_earlier_on() {
        // Seven stretches, newest first, each moved 1, 2, 3, 4, 5 and 6 from
        // the one before.
        let mut points = history(&[100.0, 101.0, 99.0, 102.0, 98.0, 103.0, 97.0]);
        points.extend(windows(-4.0));
        let out = compare(PACE, &points, BEFORE, DURING);
        let usual = out.usual.unwrap();
        assert_eq!((usual.stretches, usual.as_big), (6, 3), "4, 5 and 6, either way");
        assert_eq!(usual.typical, 3.5);
        assert_eq!(out.too_few, None);
    }

    #[test]
    fn six_stretches_in_a_row_are_five_moves_and_too_few() {
        let mut points = history(&[100.0; 6]);
        points.extend(windows(2.0));
        let out = compare(PACE, &points, BEFORE, DURING);
        assert_eq!(out.usual, None);
        assert_eq!(out.change, Some(2.0), "the numbers are still given");
        assert_eq!(
            out.too_few.as_deref(),
            Some("not enough earlier meetings to say what is usual")
        );
    }

    #[test]
    fn a_gap_breaks_the_chain_rather_than_joining_what_is_either_side_of_it() {
        // Eight stretches make seven moves. Without the fourth there are
        // five, and would be six were the third set against the fifth.
        let mut points = history(&[100.0; 8]);
        points.retain(|p| p.date < on(BEFORE.from, -40) || p.date >= on(BEFORE.from, -30));
        points.extend(windows(2.0));
        assert_eq!(compare(PACE, &points, BEFORE, DURING).usual, None);
        // With one more at the far end there are six again.
        points.extend(run(on(BEFORE.from, -90), 5, 100.0));
        assert_eq!(compare(PACE, &points, BEFORE, DURING).usual.unwrap().stretches, 6);
    }

    #[test]
    fn a_stretch_of_one_busy_day_or_four_events_does_not_count() {
        // Nine stretches make eight moves. The newest costs one of them and the
        // fourth two, and it takes both to leave five.
        let mut points = history(&[100.0; 9]);
        // The newest stretch becomes one day with five events.
        points.retain(|p| p.date < on(BEFORE.from, -10) || p.date >= BEFORE.from);
        for _ in 0..5 {
            points.push(point(on(BEFORE.from, -3), 100.0));
        }
        // The fourth loses an event.
        let gone = on(BEFORE.from, -40);
        points.retain(|p| p.date != gone);
        points.extend(windows(0.0));
        let out = compare(PACE, &points, BEFORE, DURING);
        assert_eq!(out.usual, None);
    }

    #[test]
    fn when_nothing_ever_moves_no_change_is_usual() {
        let mut points = history(&[100.0; 7]);
        points.extend(windows(0.0));
        let out = compare(PACE, &points, BEFORE, DURING);
        let usual = out.usual.unwrap();
        assert_eq!((usual.stretches, usual.as_big, usual.typical), (6, 6, 0.0));
        points.retain(|p| p.date < DURING.from);
        points.extend(run(DURING.from, 10, 101.0));
        let out = compare(PACE, &points, BEFORE, DURING);
        assert_eq!(out.usual.unwrap().as_big, 0);
    }

    #[test]
    fn stretches_are_as_long_as_the_shorter_window_and_two_years_back_at_most() {
        // During has run five days, so stretches are five days long.
        let during = span(DURING.from, on(DURING.from, 4));
        let mut points: Vec<Point> = run(on(BEFORE.from, -800), 800, 100.0);
        points.extend(windows(0.0));
        let out = compare(PACE, &points, BEFORE, during);
        assert_eq!(out.usual.unwrap().stretches, 145, "146 stretches in 730 days");
    }

    #[test]
    fn only_the_method_both_sides_share_is_compared() {
        let mut points = run(BEFORE.from, 10, 100.0);
        points.extend((0..4).map(|i| method(point(on(BEFORE.from, i), 500.0), "lines.1")));
        points.extend(run(DURING.from, 10, 120.0));
        let out = compare(PACE, &points, BEFORE, DURING);
        assert_eq!(out.before.median, Some(100.0));
        assert_eq!(out.before.points.len(), 14, "every meeting is still a point");
        assert_eq!(out.change, Some(20.0));

        let apart: Vec<Point> = run(BEFORE.from, 10, 100.0)
            .into_iter()
            .map(|p| method(p, "lines.1"))
            .chain(run(DURING.from, 10, 120.0))
            .collect();
        let out = compare(PACE, &apart, BEFORE, DURING);
        assert_eq!((out.before.median, out.during.median), (Some(100.0), Some(120.0)));
        assert_eq!(out.change, None);
        assert_eq!(out.too_few.as_deref(), Some("measured two different ways before and during"));
    }

    #[test]
    fn a_loudness_is_compared_within_one_microphone() {
        let heard = |first, value, mic: &str| {
            run(first, 10, value)
                .into_iter()
                .map(|p| with(p, context::MIC, mic))
                .collect::<Vec<_>>()
        };
        let mut points = heard(BEFORE.from, -30.0, "headset");
        points.extend(heard(BEFORE.from, -10.0, "laptop"));
        points.extend(heard(DURING.from, -27.0, "headset"));
        // Unknown and changed microphones are compared with nothing.
        points.extend(run(DURING.from, 10, -5.0));
        points.extend(run(DURING.from, 10, -5.0).into_iter().map(|mut p| {
            p.context.insert(context::MIC.into(), Circumstance::Mixed);
            p
        }));
        let out = compare(meetings::LOUDNESS, &points, BEFORE, DURING);
        assert_eq!((out.before.median, out.during.median), (Some(-30.0), Some(-27.0)));
        assert_eq!(out.change, Some(3.0));
        // A pace is the same pace on any microphone.
        assert_eq!(compare(PACE, &points, BEFORE, DURING).before.median, Some(-20.0));

        let mut points = heard(BEFORE.from, -30.0, "headset");
        points.extend(heard(DURING.from, -27.0, "laptop"));
        let out = compare(meetings::LOUDNESS, &points, BEFORE, DURING);
        assert_eq!(out.change, None);
        assert_eq!(
            out.too_few.as_deref(),
            Some("no one microphone was heard both before and during")
        );
    }

    #[test]
    fn a_day_is_made_only_of_what_is_compared() {
        let mut points = run(BEFORE.from, 2, 100.0);
        points.push(method(point(BEFORE.from, 900.0), "lines.1"));
        points.push(point(BEFORE.from, 110.0));
        points.extend(run(DURING.from, 1, 120.0));
        let out = compare(PACE, &points, BEFORE, DURING);
        assert_eq!(daily(&out), (vec![105.0, 100.0], vec![120.0]));
    }

    #[test]
    fn like_is_set_beside_like_most_events_first() {
        let mut points = Vec::new();
        for (first, lift) in [(BEFORE.from, 0.0), (DURING.from, 10.0)] {
            for (i, p) in run(first, 9, 100.0 + lift).into_iter().enumerate() {
                let group = if i < 5 { context::GROUP_ONE } else { context::GROUP_LARGE };
                let p = with(p, context::GROUP, group);
                points.push(if i < 3 { with(p, context::SERIES, "weekly") } else { p });
            }
        }
        // Two before are not enough to compare.
        points
            .extend(run(BEFORE.from, 2, 1.0).into_iter().map(|p| with(p, context::SERIES, "rare")));
        points
            .extend(run(DURING.from, 5, 1.0).into_iter().map(|p| with(p, context::SERIES, "rare")));
        let out = compare(PACE, &points, BEFORE, DURING);
        let kinds: Vec<_> = out
            .alike
            .iter()
            .map(|a| (a.kind.as_str(), a.before_events, a.during_events, a.change))
            .collect();
        assert_eq!(
            kinds,
            [
                ("one-to-one meetings", 5, 5, 10.0),
                ("large meetings", 4, 4, 10.0),
                ("the same recurring meeting", 3, 3, 10.0),
            ]
        );

        let about = About {
            measure: PACE,
            zone: &|_| TimeZone::UTC,
            series: &|p| Some(format!("Design sync {}", p.date)),
        };
        let out = events(&about, &points, BEFORE, DURING);
        assert_eq!(out.alike[2].kind, "Design sync 2026-06-13", "named by its newest");
    }

    #[test]
    fn at_most_four_kinds_and_a_workout_is_named_by_its_activity() {
        let mut points = Vec::new();
        for first in [BEFORE.from, DURING.from] {
            for (n, activity) in
                [(7, "strength_training"), (6, "hiit"), (5, "running"), (4, "yoga"), (3, "golf")]
            {
                points.extend(
                    run(first, n, 30.0).into_iter().map(|p| with(p, context::ACTIVITY, activity)),
                );
            }
        }
        let out = compare("workouts.minutes", &points, BEFORE, DURING);
        let kinds: Vec<_> = out.alike.iter().map(|a| a.kind.as_str()).collect();
        assert_eq!(kinds, ["Strength training", "HIIT", "Running", "Yoga"]);
        assert_eq!(
            out.too_few.as_deref(),
            Some("workouts on fewer than 10 days before"),
            "25 of them, on seven days"
        );
    }

    fn sized(first: Date, ones: usize, small: usize, unknown: usize) -> Vec<Point> {
        let mut points = run(first, (ones + small + unknown) as i64, 100.0);
        for (i, p) in points.iter_mut().enumerate() {
            p.context.insert(context::MIC.into(), "headset".into());
            p.context.insert(context::PLACE.into(), "call".into());
            if i < ones + small {
                let group = if i < ones { context::GROUP_ONE } else { context::GROUP_SMALL };
                p.context.insert(context::GROUP.into(), group.into());
            }
        }
        points
    }

    #[test]
    fn what_else_changed_is_said_in_sentences() {
        let mut points = sized(BEFORE.from, 2, 8, 0);
        points.extend(sized(DURING.from, 6, 4, 0));
        let out = compare(PACE, &points, BEFORE, DURING);
        assert_eq!(out.else_changed, ["More of them were one-to-ones: 60%, from 20%."]);

        // A move of less than twenty points is not worth a sentence.
        let mut points = sized(BEFORE.from, 5, 5, 0);
        points.extend(sized(DURING.from, 6, 4, 0));
        assert!(compare(PACE, &points, BEFORE, DURING).else_changed.is_empty());

        let mut points = sized(BEFORE.from, 10, 0, 0);
        points.extend(sized(DURING.from, 8, 0, 2));
        let out = compare(PACE, &points, BEFORE, DURING);
        assert_eq!(out.else_changed, ["How many people were there is not known for 20% of them."]);
    }

    #[test]
    fn morning_is_by_the_points_own_zone() {
        let mut points = run(BEFORE.from, 10, 30.0);
        points.extend(run(DURING.from, 10, 30.0));
        // 09:00 UTC is the morning in UTC and the afternoon in Tokyo.
        let tokyo = TimeZone::get("Asia/Tokyo").unwrap();
        let zone = |p: &Point| {
            if p.date >= DURING.from { tokyo.clone() } else { TimeZone::UTC }
        };
        let about = About { measure: "workouts.minutes", zone: &zone, series: &|_| None };
        let out = events(&about, &points, BEFORE, DURING);
        assert_eq!(out.else_changed, ["More of them were in the afternoon: 100%, from 0%."]);
    }
}
