//! The door every measured number is read through, and the observations some
//! of them are kept in. See [`crate::measure`].

use std::collections::{BTreeMap, BTreeSet, HashMap};

use jiff::civil::Date;

use super::Vault;
use super::session::Domain;
use crate::agent::tools::Domain as PrivacyDomain;
use crate::error::Result;
use crate::id::TrackerId;
use crate::measure::{
    self, Access, Bucket, Follow, MeasureInfo, Observation, ObservationQuery, Point, PointQuery,
    Summary, one_number,
};
use crate::plan::MeasuredTarget;
use crate::record::RecordKind;
use crate::store::observations::ObservationStore;
use crate::store::purpose::GoalQuery;
use crate::store::trackers::ReadingQuery;
use crate::tracker::{
    Aggregate, Period, Tally, Target, TargetProgress, Tracker, TrackerKind, TrackerSource,
    WorkoutMeasure,
};

/// The points of one tracker or followed measure, and how they become one.
struct Series {
    stat: Aggregate,
    points: Vec<Point>,
}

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

    /// Keep an observation that has no record here to be written with: an
    /// import. One made from a record is written by the store along with it.
    #[doc(hidden)]
    pub fn put_observation(&self, observation: &Observation) -> Result<()> {
        self.writable()?;
        self.with_observations(|o| o.put_observation(observation))?;
        self.wrote(RecordKind::Observation, observation.origin.key());
        Ok(())
    }

    /// Every number `query` asks for that `access` allows, in order of day and
    /// time: a point an event where that is known, and a point a day where
    /// not.
    ///
    /// A tracker or a measure they may not read is left out, as one that is
    /// not there would be.
    pub fn measured(&self, access: &Access, query: &PointQuery) -> Result<Vec<Point>> {
        let mut all: Vec<Point> =
            self.series(access, query)?.into_iter().flat_map(|s| s.points).collect();
        all.sort_by_key(|p| (p.date, p.at));
        Ok(all)
    }

    /// [`Vault::measured`], as one number a `bucket`: each tracker's and each
    /// measure's own way of adding up. Worked out when asked, never kept.
    pub fn measure_summary(
        &self,
        access: &Access,
        query: &PointQuery,
        bucket: Bucket,
    ) -> Result<Vec<Summary>> {
        // One series at a time: the same measure followed twice, narrowed two
        // ways, must not be summed up together.
        let mut out: Vec<Summary> = self
            .series(access, query)?
            .into_iter()
            .flat_map(|s| measure::summary(&s.points, |_| s.stat, bucket))
            .collect();
        out.sort_by_cached_key(|s| {
            (s.from, s.measure.clone(), s.tracker_id, s.method.clone(), s.within.clone())
        });
        Ok(out)
    }

    /// Every goal's targets on measured trackers, whatever the goal's status,
    /// for the period each is in: the median, the sum or whatever the measure's
    /// own is, over the period's points and not over its days.
    ///
    /// None for a caller who may not read goals: a target says one is there,
    /// and what it aims at.
    pub fn measured_targets(&self, access: &Access, today: Date) -> Result<Vec<MeasuredTarget>> {
        if !self.supports_purpose()
            || !self.supports_trackers()
            || !access.reads(PrivacyDomain::Purpose)
        {
            return Ok(Vec::new());
        }
        let goals = self.goals(&GoalQuery::default())?;
        Ok(self
            .target_lines(access, &goals, today)?
            .into_iter()
            .filter_map(|counted| {
                Some(MeasuredTarget {
                    goal_id: counted.line.goal_id,
                    tracker_id: counted.line.tracker.id,
                    target: counted.line.target,
                    points: counted.points?,
                    progress: counted.line.progress,
                })
            })
            .collect())
    }

    /// The observations themselves, for what reads all of an event at once: an
    /// export, a comparison of like with like. A value `access` may not read
    /// is taken out, and an event left with none is left out.
    pub fn observations(
        &self,
        access: &Access,
        query: &ObservationQuery,
    ) -> Result<Vec<Observation>> {
        let mut all = self.with_observations(|o| o.list_observations(query))?;
        // A key this build does not know is a later version's, and could be
        // about anything.
        let unknown = access.source(&TrackerSource::Unknown(serde_json::Value::Null));
        for observation in &mut all {
            observation
                .values
                .retain(|key, _| measure::find(key).map_or(unknown, |info| access.measure(info)));
        }
        all.retain(|o| !o.values.is_empty());
        Ok(all)
    }

    fn series(&self, access: &Access, query: &PointQuery) -> Result<Vec<Series>> {
        if query.from > query.to {
            return Ok(Vec::new());
        }
        let mut asked: Vec<Tracker> = Vec::new();
        if !query.trackers.is_empty() && self.supports_trackers() {
            let mut mine: HashMap<TrackerId, Tracker> =
                self.trackers(access)?.into_iter().map(|t| (t.id, t)).collect();
            asked.extend(query.trackers.iter().filter_map(|id| mine.remove(id)));
        }
        let through = asked.len();
        // A measure followed without a tracker is read as one made up for it
        // would be.
        let mut follows: Vec<&Follow> = Vec::new();
        let mut stats: Vec<Aggregate> = asked.iter().map(Tracker::aggregate).collect();
        for follow in &query.measures {
            if follows.contains(&follow) {
                continue;
            }
            let Some(info) = measure::find(&follow.measure).filter(|i| access.measure(i)) else {
                continue;
            };
            let Some(source) = source_of(info, follow) else { continue };
            let mut tracker = Tracker::new(info.name, TrackerKind::Amount);
            tracker.source = source;
            asked.push(tracker);
            stats.push(info.stat);
            follows.push(follow);
        }

        let points = self.points_of(access, &asked, query.from, query.to)?;
        Ok(points
            .into_iter()
            .zip(stats)
            .enumerate()
            .map(|(i, (mut points, stat))| {
                if let Some(follow) = i.checked_sub(through).map(|i| follows[i]) {
                    // What a point does not say was true of it was not.
                    points.retain(|p| {
                        follow.only.iter().all(|o| p.context.get(&o.key) == Some(&o.is))
                    });
                    points.iter_mut().for_each(|p| p.tracker_id = None);
                }
                Series { stat, points }
            })
            .collect())
    }

    /// The points of each of `trackers`, which `access` has already let
    /// through: one list a tracker, in the same order, each in order of day
    /// and time. However many there are, the observations are read once.
    fn points_of(
        &self,
        access: &Access,
        trackers: &[Tracker],
        from: Date,
        to: Date,
    ) -> Result<Vec<Vec<Point>>> {
        let mut out: Vec<Vec<Point>> = trackers.iter().map(|_| Vec::new()).collect();
        let of = |want: fn(&TrackerSource) -> bool| -> (Vec<usize>, Vec<&Tracker>) {
            trackers.iter().enumerate().filter(|(_, t)| want(&t.source)).unzip()
        };

        let (at, by_hand) = of(TrackerSource::is_manual);
        if !by_hand.is_empty() && self.supports_trackers() {
            let readings = self.with_trackers(|t| {
                t.list_readings(&ReadingQuery {
                    tracker_ids: by_hand.iter().map(|t| t.id).collect(),
                    ..ReadingQuery::between(from, to)
                })
            })?;
            for (i, tracker) in at.into_iter().zip(by_hand) {
                out[i] = readings
                    .iter()
                    .filter(|r| r.tracker_id == tracker.id && r.value.is_finite())
                    .map(|r| Point { at: r.at, ..day_point(tracker, r.local_date, r.value) })
                    .collect();
            }
        }

        let (at, observed) = of(TrackerSource::is_measured);
        for (i, points) in at.into_iter().zip(self.observed_points(&observed, from, to)?) {
            out[i] = points;
        }

        let (at, workouts) = of(|s| matches!(s, TrackerSource::Workouts { .. }));
        if !workouts.is_empty() && self.supports_health() {
            for (i, points) in at.into_iter().zip(self.workout_points(&workouts, from, to)?) {
                out[i] = points;
            }
        }

        // What is left is worked out a day at a time.
        let daily: Vec<(usize, Tracker)> = trackers
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                !matches!(
                    t.source,
                    TrackerSource::Manual
                        | TrackerSource::Measure { .. }
                        | TrackerSource::Workouts { .. }
                )
            })
            .map(|(i, t)| (i, t.clone()))
            .collect();
        if !daily.is_empty() {
            let query = ReadingQuery {
                tracker_ids: daily.iter().map(|(_, t)| t.id).collect(),
                ..ReadingQuery::between(from, to)
            };
            let (at, daily): (Vec<usize>, Vec<Tracker>) = daily.into_iter().unzip();
            let days = self.derived_days(access, &query, &daily)?;
            for (i, tracker) in at.into_iter().zip(&daily) {
                out[i] = days
                    .iter()
                    .filter(|d| d.tracker_id == tracker.id)
                    .map(|d| day_point(tracker, d.date, d.sum))
                    .collect();
            }
        }

        for points in &mut out {
            points.sort_by_key(|p| (p.date, p.at));
        }
        Ok(out)
    }

    /// The points of trackers that follow observations, one list a tracker.
    pub(super) fn observed_points(
        &self,
        trackers: &[&Tracker],
        from: Date,
        to: Date,
    ) -> Result<Vec<Vec<Point>>> {
        if trackers.is_empty() || !self.supports_observations() {
            return Ok(trackers.iter().map(|_| Vec::new()).collect());
        }
        let observations =
            self.with_observations(|o| o.list_observations(&ObservationQuery::between(from, to)))?;
        // Scores are only drawn once the way of making them has passed its
        // check, and then only those made that way.
        let scored = |source: &TrackerSource| matches!(source, TrackerSource::Measure { measure, .. } if measure::eloquence::ALL.contains(&measure.as_str()));
        let trusted = match trackers.iter().any(|t| scored(&t.source)) {
            true => self.eloquence_trusted()?,
            false => None,
        };

        Ok(trackers
            .iter()
            .map(|tracker| {
                let TrackerSource::Measure { measure, only } = &tracker.source else {
                    return Vec::new();
                };
                let Some(info) = measure::find(measure).filter(|i| i.is_observed()) else {
                    return Vec::new();
                };
                let mut points: Vec<Point> = observations
                    .iter()
                    .filter(|o| o.meets(only))
                    .filter_map(|o| {
                        let held = o.values.get(measure)?;
                        if scored(&tracker.source) && trusted.as_ref() != Some(&held.method) {
                            return None;
                        }
                        if !info.in_range(held.value) {
                            tracing::warn!(
                                measure = %info.key,
                                "a value outside what its measure can be was left out"
                            );
                            return None;
                        }
                        Some(Point {
                            at: Some(o.at),
                            until: o.until,
                            method: Some(held.method.clone()),
                            context: o.context.clone(),
                            origin: Some(o.origin.clone()),
                            ..day_point(tracker, o.local_date, held.value)
                        })
                    })
                    .collect();
                points.sort_by_key(|p| (p.date, p.at));
                points
            })
            .collect())
    }
}

/// A point of `tracker`'s that knows its day and nothing else.
pub(super) fn day_point(tracker: &Tracker, date: Date, value: f64) -> Point {
    Point {
        measure: tracker.source.measure().map(|m| m.key.into_owned()).unwrap_or_default(),
        tracker_id: Some(tracker.id),
        value,
        date,
        at: None,
        until: None,
        method: None,
        context: BTreeMap::new(),
        origin: None,
    }
}

/// The source a tracker following `info` would have; `None` for a measure
/// this build lists and cannot read.
fn source_of(info: &MeasureInfo, follow: &Follow) -> Option<TrackerSource> {
    let key = info.key.as_ref();
    if info.is_observed() {
        return Some(TrackerSource::Measure { measure: key.into(), only: follow.only.clone() });
    }
    match key {
        measure::TIME => Some(TrackerSource::Time),
        measure::FINISHED => Some(TrackerSource::Finished { kind_id: None }),
        measure::SCREEN_TIME => Some(TrackerSource::ScreenTime { category: None, item: None }),
        measure::TASKS_DONE => Some(TrackerSource::TasksDone),
        _ => [WorkoutMeasure::Sessions, WorkoutMeasure::Minutes, WorkoutMeasure::Kilometres]
            .into_iter()
            .find(|m| measure::workout_key(*m) == key)
            .map(|measure| TrackerSource::Workouts { activity: None, measure })
            .or_else(|| {
                crate::health::Metric::ALL.iter().find(|m| measure::health_key(**m) == key).map(
                    |metric| TrackerSource::Health {
                        metric: *metric,
                        stat: crate::health::Stat::Auto,
                    },
                )
            }),
    }
}

/// How a measured tracker's `target` stands on `today`, over its `points`, and
/// how many of them the period has. A period with none is short, whatever the
/// target: nothing was measured to be within or over it.
pub(super) fn progress_over_points(
    tracker: &Tracker,
    target: &Target,
    points: &[Point],
    today: Date,
) -> (u32, TargetProgress) {
    let from = target.per.start_of(today);
    let to = target.per.end_from(from);
    let held: Vec<&Point> = points.iter().filter(|p| p.date >= from && p.date <= today).collect();
    let stat = tracker.aggregate();
    let (value, count) = if target.tally == Tally::Days {
        let days: BTreeSet<Date> = held.iter().map(|p| p.date).collect();
        (days.len() as f64, u32::try_from(held.len()).unwrap_or(u32::MAX))
    } else {
        one_number(&held, stat).unwrap_or((0.0, 0))
    };
    // An even pace means something for what adds up, and nothing for a median.
    let adds_up = target.tally == Tally::Days || matches!(stat, Aggregate::Sum | Aggregate::Count);
    let span = |a: Date, b: Date| f64::from(((b - a).get_days() + 1).max(1));
    let on_pace = target
        .min
        .filter(|_| adds_up && target.per != Period::Day)
        .map(|min| min * span(from, today) / span(from, to));
    let standing =
        if count == 0 { crate::tracker::Standing::Short } else { target.standing(value) };
    let progress = TargetProgress {
        from,
        to,
        value,
        standing,
        kept: count > 0 && target.kept_by(value),
        on_pace,
    };
    (count, progress)
}
