//! Trackers and the readings they produce.
//!
//! The seventh domain, and the one that used to be split across two
//! layers: the definitions rode along inside a `Journal` while the
//! readings they produced lived in a store of their own. Both are records
//! now, and what is left in the journal is which chips it draws.

use super::Vault;
use super::session::Domain;
use crate::error::{Error, Result};
use crate::id::{ItemId, KindId, ReadingId, TrackerId};
use crate::measure::Access;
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
use std::collections::BTreeMap;

impl Vault {
    /// Does this vault's backend store trackers at all?
    pub fn supports_trackers(&self) -> bool {
        self.with_trackers(|_| Ok(())).is_ok()
    }

    fn with_trackers<T>(&self, f: impl FnOnce(&dyn TrackerStore) -> Result<T>) -> Result<T> {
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

    pub fn save_tracker(&self, tracker: &Tracker) -> Result<()> {
        self.writable()?;
        let mut tracker = tracker.clone();
        tracker.normalize();
        tracker.check_question()?;
        // Only a new or changed name is held to the cap; one already stored
        // over it must not block saving anything else about the tracker.
        let changed = self
            .with_trackers(|t| t.get_tracker(tracker.id))
            .map_or(true, |s| s.name.trim() != tracker.name);
        if changed {
            tracker.check()?;
        }
        if tracker.name.is_empty() {
            return Err(Error::Invalid("a tracker needs a name".into()));
        }
        tracker.touch();
        let id = tracker.id;
        self.with_trackers(|t| t.put_tracker(&tracker))?;
        self.wrote(RecordKind::Tracker, id);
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
        refuse_derived(&a)?;
        refuse_derived(&b)?;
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
        let _ = access;
        let stored = self.with_trackers(|t| t.list_readings(query))?;
        let derived = self.derived_days(query, None)?;
        if derived.is_empty() {
            return Ok(stored);
        }
        let mut all = stored;
        all.extend(derived.iter().map(derived_reading));
        Ok(query.apply(all))
    }

    pub fn reading(&self, access: &Access, id: ReadingId) -> Result<Reading> {
        let _ = access;
        self.with_trackers(|t| t.get_reading(id))
    }

    /// One row per tracker per day. What every chart is built from, and so
    /// where a derived tracker's numbers join everyone else's.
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
        let _ = access;
        let mut days = self.with_trackers(|t| t.tracker_days(query))?;
        let derived = self.derived_days(query, trackers)?;
        if !derived.is_empty() {
            days.extend(derived);
            days.sort_by_key(|d| (d.date, d.tracker_id));
        }
        Ok(days)
    }

    /// Every target of every given goal, measured over its current period,
    /// one line per target.
    ///
    /// One `tracker_days` query, reaching back to the start of the longest
    /// period any target asks about, rather than one per target. Weeks start
    /// on Monday; see [`Period::start_of`](crate::tracker::Period::start_of).
    pub fn goal_targets_progress(
        &self,
        access: &Access,
        goals: &[Goal],
        today: Date,
    ) -> Result<Vec<TargetLine>> {
        let all = self.trackers(access)?;
        let mut chosen: Vec<(&Goal, &Tracker, &GoalTarget)> = Vec::new();
        let mut tracker_ids: Vec<TrackerId> = Vec::new();
        for goal in goals {
            for target in &goal.targets {
                let Some(tracker) = all.iter().find(|t| t.id == target.metric) else { continue };
                chosen.push((goal, tracker, target));
                if !tracker_ids.contains(&target.metric) {
                    tracker_ids.push(target.metric);
                }
            }
        }
        let Some(from) = chosen.iter().map(|(_, _, g)| g.target.per.start_of(today)).min() else {
            return Ok(Vec::new());
        };
        let query = ReadingQuery { tracker_ids, ..ReadingQuery::between(from, today) };
        let days = self.tracker_days_among(access, &query, Some(&all))?;
        Ok(chosen
            .into_iter()
            .map(|(goal, tracker, target)| TargetLine {
                goal_id: goal.id,
                goal_title: goal.title.clone(),
                tracker: tracker.clone(),
                target: target.target,
                karma: target.karma,
                progress: tracker.progress(&target.target, &days, today),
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
    fn derived_days(
        &self,
        query: &ReadingQuery,
        known: Option<&[Tracker]>,
    ) -> Result<Vec<TrackerDay>> {
        if query.recorded_only
            || query.journal_id.is_some()
            || query.entry_id.is_some()
            || query.timed_only
        {
            return Ok(Vec::new());
        }
        let listed;
        let all = match known {
            Some(trackers) => trackers,
            None => {
                listed = self.trackers(&Access::everything())?;
                &listed
            }
        };
        let derived: Vec<Tracker> = all
            .iter()
            .filter(|t| !t.is_manual())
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
        let done: Vec<&Tracker> =
            derived.iter().filter(|t| t.source == TrackerSource::TasksDone).collect();
        if !done.is_empty() && self.supports_tasks() {
            out.extend(self.tasks_done_days(&done, window)?);
        }
        Ok(out)
    }

    /// Workouts per day, for each tracker's own activity (or every one):
    /// how many, their minutes, or their kilometres, on the day each started
    /// in this vault's time zone. Hidden workouts never count, and a day with
    /// nothing has no row. Reaches back nearly as far as Health will read: a
    /// day short of it, because Health measures the span in hours and a clock
    /// change can make a span of days an hour longer than its days.
    fn workout_days(
        &self,
        trackers: &[&Tracker],
        window: PurposeWindow,
    ) -> Result<Vec<TrackerDay>> {
        let tz = self.zone();
        let today = jiff::Timestamp::now().to_zoned(tz.clone()).date();
        let to = window.to.min(today);
        let from = window.from.max(
            to.checked_sub(jiff::Span::new().days(crate::health::MAX_RANGE_DAYS - 2)).unwrap_or(to),
        );
        if from > to {
            return Ok(Vec::new());
        }
        let (Ok(start), Ok(end)) =
            (from.to_zoned(tz.clone()), to.tomorrow().and_then(|d| d.to_zoned(tz.clone())))
        else {
            return Ok(Vec::new());
        };
        let workouts = self.list_workouts(start.timestamp(), end.timestamp())?;
        let mut out = Vec::new();
        for tracker in trackers {
            let TrackerSource::Workouts { activity, measure } = &tracker.source else { continue };
            let mut by_day: BTreeMap<Date, f64> = BTreeMap::new();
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
                *by_day.entry(day).or_default() += value;
            }
            out.extend(
                by_day
                    .into_iter()
                    .filter(|(_, v)| *v > 0.0)
                    .map(|(date, v)| derived_day(tracker.id, date, v)),
            );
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
    Err(Error::Invalid(format!(
        "\u{201c}{}\u{201d} is worked out from what the vault already records, and cannot be \
         recorded by hand",
        tracker.name
    )))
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
