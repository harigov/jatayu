//! What a stretch of time holds and held, counted by code: what a plan has to
//! fit, and what a look back starts from. See `docs/plans/planning.md`.
//!
//! A language model reads the answer, so it is kept small: hours to one
//! decimal, lists cut at [`MAX_LISTED`], and nothing said about what is not
//! there. A part of the vault that cannot be read is named in `missing`
//! rather than counted as empty, because an unread calendar must never look
//! like a free week.

use jatayu_core::measure::{Access, CountedTarget};
use std::collections::{BTreeMap, HashMap, HashSet};

use jiff::civil::{Date, Time, time};
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};
use serde::Serialize;
use serde_json::Value;

use crate::brief::{events_on, free_stretches, own_addresses};
use jatayu_core::brief::{BriefBlock, BriefEvent};
use jatayu_core::error::Result;
use jatayu_core::id::{GoalId, ProjectId, TaskId};
use jatayu_core::plan::Attention;
use jatayu_core::purpose::{Goal, GoalStatus, Purpose};
use jatayu_core::store::calendars::EventQuery;
use jatayu_core::store::purpose::{GoalQuery, PurposeWindow};
use jatayu_core::store::tasks::{BlockQuery, TaskQuery};
use jatayu_core::task::{Project, ProjectStatus, Task, TaskStatus, TimeBlock};
use jatayu_core::tracker::{Standing, Tracker};
use jatayu_core::vault::Vault;
use jatayu_core::zone::zone_of;

/// Most items any one list carries; the rest are only counted.
const MAX_LISTED: usize = 15;

/// The longest window answered day by day; a longer one is answered by week.
const MAX_DAILY_DAYS: i64 = 14;

/// Past this many days, events are not read for every day of the window.
const MAX_EVENT_DAYS: i64 = 100;

/// How far into a window longer than [`MAX_EVENT_DAYS`] events are counted:
/// thirteen weeks, a quarter.
const COUNTED_DAYS: i64 = 13 * 7;

/// A to-do put off this often is stuck, and worth raising.
const STUCK_DEFERRALS: u32 = 3;

/// The same day the briefs count free time in: eight to eight.
const DAY_STARTS: Time = time(8, 0, 0, 0);
const DAY_ENDS: Time = time(20, 0, 0, 0);

#[derive(Serialize)]
struct Numbers {
    from: Date,
    to: Date,
    today: Date,
    #[serde(skip_serializing_if = "Option::is_none")]
    ahead: Option<Ahead>,
    #[serde(skip_serializing_if = "Option::is_none")]
    so_far: Option<SoFar>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    missing: Vec<&'static str>,
}

/// A list cut to [`MAX_LISTED`], still saying how long it was.
#[derive(Serialize)]
struct Capped<T> {
    count: usize,
    items: Vec<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    more: Option<usize>,
}

fn capped<T>(mut items: Vec<T>) -> Option<Capped<T>> {
    let count = items.len();
    if count == 0 {
        return None;
    }
    items.truncate(MAX_LISTED);
    let more = (count > MAX_LISTED).then(|| count - MAX_LISTED);
    Some(Capped { count, items, more })
}

/// What one day, or several added together, has room for, in minutes. `None`
/// is a figure that could not be worked out, which is not the same as none.
#[derive(Clone, Copy, Default)]
struct Room {
    busy: Option<i64>,
    set_aside: Option<i64>,
    free: Option<i64>,
    longest_free: Option<i64>,
}

impl Room {
    fn add(&mut self, day: Room) {
        let sum = |a: Option<i64>, b: Option<i64>| b.map(|b| a.unwrap_or(0) + b).or(a);
        self.busy = sum(self.busy, day.busy);
        self.set_aside = sum(self.set_aside, day.set_aside);
        self.free = sum(self.free, day.free);
        self.longest_free = self.longest_free.max(day.longest_free);
    }

    fn hours(self) -> RoomHours {
        RoomHours {
            busy_hours: self.busy.map(hours),
            set_aside_hours: self.set_aside.map(hours),
            free_hours: self.free.map(hours),
            longest_free_hours: self.longest_free.map(hours),
        }
    }
}

#[derive(Serialize)]
struct RoomHours {
    #[serde(skip_serializing_if = "Option::is_none")]
    busy_hours: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    set_aside_hours: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    free_hours: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    longest_free_hours: Option<f64>,
}

#[derive(Serialize)]
struct Day {
    date: Date,
    weekday: String,
    #[serde(flatten)]
    room: RoomHours,
}

#[derive(Serialize)]
struct Week {
    /// The Monday, also for a week the window only has part of.
    week_of: Date,
    #[serde(flatten)]
    room: RoomHours,
}

#[derive(Serialize)]
struct AllDay {
    title: String,
    from: Date,
    to: Date,
}

#[derive(Serialize)]
struct Todo {
    id: TaskId,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    due: Option<Date>,
    #[serde(skip_serializing_if = "Option::is_none")]
    estimate_minutes: Option<u32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    time_sensitive: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    project: Option<String>,
}

#[derive(Serialize)]
struct PutOff {
    id: TaskId,
    title: String,
    times: usize,
}

#[derive(Serialize)]
struct ProjectRow {
    id: ProjectId,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    due: Option<Date>,
}

#[derive(Serialize)]
struct GoalAhead {
    id: GoalId,
    title: String,
    attention: Attention,
    #[serde(skip_serializing_if = "Option::is_none")]
    horizon: Option<Date>,
    #[serde(skip_serializing_if = "Option::is_none")]
    set_aside_hours: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sessions_planned: Option<usize>,
}

#[derive(Serialize)]
struct Ahead {
    from: Date,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    days: Vec<Day>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    weeks: Vec<Week>,
    #[serde(flatten)]
    total: RoomHours,
    #[serde(skip_serializing_if = "Option::is_none")]
    all_day: Option<Capped<AllDay>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    due: Option<Capped<Todo>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    due_estimated_hours: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    due_without_estimate: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    overdue: Option<Capped<Todo>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    put_off: Option<Capped<Todo>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    projects_due: Option<Capped<ProjectRow>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    projects_idle: Option<Capped<ProjectRow>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    goals: Option<Capped<GoalAhead>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

#[derive(Serialize)]
struct Sessions {
    done: usize,
    planned: usize,
}

#[derive(Serialize)]
struct GoalRow {
    id: GoalId,
    title: String,
}

#[derive(Serialize)]
struct AreaHours {
    area: String,
    hours: f64,
    planned_hours: f64,
}

#[derive(Serialize)]
struct GoalHours {
    id: GoalId,
    title: String,
    hours: f64,
    planned_hours: f64,
}

#[derive(Serialize)]
struct TargetRow {
    goal_id: GoalId,
    goal: String,
    tracker_id: String,
    metric: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    unit: String,
    per: &'static str,
    /// The target's own period, which need not be the one asked about.
    from: Date,
    to: Date,
    /// The median, or whatever the measure's own is, for a measured tracker;
    /// absent, with `standing`, when nothing was measured.
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<f64>,
    /// How many meetings a measured value is made of.
    #[serde(skip_serializing_if = "Option::is_none")]
    meetings: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    standing: Option<Standing>,
}

#[derive(Serialize)]
struct SoFar {
    /// The last day looked back over.
    to: Date,
    #[serde(skip_serializing_if = "Option::is_none")]
    finished: Option<Capped<Todo>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    slipped: Option<Capped<Todo>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    put_off_in_window: Option<Capped<PutOff>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sessions: Option<Sessions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    goals_finished: Option<Capped<GoalRow>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    projects_finished: Option<Capped<ProjectRow>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hours_by_area: Option<Capped<AreaHours>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hours_by_goal: Option<Capped<GoalHours>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    targets: Option<Capped<TargetRow>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    busy_hours: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<&'static str>,
}

/// What both halves read, loaded once.
#[derive(Default)]
struct Records {
    /// The person's own, sessions included: the assistant's are not theirs.
    tasks: Vec<Task>,
    projects: Vec<Project>,
    goals: Vec<Goal>,
}

impl Records {
    fn todo(&self, t: &Task) -> Todo {
        Todo {
            id: t.id,
            title: clean(&t.title),
            due: t.due_date,
            estimate_minutes: t.estimate_minutes,
            time_sensitive: t.time_sensitive,
            project: t
                .project_id
                .and_then(|id| self.projects.iter().find(|p| p.id == id))
                .map(|p| clean(&p.name)),
        }
    }

    /// To-dos proper: a plan's sessions belong to their goal, not a backlog.
    fn todos(&self) -> impl Iterator<Item = &Task> {
        self.tasks.iter().filter(|t| !t.is_session())
    }

    fn sessions(&self, from: Date, to: Date) -> impl Iterator<Item = &Task> {
        self.tasks.iter().filter(move |t| {
            t.is_session()
                && t.status != TaskStatus::Cancelled
                && t.due_date.is_some_and(|d| d >= from && d <= to)
        })
    }
}

/// The numbers for `from..=to`, both inclusive, as the `period_numbers` tool
/// answers with them. A goal measured by a tracker that `shown` says no to is
/// left out: some callers may not see what a tracker reads.
pub fn numbers(
    vault: &Vault,
    from: Date,
    to: Date,
    tz: &str,
    shown: &dyn Fn(&Tracker) -> bool,
) -> Result<Value> {
    numbers_at(vault, from, to, tz, Timestamp::now(), shown)
}

/// [`numbers`] as of `now`, which decides what is ahead and what has been.
pub fn numbers_at(
    vault: &Vault,
    from: Date,
    to: Date,
    tz: &str,
    now: Timestamp,
    shown: &dyn Fn(&Tracker) -> bool,
) -> Result<Value> {
    let zone = zone_of(tz);
    let today = now.to_zoned(zone.clone()).date();
    let mut missing = Vec::new();

    let calendars = vault.supports_calendars();
    if calendars {
        // The day-by-day read answers nothing when it fails, which would
        // count as a free day, so a calendar that cannot be read fails here.
        vault.events(&EventQuery {
            from: Some(from),
            to: Some(to),
            limit: Some(1),
            ..Default::default()
        })?;
    } else {
        missing.push("calendars");
    }
    let tasks = vault.supports_tasks();
    if !tasks {
        missing.push("tasks");
    }
    let purpose = vault.supports_purpose();
    if !purpose {
        missing.push("goals");
    }

    let mut records = Records::default();
    if tasks {
        records.tasks = vault.tasks(&TaskQuery::default())?;
        records.tasks.retain(|t| t.assignee.is_owner());
        records.projects = vault.projects()?;
    }
    if purpose {
        records.goals = vault.goals(&GoalQuery::default())?;
    }

    let own = if calendars { own_addresses(vault) } else { HashSet::new() };
    let reader = Reader { vault, zone, now, today, calendars, tasks, own, shown };
    let ahead = if to >= today { Some(reader.ahead(&records, today.max(from), to)?) } else { None };
    let so_far = if from <= today {
        Some(reader.so_far(&records, from, today.min(to), &mut missing)?)
    } else {
        None
    };

    Ok(serde_json::to_value(Numbers { from, to, today, ahead, so_far, missing })?)
}

struct Reader<'a> {
    vault: &'a Vault,
    zone: TimeZone,
    now: Timestamp,
    today: Date,
    calendars: bool,
    tasks: bool,
    own: HashSet<String>,
    shown: &'a dyn Fn(&Tracker) -> bool,
}

impl Reader<'_> {
    fn at(&self, day: Date, at: Time) -> Option<Timestamp> {
        day.to_datetime(at).to_zoned(self.zone.clone()).ok().map(|z| z.timestamp())
    }

    /// Eight to eight on `day`.
    fn working_day(&self, day: Date) -> Option<(Timestamp, Timestamp)> {
        Some((self.at(day, DAY_STARTS)?, self.at(day, DAY_ENDS)?))
    }

    /// The room left on `day`, which on today starts from now.
    fn room(&self, day: Date, events: &[BriefEvent], blocks: &[TimeBlock]) -> Room {
        let Some((opens, closes)) = self.working_day(day) else { return Room::default() };
        let lo = if day == self.today { opens.max(self.now).min(closes) } else { opens };
        let busy: Vec<_> = busy_spans(events).collect();
        let blocks: Vec<BriefBlock> = blocks
            .iter()
            .filter(|b| !b.all_day && b.start < closes && b.end > opens)
            .map(|b| BriefBlock {
                title: String::new(),
                start: b.start,
                end: b.end,
                purpose: String::new(),
            })
            .collect();
        let busy_minutes = union_minutes(busy.clone(), lo, closes);
        let both = busy.into_iter().chain(blocks.iter().map(|b| (b.start, b.end))).collect();
        // Free time takes both the calendar and the blocks: without either
        // it would be overstated.
        let free: Option<Vec<i64>> = (self.calendars && self.tasks).then(|| {
            free_stretches(events, &blocks, day, &self.zone, self.now)
                .iter()
                .map(|s| i64::from(s.minutes))
                .collect()
        });
        Room {
            busy: self.calendars.then_some(busy_minutes),
            set_aside: self.tasks.then(|| union_minutes(both, lo, closes) - busy_minutes),
            free: free.as_ref().map(|f| f.iter().sum()),
            longest_free: free.as_ref().map(|f| f.iter().copied().max().unwrap_or(0)),
        }
    }

    fn events(&self, day: Date) -> Vec<BriefEvent> {
        if self.calendars { events_on(self.vault, day, &self.own, &self.zone) } else { Vec::new() }
    }

    fn ahead(&self, records: &Records, from: Date, to: Date) -> Result<Ahead> {
        let length = days_between(from, to);
        let counted_to =
            if length > MAX_EVENT_DAYS { add_days(from, COUNTED_DAYS - 1) } else { to };
        let note = (counted_to < to).then(|| {
            format!("Hours and all-day events are counted for {from} to {counted_to} only.")
        });
        // A block is filed under a day in its own zone, which can be a day
        // either side of theirs.
        let blocks = if self.tasks {
            self.vault.blocks(&BlockQuery::between(add_days(from, -1), add_days(to, 1)))?
        } else {
            Vec::new()
        };

        let daily = length <= MAX_DAILY_DAYS;
        let mut days = Vec::new();
        let mut weeks: Vec<(Date, Room)> = Vec::new();
        let mut total = Room::default();
        // Each all-day event once, over the days of the window it covers.
        let mut all_day: BTreeMap<String, AllDay> = BTreeMap::new();
        let mut day = from;
        while day <= counted_to {
            let events = self.events(day);
            for e in events.iter().filter(|e| e.all_day) {
                all_day
                    .entry(e.id.to_string())
                    .and_modify(|held| held.to = day)
                    .or_insert_with(|| AllDay { title: e.title.clone(), from: day, to: day });
            }
            let room = self.room(day, &events, &blocks);
            total.add(room);
            if daily {
                days.push(Day {
                    date: day,
                    weekday: day.strftime("%a").to_string(),
                    room: room.hours(),
                });
            } else {
                let monday = add_days(day, -i64::from(day.weekday().to_monday_zero_offset()));
                match weeks.last_mut() {
                    Some((held, sum)) if *held == monday => sum.add(room),
                    _ => weeks.push((monday, room)),
                }
            }
            let Ok(next) = day.tomorrow() else { break };
            day = next;
        }
        let mut all_day: Vec<AllDay> = all_day.into_values().collect();
        all_day.sort_by(|a, b| (a.from, &a.title).cmp(&(b.from, &b.title)));

        let open: Vec<&Task> = records.todos().filter(|t| t.status.is_open()).collect();
        let mut due: Vec<&Task> = open
            .iter()
            .copied()
            .filter(|t| t.due_date.is_some_and(|d| d >= from && d <= to))
            .collect();
        due.sort_by_key(|t| (t.due_date, !t.time_sensitive));
        let estimated: i64 = due.iter().filter_map(|t| t.estimate_minutes).map(i64::from).sum();
        let unestimated = due.iter().filter(|t| t.estimate_minutes.is_none()).count();
        let mut overdue: Vec<&Task> =
            open.iter().copied().filter(|t| t.due_date.is_some_and(|d| d < self.today)).collect();
        overdue.sort_by_key(|t| (!t.time_sensitive, t.due_date));
        let mut put_off: Vec<&Task> =
            open.iter().copied().filter(|t| t.deferrals >= STUCK_DEFERRALS).collect();
        put_off.sort_by_key(|t| std::cmp::Reverse(t.deferrals));
        let listed =
            |tasks: Vec<&Task>| capped(tasks.into_iter().map(|t| records.todo(t)).collect());

        let dated: HashSet<ProjectId> =
            open.iter().filter(|t| t.due_date.is_some()).filter_map(|t| t.project_id).collect();
        let row = |p: &Project| ProjectRow { id: p.id, name: clean(&p.name), due: p.due_date };
        let mut projects_due: Vec<&Project> = records
            .projects
            .iter()
            .filter(|p| p.status.is_open() && p.due_date.is_some_and(|d| d >= from && d <= to))
            .collect();
        projects_due.sort_by_key(|p| p.due_date);
        let projects_idle = records
            .projects
            .iter()
            .filter(|p| p.status == ProjectStatus::Active && !dated.contains(&p.id))
            .map(row)
            .collect();

        Ok(Ahead {
            from,
            days,
            weeks: weeks
                .into_iter()
                .map(|(week_of, room)| Week { week_of, room: room.hours() })
                .collect(),
            total: total.hours(),
            all_day: capped(all_day),
            due_estimated_hours: (estimated > 0).then(|| hours(estimated)),
            due_without_estimate: (unestimated > 0).then_some(unestimated),
            due: listed(due),
            overdue: listed(overdue),
            put_off: listed(put_off),
            projects_due: capped(projects_due.into_iter().map(row).collect()),
            projects_idle: capped(projects_idle),
            goals: self.goals_ahead(records, &blocks, from, to),
            note,
        })
    }

    /// The goals being actively gone after, and what the window holds for
    /// each.
    fn goals_ahead(
        &self,
        records: &Records,
        blocks: &[TimeBlock],
        from: Date,
        to: Date,
    ) -> Option<Capped<GoalAhead>> {
        let tasks: HashMap<TaskId, &Task> = records.tasks.iter().map(|t| (t.id, t)).collect();
        let projects: HashMap<ProjectId, Purpose> =
            records.projects.iter().filter_map(|p| Some((p.id, p.purpose?))).collect();
        let of_project =
            |id: Option<ProjectId>| id.and_then(|id| projects.get(&id)).and_then(Purpose::goal_id);
        let of_task = |t: &Task| match (t.purpose, &t.session) {
            (Some(purpose), _) => purpose.goal_id(),
            (None, Some(session)) => Some(session.goal_id),
            (None, None) => of_project(t.project_id),
        };

        let mut spans: HashMap<GoalId, Vec<(Timestamp, Timestamp)>> = HashMap::new();
        let mut blocked: HashSet<TaskId> = HashSet::new();
        for block in blocks {
            let task = block.subject.task_id();
            blocked.extend(task);
            let day = block.start.to_zoned(self.zone.clone()).date();
            // Work already done is not time still ahead.
            let finished = task.and_then(|id| tasks.get(&id)).is_some_and(|t| !t.status.is_open());
            if block.all_day || day < from || day > to || finished {
                continue;
            }
            let goal = match (block.purpose, task) {
                (Some(purpose), _) => purpose.goal_id(),
                (None, Some(id)) => tasks.get(&id).and_then(|t| of_task(t)),
                (None, None) => of_project(block.subject.project_id()),
            };
            if let Some(goal) = goal {
                spans.entry(goal).or_default().push((block.start, block.end));
            }
        }

        let rows = records
            .goals
            .iter()
            .filter(|g| g.status == GoalStatus::Active && !g.attention.is_quiet())
            .map(|g| {
                let held = spans.remove(&g.id).unwrap_or_default();
                let mut minutes = union_minutes(held, self.now, Timestamp::MAX);
                let mut planned = 0;
                for session in records.sessions(from, to).filter(|t| t.status.is_open()) {
                    if session.session.as_ref().is_some_and(|s| s.goal_id == g.id) {
                        planned += 1;
                        // A session with a time has a block, counted above.
                        if !blocked.contains(&session.id) {
                            minutes += i64::from(session.estimate_minutes.unwrap_or(0));
                        }
                    }
                }
                GoalAhead {
                    id: g.id,
                    title: clean(&g.title),
                    attention: g.attention,
                    horizon: g.horizon,
                    set_aside_hours: self.tasks.then(|| hours(minutes)),
                    sessions_planned: (planned > 0).then_some(planned),
                }
            })
            .collect();
        capped(rows)
    }

    fn so_far(
        &self,
        records: &Records,
        from: Date,
        to: Date,
        missing: &mut Vec<&'static str>,
    ) -> Result<SoFar> {
        let within = |d: Date| d >= from && d <= to;
        let day_of = |at: Timestamp| at.to_zoned(self.zone.clone()).date();

        let mut finished: Vec<&Task> = records
            .todos()
            .filter(|t| t.status == TaskStatus::Done)
            .filter(|t| t.completed_at.is_some_and(|at| within(day_of(at))))
            .collect();
        finished.sort_by_key(|t| t.completed_at);
        // What is due today is still ahead of them, not slipped.
        let mut slipped: Vec<&Task> = records
            .todos()
            .filter(|t| t.status.is_open())
            .filter(|t| t.due_date.is_some_and(|d| within(d) && d < self.today))
            .collect();
        slipped.sort_by_key(|t| t.due_date);
        let mut put_off: Vec<PutOff> = records
            .todos()
            .filter_map(|t| {
                let times = t.deferred_from.iter().filter(|d| within(**d)).count();
                (times > 0).then(|| PutOff { id: t.id, title: clean(&t.title), times })
            })
            .collect();
        put_off.sort_by_key(|p| std::cmp::Reverse(p.times));
        let listed =
            |tasks: Vec<&Task>| capped(tasks.into_iter().map(|t| records.todo(t)).collect());

        let planned = records.sessions(from, to).count();
        let done = records.sessions(from, to).filter(|t| t.status == TaskStatus::Done).count();

        let goals_finished = records
            .goals
            .iter()
            .filter(|g| g.status == GoalStatus::Done)
            .filter(|g| g.completed_at.is_some_and(|at| within(day_of(at))))
            .map(|g| GoalRow { id: g.id, title: clean(&g.title) })
            .collect();
        let projects_finished = records
            .projects
            .iter()
            .filter(|p| p.completed_at.is_some_and(|at| within(day_of(at))))
            .map(|p| ProjectRow { id: p.id, name: clean(&p.name), due: p.due_date })
            .collect();

        let mut out = SoFar {
            to,
            finished: listed(finished),
            slipped: listed(slipped),
            put_off_in_window: capped(put_off),
            sessions: (planned > 0).then_some(Sessions { done, planned }),
            goals_finished: capped(goals_finished),
            projects_finished: capped(projects_finished),
            hours_by_area: None,
            hours_by_goal: None,
            targets: None,
            busy_hours: None,
            note: None,
        };

        if self.vault.supports_purpose() {
            self.hours_by(records, PurposeWindow::new(from, to), &mut out)?;
        }

        let pursued: Vec<Goal> = records
            .goals
            .iter()
            .filter(|g| g.status == GoalStatus::Active && !g.targets.is_empty())
            .cloned()
            .collect();
        if !self.vault.supports_trackers() {
            missing.push("trackers");
        } else if !pursued.is_empty() {
            // As of the last day looked at, so a finished period reads as it
            // ended.
            let rows = self
                .vault
                .target_lines(&Access::everything().unprompted(), &pursued, to)?
                .into_iter()
                .filter(|c| (self.shown)(&c.line.tracker))
                .map(|CountedTarget { line, points }| TargetRow {
                    goal_id: line.goal_id,
                    goal: clean(&line.goal_title),
                    tracker_id: line.tracker.id.to_string(),
                    metric: clean(&line.tracker.name),
                    unit: line.tracker.unit,
                    per: line.target.per.as_str(),
                    from: line.progress.from,
                    to: line.progress.to,
                    value: (points != Some(0)).then(|| one_decimal(line.progress.value)),
                    meetings: points,
                    min: line.target.min,
                    max: line.target.max,
                    standing: (points != Some(0)).then_some(line.progress.standing),
                })
                .collect();
            out.targets = capped(rows);
        }

        if self.calendars && days_between(from, to) > MAX_EVENT_DAYS {
            out.note = Some(
                "Hours in meetings are not counted for a stretch this long. Ask for a month or a \
                 quarter for those.",
            );
        } else if self.calendars {
            let mut minutes = 0;
            let mut day = from;
            while day <= to {
                if let Some((opens, closes)) = self.working_day(day) {
                    // The rest of today is counted as ahead.
                    let closes = if day == self.today { closes.min(self.now) } else { closes };
                    let spans = busy_spans(&self.events(day)).collect();
                    minutes += union_minutes(spans, opens, closes);
                }
                let Ok(next) = day.tomorrow() else { break };
                day = next;
            }
            out.busy_hours = (minutes > 0).then(|| hours(minutes));
        }
        Ok(out)
    }

    /// Where the time went, from the same report `time_by_area` reads.
    fn hours_by(&self, records: &Records, window: PurposeWindow, out: &mut SoFar) -> Result<()> {
        let areas = self.vault.areas()?;
        let mut by_area: BTreeMap<String, (u64, u64)> = BTreeMap::new();
        let mut by_goal = Vec::new();
        for entry in self.vault.time_by_purpose(window)? {
            let goal = entry
                .purpose
                .and_then(|p| p.goal_id())
                .and_then(|id| records.goals.iter().find(|g| g.id == id));
            let area = match entry.purpose {
                Some(Purpose::Area { id }) => Some(id),
                _ => goal.map(|g| g.area_id),
            };
            let name = area
                .and_then(|id| areas.iter().find(|a| a.id == id))
                .map_or_else(|| "not filed".to_string(), |a| clean(&a.name));
            let slot = by_area.entry(name).or_default();
            slot.0 += entry.actual_minutes;
            slot.1 += entry.planned_minutes;
            if let Some(goal) = goal {
                by_goal.push(GoalHours {
                    id: goal.id,
                    title: clean(&goal.title),
                    hours: hours(entry.actual_minutes as i64),
                    planned_hours: hours(entry.planned_minutes as i64),
                });
            }
        }
        by_goal.sort_by(|a, b| {
            b.hours.total_cmp(&a.hours).then(b.planned_hours.total_cmp(&a.planned_hours))
        });
        let mut by_area: Vec<AreaHours> = by_area
            .into_iter()
            .filter(|(_, (actual, planned))| actual + planned > 0)
            .map(|(area, (actual, planned))| AreaHours {
                area,
                hours: hours(actual as i64),
                planned_hours: hours(planned as i64),
            })
            .collect();
        by_area.sort_by(|a, b| {
            b.hours.total_cmp(&a.hours).then(b.planned_hours.total_cmp(&a.planned_hours))
        });
        out.hours_by_area = capped(by_area);
        out.hours_by_goal = capped(by_goal);
        Ok(())
    }
}

/// The timed events that hold time.
fn busy_spans(events: &[BriefEvent]) -> impl Iterator<Item = (Timestamp, Timestamp)> + '_ {
    events.iter().filter(|e| !e.all_day && e.busy).map(|e| (e.start, e.end))
}

/// Minutes covered by `spans` between `lo` and `hi`, overlaps counted once.
fn union_minutes(mut spans: Vec<(Timestamp, Timestamp)>, lo: Timestamp, hi: Timestamp) -> i64 {
    spans.sort();
    let mut seconds = 0;
    let mut cursor = lo;
    for (start, end) in spans {
        let start = start.max(cursor);
        let end = end.min(hi);
        if end > start {
            seconds += end.as_second() - start.as_second();
            cursor = end;
        }
    }
    seconds / 60
}

/// Days from `from` to `to`, both counted.
fn days_between(from: Date, to: Date) -> i64 {
    let mut count = 0;
    let mut day = from;
    while day <= to {
        count += 1;
        let Ok(next) = day.tomorrow() else { break };
        day = next;
    }
    count
}

fn add_days(day: Date, n: i64) -> Date {
    day.checked_add(Span::new().days(n)).unwrap_or(day)
}

fn one_decimal(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn hours(minutes: i64) -> f64 {
    one_decimal(minutes as f64 / 60.0)
}

/// Titles can be a stranger's words, from an invitation or a message.
fn clean(text: &str) -> String {
    jatayu_core::hidden::strip_hidden(text).into_owned()
}
