//! Trackers and the readings they produce.
//!
//! The seventh domain, and the one that used to be split across two
//! layers: the definitions rode along inside a `Journal` while the
//! readings they produced lived in a store of their own. Both are records
//! now, and what is left in the journal is which chips it draws.

use super::Vault;
use super::measured::{day_point, progress_over_points};
use super::session::Domain;
use crate::error::{Error, Result};
use crate::id::{ItemId, KindId, ReadingId, TrackerId};
use crate::measure::{self, Access, CountedTarget, MeasureInfo, Point, one_number};
use crate::plan::{GoalTarget, TargetLine};
use crate::purpose::{Goal, Purpose};
use crate::record::RecordKind;
use crate::store::library::LogQuery;
use crate::store::purpose::{GoalQuery, PurposeWindow};
use crate::store::trackers::{ReadingQuery, TrackerDay, TrackerStore};
use crate::timestamped::Timestamped;
use crate::tracker::{Reading, Tracker, TrackerSource};
use crate::trash::Trashed;
use crate::trash::tasks::{HeldGoalTarget, TrashedReading, TrashedTracker};
use jiff::civil::Date;
use std::collections::{BTreeMap, HashSet};

/// Why a tracker a later version made cannot be written here.
const FROM_LATER: &str = "this tracker counts something a newer version of Jatayu knows about: \
     update to change it";

/// Why nothing can be aimed at on a loudness.
pub(super) const NO_LOUDNESS_TARGET: &str =
    "a loudness only means something against the same microphone, so it cannot have a target";

impl Vault {
    /// Does this vault's backend store trackers at all?
    pub fn supports_trackers(&self) -> bool {
        self.with_trackers(|_| Ok(())).is_ok()
    }

    pub(super) fn with_trackers<T>(
        &self,
        f: impl FnOnce(&dyn TrackerStore) -> Result<T>,
    ) -> Result<T> {
        self.with_domain(Domain::Trackers, |s| s.trackers().map(f))
    }

    /// Every tracker `access` may see, archived ones included.
    pub fn trackers(&self, access: &Access) -> Result<Vec<Tracker>> {
        self.with_trackers(|t| {
            let mut all = t.list_trackers()?;
            all.retain(|t| access.tracker(t));
            all.sort_by_key(|t| (t.sort_order, t.created_at));
            Ok(all)
        })
    }

    /// One tracker. One `access` may not see is not found, the same answer an
    /// id that names nothing gets, so asking says nothing about what the
    /// vault holds.
    pub fn tracker(&self, access: &Access, id: TrackerId) -> Result<Tracker> {
        let tracker = self.with_trackers(|t| t.get_tracker(id))?;
        if !access.tracker(&tracker) {
            return Err(Error::NotFound { kind: "tracker", id: id.to_string() });
        }
        Ok(tracker)
    }

    /// Refused for a tracker a later version made, which saving here would
    /// lose something of, and for one that follows what nothing writes down.
    pub fn save_tracker(&self, tracker: &Tracker) -> Result<()> {
        self.writable()?;
        let stored = self.with_trackers(|t| t.get_tracker(tracker.id)).ok();
        if tracker.source.is_unknown() || stored.as_ref().is_some_and(|s| s.source.is_unknown()) {
            return Err(Error::Invalid(FROM_LATER.into()));
        }
        let mut tracker = tracker.clone();
        tracker.normalize();
        tracker.check_question()?;
        // Only a new or changed name is held to the cap; one already stored
        // over it must not block saving anything else about the tracker.
        let changed = stored.is_none_or(|s| s.name.trim() != tracker.name);
        if changed {
            tracker.check()?;
        }
        if tracker.name.is_empty() {
            return Err(Error::Invalid("a tracker needs a name".into()));
        }
        self.check_followed(&tracker)?;
        tracker.touch();
        let id = tracker.id;
        self.with_trackers(|t| t.put_tracker(&tracker))?;
        self.wrote(RecordKind::Tracker, id);
        Ok(())
    }

    /// A tracker on a measure follows one that is observed, narrowed only by
    /// conditions there are, and never aims at a loudness.
    fn check_followed(&self, tracker: &Tracker) -> Result<()> {
        let TrackerSource::Measure { measure, only } = &tracker.source else { return Ok(()) };
        if !measure::find(measure).is_some_and(MeasureInfo::is_observed) {
            return Err(Error::Invalid(format!(
                "a tracker cannot follow \u{201c}{measure}\u{201d}: nothing writes it down"
            )));
        }
        if let Some(only) = only.iter().find(|o| !measure::context::ALL.contains(&o.key.as_str())) {
            return Err(Error::Invalid(format!(
                "\u{201c}{}\u{201d} is not a condition a meeting is known by",
                only.key
            )));
        }
        if measure != measure::meetings::LOUDNESS {
            return Ok(());
        }
        let aimed_at = !tracker.targets.is_empty()
            || (self.supports_purpose()
                && self
                    .goals(&GoalQuery::default())?
                    .iter()
                    .any(|g| g.targets.iter().any(|t| t.metric == tracker.id)));
        if aimed_at {
            return Err(Error::Invalid(NO_LOUDNESS_TARGET.into()));
        }
        Ok(())
    }

    /// Delete a tracker and every reading it ever made.
    ///
    /// The destructive half of a pair. Archiving — a flag on the definition
    /// — is the other and the usual one: it takes the tracker off the page
    /// and keeps its history, which is what "I stopped taking this in March"
    /// actually means. This is for the tracker added by mistake, and it says
    /// so by taking the readings too rather than leaving numbers behind that
    /// nothing can name.
    ///
    /// Every journal that drew a chip for it is left alone. A stale id in
    /// `shown_trackers` is skipped when the strip is built, and rewriting
    /// six journals to tidy one list is a great deal of writing to avoid an
    /// `if let`.
    ///
    /// Kept in Recently deleted first, readings and all, so "added by
    /// mistake" and "deleted the wrong one" are both undoable.
    pub fn delete_tracker(&self, id: TrackerId) -> Result<u64> {
        self.writable()?;
        // The goals measured by it, read before anything is trashed so the
        // targets go into Recently deleted with the tracker.
        let goals =
            if self.supports_purpose() { self.goals(&GoalQuery::default())? } else { Vec::new() };
        let goal_targets: Vec<HeldGoalTarget> = goals
            .iter()
            .flat_map(|goal| {
                goal.targets
                    .iter()
                    .filter(|t| t.metric == id)
                    .map(|t| HeldGoalTarget { goal_id: goal.id, target: *t })
            })
            .collect();
        match self.with_trackers(|t| t.get_tracker(id)) {
            Ok(tracker) => {
                let query = ReadingQuery { tracker_ids: vec![id], ..Default::default() };
                let readings = self.with_trackers(|t| t.list_readings(&query))?;
                let detail = match readings.len() {
                    0 => None,
                    1 => Some("with 1 reading".to_string()),
                    n => Some(format!("with {n} readings")),
                };
                self.keep_deleted(
                    id.to_string(),
                    tracker.name.clone(),
                    detail,
                    Trashed::Tracker(TrashedTracker { tracker, readings, goal_targets }),
                )?;
            }
            Err(Error::NotFound { .. }) => {}
            Err(e) => return Err(e),
        }
        let count = self.with_trackers(|t| t.delete_tracker(id))?;
        if self.supports_purpose() {
            for mut goal in goals {
                let before = goal.targets.len();
                goal.targets.retain(|t| t.metric != id);
                if goal.targets.len() != before {
                    goal.touch();
                    self.put_back_goal(&goal)?;
                }
            }
        }
        self.wrote(RecordKind::Tracker, id);
        Ok(count)
    }

    /// Fold one tracker into another, keeping both histories.
    ///
    /// The tidy-up lazy creation needs: `#swim` on Monday and `#swimming` on
    /// Friday are two records of the same thing, and the answer cannot be to
    /// throw away a month of numbers. Every journal showing the old one is
    /// switched to the new, because that *is* one list per journal and the
    /// alternative is a chip that silently stops drawing.
    pub fn merge_trackers(&self, from: TrackerId, into: TrackerId) -> Result<u64> {
        self.writable()?;
        if from == into {
            return Err(Error::Invalid("a tracker cannot be merged into itself".into()));
        }
        // Both must exist before anything moves: merging into a tracker that
        // is not there would strand every reading under an id nothing names.
        // And both must be recorded by hand: a derived tracker's readings are
        // not rows to move, and rows moved onto one would never be read.
        let (a, b) = self.with_trackers(|t| Ok((t.get_tracker(from)?, t.get_tracker(into)?)))?;
        if let Some(worked_out) = [&a, &b].into_iter().find(|t| !t.is_manual()) {
            return Err(Error::Invalid(format!(
                "\u{201c}{}\u{201d} is worked out from what the vault already records, so there \
                 are no readings to merge into it or out of it",
                worked_out.name
            )));
        }
        let moved = self.with_trackers(|t| t.merge_trackers(from, into))?;
        // `from` is what the store's own merge removes; `into` is written
        // too (its reading count changes) but its own edit is not one this
        // vault method has a fresh copy of to name beyond its id.
        self.wrote(RecordKind::Tracker, from);
        self.wrote(RecordKind::Tracker, into);
        for mut journal in self.journals()? {
            if !journal.shows(from) {
                continue;
            }
            journal.hide(from);
            journal.show(into);
            self.save_journal(&journal)?;
        }
        if self.supports_purpose() {
            for mut goal in self.goals(&GoalQuery::default())? {
                let mut changed = false;
                for target in &mut goal.targets {
                    if target.metric == from {
                        target.metric = into;
                        changed = true;
                    }
                }
                for experiment in &mut goal.experiments {
                    let mut seen = std::collections::HashSet::new();
                    let mut measures = Vec::with_capacity(experiment.measures.len());
                    let mut touched = false;
                    if experiment.deciding == Some(from) {
                        experiment.deciding = Some(into);
                        touched = true;
                    }
                    for metric in &experiment.measures {
                        let mapped = if *metric == from {
                            touched = true;
                            into
                        } else {
                            *metric
                        };
                        if seen.insert(mapped) {
                            measures.push(mapped);
                        } else {
                            touched = true;
                        }
                    }
                    if touched {
                        experiment.measures = measures;
                        changed = true;
                    }
                    if experiment.exposure == Some(crate::plan::Exposure::Tracker { id: from }) {
                        experiment.exposure = Some(crate::plan::Exposure::Tracker { id: into });
                        changed = true;
                    }
                }
                if changed {
                    goal.touch();
                    self.put_back_goal(&goal)?;
                }
            }
        }
        Ok(moved)
    }

    /// Every reading the query matches, the derived ones included.
    ///
    /// A derived tracker's readings are one per day it has anything, made up
    /// on the spot from its [`derived_days`](Vault::derived_days). They carry
    /// an id that is stable for the tracker and the day, so a list that is
    /// asked for twice draws the same rows, but no such reading is stored and
    /// asking for it by id finds nothing.
    pub fn readings(&self, access: &Access, query: &ReadingQuery) -> Result<Vec<Reading>> {
        let all = self.with_trackers(|t| t.list_trackers())?;
        let dropped = unread(access, &all);
        let mut stored = self.with_trackers(|t| t.list_readings(query))?;
        stored.retain(|r| !dropped.contains(&r.tracker_id));
        let derived = self.derived_days(access, query, &all)?;
        if derived.is_empty() {
            return Ok(stored);
        }
        stored.extend(derived.iter().map(derived_reading));
        Ok(query.apply(stored))
    }

    /// One reading. One on a tracker `access` may not see is not found.
    pub fn reading(&self, access: &Access, id: ReadingId) -> Result<Reading> {
        let reading = self.with_trackers(|t| t.get_reading(id))?;
        match self.with_trackers(|t| t.get_tracker(reading.tracker_id)) {
            Ok(tracker) if !access.tracker(&tracker) => {
                Err(Error::NotFound { kind: "reading", id: id.to_string() })
            }
            Ok(_) | Err(Error::NotFound { .. }) => Ok(reading),
            Err(e) => Err(e),
        }
    }

    /// One row per tracker per day. What every chart is built from, and so
    /// where a derived tracker's numbers join everyone else's.
    ///
    /// A measured tracker's row already holds what the day comes to -- the
    /// median of its meetings, say -- as both `sum` and `max`, with `count`
    /// saying how many there were, so nothing that reads rows adds up words a
    /// minute.
    pub fn tracker_days(&self, access: &Access, query: &ReadingQuery) -> Result<Vec<TrackerDay>> {
        self.tracker_days_among(access, query, None)
    }

    /// [`tracker_days`](Vault::tracker_days), for a caller that already holds
    /// the tracker definitions and should not have them listed again.
    pub(super) fn tracker_days_among(
        &self,
        access: &Access,
        query: &ReadingQuery,
        trackers: Option<&[Tracker]>,
    ) -> Result<Vec<TrackerDay>> {
        let listed;
        let all = match trackers {
            Some(trackers) => trackers,
            None => {
                listed = self.with_trackers(|t| t.list_trackers())?;
                &listed
            }
        };
        let dropped = unread(access, all);
        let mut days = self.with_trackers(|t| t.tracker_days(query))?;
        days.retain(|d| !dropped.contains(&d.tracker_id));
        let derived = self.derived_days(access, query, all)?;
        if !derived.is_empty() {
            days.extend(derived);
            days.sort_by_key(|d| (d.date, d.tracker_id));
        }
        Ok(days)
    }

    /// Every target of every given goal, measured over its current period,
    /// one line per target. A target on a tracker `access` may not see is
    /// left out.
    ///
    /// One `tracker_days` query, reaching back to the start of the longest
    /// period any target asks about, rather than one per target. Weeks start
    /// on Monday; see [`Period::start_of`](crate::tracker::Period::start_of).
    /// A measured tracker's targets are worked out over its points instead,
    /// as [`Vault::measured_targets`] answers them.
    pub fn goal_targets_progress(
        &self,
        access: &Access,
        goals: &[Goal],
        today: Date,
    ) -> Result<Vec<TargetLine>> {
        Ok(self.target_lines(access, goals, today)?.into_iter().map(|c| c.line).collect())
    }

    /// [`Vault::goal_targets_progress`], for what puts it into words and has
    /// to know when a measured period holds nothing.
    pub(crate) fn target_lines(
        &self,
        access: &Access,
        goals: &[Goal],
        today: Date,
    ) -> Result<Vec<CountedTarget>> {
        let all = self.trackers(access)?;
        let mut chosen: Vec<(&Goal, &Tracker, &GoalTarget)> = Vec::new();
        for goal in goals {
            for target in &goal.targets {
                let Some(tracker) = all.iter().find(|t| t.id == target.metric) else { continue };
                chosen.push((goal, tracker, target));
            }
        }
        let Some(from) = chosen.iter().map(|(_, _, g)| g.target.per.start_of(today)).min() else {
            return Ok(Vec::new());
        };
        let mut measured: Vec<&Tracker> = Vec::new();
        let mut daily: Vec<TrackerId> = Vec::new();
        for (_, tracker, _) in &chosen {
            if tracker.source.is_measured() {
                if !measured.iter().any(|t| t.id == tracker.id) {
                    measured.push(tracker);
                }
            } else if !daily.contains(&tracker.id) {
                daily.push(tracker.id);
            }
        }
        let points = self.observed_points(&measured, from, today)?;
        // No ids would ask for every tracker's days, not for none.
        let days = if daily.is_empty() {
            Vec::new()
        } else {
            let query = ReadingQuery { tracker_ids: daily, ..ReadingQuery::between(from, today) };
            self.tracker_days_among(access, &query, Some(&all))?
        };
        Ok(chosen
            .into_iter()
            .map(|(goal, tracker, target)| {
                let (count, progress) = match measured.iter().position(|t| t.id == tracker.id) {
                    Some(i) => {
                        let (count, progress) =
                            progress_over_points(tracker, &target.target, &points[i], today);
                        (Some(count), progress)
                    }
                    None => (None, tracker.progress(&target.target, &days, today)),
                };
                CountedTarget {
                    line: TargetLine {
                        goal_id: goal.id,
                        goal_title: goal.title.clone(),
                        tracker: tracker.clone(),
                        target: target.target,
                        karma: target.karma,
                        progress,
                    },
                    points: count,
                }
            })
            .collect())
    }

    /// The days a derived tracker has, over whatever the query asks for.
    ///
    /// Computed rather than stored, from records the vault already keeps:
    /// time blocks for [`TrackerSource::Time`], the library's log for
    /// [`TrackerSource::Finished`], screen time's spans for
    /// [`TrackerSource::ScreenTime`]. One grouped query per source however
    /// many trackers share it, so a page with five of them costs two scans --
    /// except screen time, which asks once per tracker (see `screen_days`).
    ///
    /// Nothing derived was ticked on a journal's page, beside an entry, or
    /// at a known minute, so a query that asks for any of those gets none --
    /// and neither does one that asked for recorded readings only.
    /// A backend without the domain a source reads from answers nothing for
    /// it rather than failing the whole query: the manual readings beside
    /// them still have to draw.
    pub(super) fn derived_days(
        &self,
        access: &Access,
        query: &ReadingQuery,
        all: &[Tracker],
    ) -> Result<Vec<TrackerDay>> {
        if query.recorded_only
            || query.journal_id.is_some()
            || query.entry_id.is_some()
            || query.timed_only
        {
            return Ok(Vec::new());
        }
        let derived: Vec<Tracker> = all
            .iter()
            .filter(|t| !t.is_manual() && access.tracker(t))
            .filter(|t| query.tracker_ids.is_empty() || query.tracker_ids.contains(&t.id))
            .cloned()
            .collect();
        if derived.is_empty() {
            return Ok(Vec::new());
        }
        // An open-ended query still needs a window to hand the backend. These
        // bounds are wider than any record a person makes, and are strings
        // both databases compare in date order.
        let window = PurposeWindow::new(
            query.from.unwrap_or(Date::constant(1900, 1, 1)),
            query.to.unwrap_or(Date::constant(2200, 12, 31)),
        );

        let mut out = Vec::new();
        let timed: Vec<&Tracker> =
            derived.iter().filter(|t| t.source == TrackerSource::Time).collect();
        if !timed.is_empty() && self.supports_purpose() {
            out.extend(self.time_days(&timed, window)?);
        }
        let finished: Vec<&Tracker> =
            derived.iter().filter(|t| matches!(t.source, TrackerSource::Finished { .. })).collect();
        if !finished.is_empty() && self.supports_library() {
            out.extend(self.finished_days(&finished, window)?);
        }
        let screen: Vec<&Tracker> = derived
            .iter()
            .filter(|t| matches!(t.source, TrackerSource::ScreenTime { .. }))
            .collect();
        if !screen.is_empty() && self.supports_screen_time() {
            out.extend(self.screen_days(&screen, window)?);
        }
        let health: Vec<&Tracker> =
            derived.iter().filter(|t| matches!(t.source, TrackerSource::Health { .. })).collect();
        if !health.is_empty() && self.supports_health() {
            out.extend(self.health_tracker_days(&health, window)?);
        }
        let workouts: Vec<&Tracker> =
            derived.iter().filter(|t| matches!(t.source, TrackerSource::Workouts { .. })).collect();
        if !workouts.is_empty() && self.supports_health() {
            out.extend(self.workout_days(&workouts, window)?);
        }
        let measured: Vec<&Tracker> = derived.iter().filter(|t| t.source.is_measured()).collect();
        if !measured.is_empty() {
            out.extend(self.measured_days(&measured, window)?);
        }
        let done: Vec<&Tracker> =
            derived.iter().filter(|t| t.source == TrackerSource::TasksDone).collect();
        if !done.is_empty() && self.supports_tasks() {
            out.extend(self.tasks_done_days(&done, window)?);
        }
        Ok(out)
    }

    /// What each day of a measured tracker comes to.
    fn measured_days(
        &self,
        trackers: &[&Tracker],
        window: PurposeWindow,
    ) -> Result<Vec<TrackerDay>> {
        let mut out = Vec::new();
        let points = self.observed_points(trackers, window.from, window.to)?;
        for (tracker, points) in trackers.iter().zip(points) {
            let mut by_day: BTreeMap<Date, Vec<&Point>> = BTreeMap::new();
            for point in &points {
                by_day.entry(point.date).or_default().push(point);
            }
            for (date, points) in by_day {
                if let Some((value, count)) = one_number(&points, tracker.aggregate()) {
                    out.push(TrackerDay { count, ..derived_day(tracker.id, date, value) });
                }
            }
        }
        Ok(out)
    }

    /// Workouts per day: each tracker's [points](Vault::workout_points), added
    /// up. A day with nothing has no row.
    fn workout_days(
        &self,
        trackers: &[&Tracker],
        window: PurposeWindow,
    ) -> Result<Vec<TrackerDay>> {
        let mut out = Vec::new();
        let points = self.workout_points(trackers, window.from, window.to)?;
        for (tracker, points) in trackers.iter().zip(points) {
            let mut by_day: BTreeMap<Date, f64> = BTreeMap::new();
            for point in points {
                *by_day.entry(point.date).or_default() += point.value;
            }
            out.extend(by_day.into_iter().map(|(date, v)| derived_day(tracker.id, date, v)));
        }
        Ok(out)
    }

    /// A point a workout, for each tracker's own activity (or every one): one,
    /// its minutes, or its kilometres, on the day it started in this vault's
    /// time zone. Hidden workouts never count, nor does one with nothing to
    /// add, such as a distance nobody recorded. Reaches back nearly as far as
    /// Health will read: a day short of it, because Health measures the span
    /// in hours and a clock change can make a span of days an hour longer than
    /// its days.
    pub(super) fn workout_points(
        &self,
        trackers: &[&Tracker],
        from: Date,
        to: Date,
    ) -> Result<Vec<Vec<Point>>> {
        let none = || trackers.iter().map(|_| Vec::new()).collect();
        let tz = self.zone();
        let today = jiff::Timestamp::now().to_zoned(tz.clone()).date();
        let to = to.min(today);
        let from = from.max(
            to.checked_sub(jiff::Span::new().days(crate::health::MAX_RANGE_DAYS - 2)).unwrap_or(to),
        );
        if from > to {
            return Ok(none());
        }
        let (Ok(start), Ok(end)) =
            (from.to_zoned(tz.clone()), to.tomorrow().and_then(|d| d.to_zoned(tz.clone())))
        else {
            return Ok(none());
        };
        let workouts = self.list_workouts(start.timestamp(), end.timestamp())?;
        let mut out = Vec::new();
        for tracker in trackers {
            let TrackerSource::Workouts { activity, measure } = &tracker.source else {
                out.push(Vec::new());
                continue;
            };
            let mut points = Vec::new();
            for w in &workouts {
                if w.hidden || activity.is_some_and(|a| a != w.activity) {
                    continue;
                }
                let day = w.start.to_zoned(tz.clone()).date();
                if day < from || day > to {
                    continue;
                }
                let value = match measure {
                    crate::tracker::WorkoutMeasure::Sessions => 1.0,
                    crate::tracker::WorkoutMeasure::Minutes => {
                        (w.end.as_second() - w.start.as_second()).max(0) as f64 / 60.0
                    }
                    crate::tracker::WorkoutMeasure::Kilometres => {
                        w.distance_m.filter(|m| m.is_finite()).unwrap_or(0.0).max(0.0) / 1000.0
                    }
                };
                if value <= 0.0 {
                    continue;
                }
                let mut point = Point {
                    at: Some(w.start),
                    until: Some(w.end),
                    origin: Some(measure::Origin::workout(w.id)),
                    ..day_point(tracker, day, value)
                };
                if let Ok(serde_json::Value::String(word)) = serde_json::to_value(w.activity) {
                    point.context.insert(
                        measure::context::ACTIVITY.into(),
                        measure::Circumstance::Text(word),
                    );
                }
                points.push(point);
            }
            points.sort_by_key(|p| (p.date, p.at));
            out.push(points);
        }
        Ok(out)
    }

    /// Tasks finished per day, on the day each was completed in this vault's
    /// time zone: those filed under the tracker's own purpose -- by the
    /// task's pointer, else its project's -- or every task for a tracker
    /// filed under nothing. An area counts its goals' tasks too, as time does.
    fn tasks_done_days(
        &self,
        trackers: &[&Tracker],
        window: PurposeWindow,
    ) -> Result<Vec<TrackerDay>> {
        let tz = self.zone();
        let done = self.tasks(&crate::store::tasks::TaskQuery {
            statuses: vec![crate::task::TaskStatus::Done],
            ..Default::default()
        })?;
        let done: Vec<(Date, &crate::task::Task)> = done
            .iter()
            .filter(|t| !t.is_session())
            .filter_map(|t| Some((t.completed_at?.to_zoned(tz.clone()).date(), t)))
            .filter(|(day, _)| *day >= window.from && *day <= window.to)
            .collect();
        if done.is_empty() {
            return Ok(Vec::new());
        }
        let filed = self.purposes_of_tasks(done.iter().map(|(_, t)| *t))?;
        let goals = self.goals(&GoalQuery::default())?;
        let counts = |mine: &Purpose, task: &Purpose| match mine {
            Purpose::Goal { .. } => task == mine,
            Purpose::Area { id } => {
                task == mine
                    || task.goal_id().is_some_and(|g| {
                        goals.iter().any(|goal| goal.id == g && goal.area_id == *id)
                    })
            }
        };
        let mut out = Vec::new();
        for tracker in trackers {
            let mut by_day: BTreeMap<Date, u64> = BTreeMap::new();
            for (day, task) in &done {
                let counted = match &tracker.purpose {
                    None => true,
                    Some(mine) => filed.get(&task.id).is_some_and(|p| counts(mine, p)),
                };
                if counted {
                    *by_day.entry(*day).or_default() += 1;
                }
            }
            out.extend(by_day.into_iter().map(|(date, n)| derived_day(tracker.id, date, n as f64)));
        }
        Ok(out)
    }

    /// What each of these tasks is filed under: its own purpose, else its
    /// project's. A task filed under nothing is left out.
    pub(super) fn purposes_of_tasks<'a>(
        &self,
        tasks: impl IntoIterator<Item = &'a crate::task::Task>,
    ) -> Result<std::collections::HashMap<crate::id::TaskId, Purpose>> {
        let projects: std::collections::HashMap<_, _> =
            self.projects()?.into_iter().filter_map(|p| Some((p.id, p.purpose?))).collect();
        Ok(tasks
            .into_iter()
            .filter_map(|t| {
                let purpose =
                    t.purpose.or_else(|| t.project_id.and_then(|p| projects.get(&p).copied()))?;
                Some((t.id, purpose))
            })
            .collect())
    }

    /// Minutes of screen time per day, for each tracker's own choice of all
    /// of it, one category, or one app or site.
    ///
    /// One read per tracker rather than one for all: each asks a different
    /// question of the same spans, and a page holds one or two of these.
    /// Counted in this machine's time zone, as every other derived reading
    /// is dated by the day it fell on here.
    fn screen_days(&self, trackers: &[&Tracker], window: PurposeWindow) -> Result<Vec<TrackerDay>> {
        let mut out = Vec::new();
        for tracker in trackers {
            let TrackerSource::ScreenTime { category, item } = &tracker.source else { continue };
            let by_day =
                self.screen_minutes_by_day(window.from, window.to, *category, item.as_deref())?;
            out.extend(
                by_day
                    .into_iter()
                    .filter(|(_, minutes)| *minutes > 0.0)
                    .map(|(date, minutes)| derived_day(tracker.id, date, minutes)),
            );
        }
        Ok(out)
    }

    /// Minutes of actual time per day, for each tracker's own purpose.
    ///
    /// A tracker filed under a goal counts that goal's time. One filed under
    /// an area counts the area's and every one of its goals', because "an
    /// hour a day for myself" is met by an hour on any of the things being
    /// yourself is made of. A tracker filed under nothing counts nothing:
    /// "time on" needs something for the time to be on.
    fn time_days(&self, trackers: &[&Tracker], window: PurposeWindow) -> Result<Vec<TrackerDay>> {
        let rows = self.actual_minutes_by_day(window)?;
        let goals = self.goals(&GoalQuery::default())?;
        let counts = |mine: &Purpose, row: &Purpose| match mine {
            Purpose::Goal { .. } => row == mine,
            Purpose::Area { id } => {
                row == mine
                    || row.goal_id().is_some_and(|g| {
                        goals.iter().any(|goal| goal.id == g && goal.area_id == *id)
                    })
            }
        };

        let mut out = Vec::new();
        for tracker in trackers {
            let Some(mine) = &tracker.purpose else { continue };
            let mut by_day: BTreeMap<Date, u64> = BTreeMap::new();
            for row in &rows {
                if row.purpose.as_ref().is_some_and(|p| counts(mine, p)) {
                    *by_day.entry(row.date).or_default() += row.minutes;
                }
            }
            out.extend(
                by_day
                    .into_iter()
                    .filter(|(_, m)| *m > 0)
                    .map(|(date, m)| derived_day(tracker.id, date, m as f64)),
            );
        }
        Ok(out)
    }

    /// Things got to the end of, per day, for each tracker's shelf.
    ///
    /// Counted from the library's log rather than from each item's own
    /// finish date, so a re-read is a second book read that year — which is
    /// what "twelve books this year" is counting.
    fn finished_days(
        &self,
        trackers: &[&Tracker],
        window: PurposeWindow,
    ) -> Result<Vec<TrackerDay>> {
        let logs = self.logs(&LogQuery::completions(window.from, window.to))?;
        // The shelf each logged item sits on, looked up once per distinct
        // item finished in the window and shared by every tracker. Per item
        // rather than by listing a shelf: a year's finishes are a dozen or a
        // few hundred, a shelf can be thousands, and listing it would open
        // every one of them.
        //
        // A log naming an item that is not there is skipped -- it cannot say
        // which shelf it counted towards. The SQL backends make that state
        // impossible with a foreign key; a backend that does not is not
        // allowed to fail the whole count over it. Any other failure is the
        // answer, not a book quietly left out of the count.
        let mut shelves: BTreeMap<ItemId, Option<KindId>> = BTreeMap::new();
        let mut out = Vec::new();
        for tracker in trackers {
            let TrackerSource::Finished { kind_id } = tracker.source else { continue };
            let mut by_day: BTreeMap<Date, u64> = BTreeMap::new();
            for log in &logs {
                if let Some(wanted) = kind_id {
                    let shelf = match shelves.get(&log.item_id) {
                        Some(shelf) => *shelf,
                        None => {
                            let shelf = match self.item(log.item_id) {
                                Ok(item) => Some(item.kind_id),
                                Err(Error::NotFound { .. }) => None,
                                Err(e) => return Err(e),
                            };
                            shelves.insert(log.item_id, shelf);
                            shelf
                        }
                    };
                    if shelf != Some(wanted) {
                        continue;
                    }
                }
                *by_day.entry(log.date).or_default() += 1;
            }
            out.extend(by_day.into_iter().map(|(date, n)| derived_day(tracker.id, date, n as f64)));
        }
        Ok(out)
    }

    /// Write a reading, having first made it mean something.
    ///
    /// The value is clamped by the *definition* — a severity cannot be 40 on
    /// a scale of ten, and a check is one or zero however the caller wrote
    /// it — because the alternative is a chart with an axis to the moon and
    /// no way to tell which of a thousand rows caused it. Looking the
    /// tracker up is also how a reading naming one that does not exist is
    /// refused here rather than becoming an unnameable row.
    pub fn save_reading(&self, reading: &Reading) -> Result<()> {
        self.writable()?;
        let tracker = self.tracker(&Access::everything(), reading.tracker_id)?;
        refuse_derived(&tracker)?;

        let mut reading = reading.clone();
        reading.value = tracker.clamp(reading.value);
        reading.note = reading.note.trim().to_string();
        reading.touch();
        // A reading's day and its instant have to agree, or a chip logged at
        // 00:10 lands on the calendar a day away from the entry it was
        // ticked under. The instant wins: it is the more precise of the two.
        if let Some(at) = reading.at {
            reading.local_date = crate::model::local_date_in(at, &reading.tz);
        }
        let id = reading.id;
        self.with_trackers(|t| t.put_reading(&reading))?;
        self.wrote(RecordKind::Reading, id);
        Ok(())
    }

    /// Kept in Recently deleted first.
    pub fn delete_reading(&self, id: ReadingId) -> Result<()> {
        self.writable()?;
        match self.with_trackers(|t| t.get_reading(id)) {
            Ok(reading) => {
                let name = self
                    .with_trackers(|t| t.get_tracker(reading.tracker_id))
                    .map(|t| t.name)
                    .unwrap_or_else(|_| "Reading".to_string());
                self.keep_deleted(
                    id.to_string(),
                    format!("{name}, {}", reading.local_date),
                    None,
                    Trashed::Reading(TrashedReading { reading }),
                )?;
            }
            Err(Error::NotFound { .. }) => {}
            Err(e) => return Err(e),
        }
        self.with_trackers(|t| t.delete_reading(id))?;
        self.wrote(RecordKind::Reading, id);
        Ok(())
    }

    /// Write a trashed tracker and its readings back exactly as they were.
    /// Not [`Vault::save_tracker`] and [`Vault::save_reading`]: those stamp a
    /// fresh `updated_at`, and a record put back should read as it did.
    pub(crate) fn put_back_tracker(&self, tracker: &Tracker, readings: &[Reading]) -> Result<()> {
        self.writable()?;
        self.with_trackers(|t| {
            t.put_tracker(tracker)?;
            readings.iter().try_for_each(|r| t.put_reading(r))
        })?;
        self.wrote(RecordKind::Tracker, tracker.id);
        for r in readings {
            self.wrote(RecordKind::Reading, r.id);
        }
        Ok(())
    }

    /// Put a restored tracker's goal targets back on the goals that are still
    /// there, unless the goal already holds a target on it for that period
    /// and tally (set again since).
    pub(crate) fn put_back_goal_targets(&self, held: &[HeldGoalTarget]) -> Result<()> {
        if held.is_empty() || !self.supports_purpose() {
            return Ok(());
        }
        for mut goal in self.goals(&GoalQuery::default())? {
            let mut changed = false;
            for h in held.iter().filter(|h| h.goal_id == goal.id) {
                let taken = goal.targets.iter().any(|t| {
                    t.metric == h.target.metric
                        && t.target.per == h.target.target.per
                        && t.target.tally == h.target.target.tally
                });
                if !taken {
                    goal.targets.push(h.target);
                    changed = true;
                }
            }
            if changed {
                goal.touch();
                self.put_back_goal(&goal)?;
            }
        }
        Ok(())
    }

    /// Write a trashed reading back as it was, if its tracker is still there
    /// to name -- a reading under a tracker that is gone is a row nothing can
    /// name, which is what [`Vault::save_reading`] refuses too.
    pub(crate) fn put_back_reading(&self, reading: &Reading) -> Result<()> {
        self.writable()?;
        if self.tracker(&Access::everything(), reading.tracker_id).is_err() {
            return Err(Error::Invalid(
                "this reading's tracker is gone; put the tracker back first".into(),
            ));
        }
        self.with_trackers(|t| t.put_reading(reading))?;
        self.wrote(RecordKind::Reading, reading.id);
        Ok(())
    }
}

/// Refuse to write a reading against a tracker whose readings are computed.
fn refuse_derived(tracker: &Tracker) -> Result<()> {
    if tracker.is_manual() {
        return Ok(());
    }
    if tracker.source.is_unknown() {
        return Err(Error::Invalid(FROM_LATER.into()));
    }
    Err(Error::Invalid(format!(
        "\u{201c}{}\u{201d} is worked out from what the vault already records, and cannot be \
         recorded by hand",
        tracker.name
    )))
}

/// The trackers whose stored readings `access` is not answered with: those it
/// may not see, and any that no longer reads them -- a measured tracker's days
/// are its observations, and one a later version made has no values here.
fn unread(access: &Access, trackers: &[Tracker]) -> HashSet<TrackerId> {
    trackers
        .iter()
        .filter(|t| !access.tracker(t) || t.source.is_measured() || t.source.is_unknown())
        .map(|t| t.id)
        .collect()
}

fn derived_day(tracker_id: TrackerId, date: Date, value: f64) -> TrackerDay {
    TrackerDay { tracker_id, date, count: 1, sum: value, max: value, first_at: None, last_at: None }
}

/// A derived day as a reading, with an id that is the same every time.
///
/// Mixed from the tracker's id and the day so that the same list asked for
/// twice has the same keys -- an interface keying rows by id would otherwise
/// redraw every one of them on every refresh.
fn derived_reading(day: &TrackerDay) -> Reading {
    let serial = day.date.since(Date::constant(1970, 1, 1)).map(|s| s.get_days()).unwrap_or(0);
    let mixed = day.tracker_id.0.as_u128() ^ (serial as u128).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let mut reading = Reading::on(day.tracker_id, day.date, day.sum);
    reading.id = ReadingId(uuid::Uuid::from_u128(mixed));
    reading
}
