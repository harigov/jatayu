//! Goals with plans: the attention dial, plan prose and facts, reviews,
//! sessions written from a plan, the watchdog and the digest a dream reads.

use std::collections::{HashMap, HashSet};

use jiff::civil::{Date, Time};

use super::Vault;
use crate::error::{Error, Result};
use crate::filing::{FilingMark, FilingOutcome};
use crate::id::{GoalId, ProjectId, TaskId};
use crate::measure::{Access, CountedTarget, measured_words};
use crate::plan::{
    Attention, ExperimentStatus, FactChange, FactEdit, MAX_FACT_KEY_CHARS, MAX_FACT_LOG,
    MAX_FACT_VALUE_CHARS, MAX_FACTS, MAX_GUARDRAILS_CHARS, MAX_PLAN_CHARS, MAX_PLAN_VERSIONS, Plan,
    PlanEdit, PlanFact, PlanVersion, PlannedSessions, SessionPlan,
};
use crate::purpose::{
    Forecast, Goal, GoalProgress, GoalReview, MAX_GOAL_REVIEWS, MAX_REVIEW_CHARS, MeasureLine,
    Purpose,
};
use crate::record::RecordKind;
use crate::store::purpose::GoalQuery;
use crate::store::tasks::{BlockQuery, TaskQuery};
use crate::store::trackers::ReadingQuery;
use crate::task::{BlockSubject, Pins, Session, Task, TaskOrigin, TaskStatus, TimeBlock};
use crate::timestamped::Timestamped;
use crate::tracker::{Period, Standing, Target, TargetProgress, Tracker};

/// The most characters one goal takes in a digest.
const DIGEST_GOAL_CHARS: usize = 1_500;

impl Vault {
    /// Saves a goal with its server-kept fields as given, which
    /// [`Vault::save_goal`] never does.
    fn put_goal_as_given(&self, mut goal: Goal) -> Result<Goal> {
        goal.touch();
        self.with_domain(super::session::Domain::Purpose, |s| {
            s.purpose().map(|p| p.put_goal(&goal))
        })?;
        self.wrote(RecordKind::Goal, goal.id);
        self.goal(goal.id)
    }

    /// Sets how much the assistant does for a goal: see
    /// [`crate::plan::Attention`]. Refused on a goal that is done or dropped
    /// unless `attention` is Quiet.
    pub fn set_attention(&self, id: GoalId, attention: Attention) -> Result<Goal> {
        self.writable()?;
        let mut goal = self.goal(id)?;
        if !goal.status.is_open() && !attention.is_quiet() {
            return Err(Error::Invalid(format!(
                "\u{201c}{}\u{201d} is {}, so Jatayu can’t take it on",
                goal.title,
                goal.status.as_str()
            )));
        }
        goal.attention = attention;
        self.put_goal_as_given(goal)
    }

    /// Writes a goal's plan prose and/or guardrails, keeping the plan as it
    /// was in its versions with `edit.reason`. Makes the plan when the goal
    /// has none.
    pub fn write_plan(&self, id: GoalId, edit: PlanEdit, today: Date) -> Result<Goal> {
        self.writable()?;
        if edit.prose.is_none() && edit.guardrails.is_none() && edit.skill_id.is_none() {
            return Err(Error::Invalid("a plan edit needs some prose or guardrails".into()));
        }
        let mut goal = self.goal(id)?;
        let had_plan = goal.plan.is_some();
        let mut plan = goal.plan.take().unwrap_or_default();
        let old_prose = plan.prose.clone();
        let old_guardrails = plan.guardrails.clone();
        if let Some(prose) = edit.prose {
            plan.prose = prose.trim().to_string();
        }
        if let Some(guardrails) = edit.guardrails {
            plan.guardrails = guardrails.trim().to_string();
        }
        if let Some(skill) = edit.skill_id {
            plan.skill_id = Some(skill);
        }
        let prose_chars = plan.prose.chars().count();
        if prose_chars > MAX_PLAN_CHARS {
            return Err(Error::Invalid(format!(
                "a plan is at most {MAX_PLAN_CHARS} characters; this one is {prose_chars}. Keep \
                 what matters now and leave the rest out."
            )));
        }
        let guard_chars = plan.guardrails.chars().count();
        if guard_chars > MAX_GUARDRAILS_CHARS {
            return Err(Error::Invalid(format!(
                "a plan’s guardrails are at most {MAX_GUARDRAILS_CHARS} characters; these are \
                 {guard_chars}"
            )));
        }
        if plan.prose.trim().is_empty()
            && plan.guardrails.trim().is_empty()
            && plan.facts.is_empty()
        {
            return Err(Error::Invalid("a plan needs some words".into()));
        }
        if (plan.prose != old_prose || plan.guardrails != old_guardrails) && had_plan {
            plan.versions.push(PlanVersion {
                on: today,
                prose: old_prose,
                guardrails: old_guardrails,
                reason: edit.reason.trim().to_string(),
            });
            let extra = plan.versions.len().saturating_sub(MAX_PLAN_VERSIONS);
            if extra > 0 {
                plan.versions.drain(..extra);
            }
        }
        goal.plan = Some(plan);
        self.put_goal_as_given(goal)
    }

    /// Sets or removes plan facts ("working weight: squat 140 kg"), logging
    /// each change in the plan's fact log with `reason`. Not a new version.
    pub fn set_plan_facts(
        &self,
        id: GoalId,
        facts: Vec<FactEdit>,
        reason: &str,
        today: Date,
    ) -> Result<Goal> {
        self.writable()?;
        let mut goal = self.goal(id)?;
        let had_plan = goal.plan.is_some();
        let mut plan = goal.plan.take().unwrap_or_default();
        let reason = reason.trim().to_string();
        let mut changed = false;
        for edit in facts {
            let key = edit.key.trim().to_string();
            if key.is_empty() {
                return Err(Error::Invalid("a plan fact needs a key".into()));
            }
            if key.chars().count() > MAX_FACT_KEY_CHARS {
                return Err(Error::Invalid(format!(
                    "a plan fact’s key is at most {MAX_FACT_KEY_CHARS} characters"
                )));
            }
            match edit.value {
                Some(value) => {
                    let value = value.trim().to_string();
                    if value.is_empty() {
                        return Err(Error::Invalid(
                            "a plan fact needs a value; leave it out to remove it".into(),
                        ));
                    }
                    if value.chars().count() > MAX_FACT_VALUE_CHARS {
                        return Err(Error::Invalid(format!(
                            "a plan fact’s value is at most {MAX_FACT_VALUE_CHARS} characters"
                        )));
                    }
                    if let Some(pos) =
                        plan.facts.iter().position(|f| f.key.eq_ignore_ascii_case(&key))
                    {
                        let from = plan.facts[pos].value.clone();
                        if from == value {
                            continue;
                        }
                        let canonical = plan.facts[pos].key.clone();
                        plan.facts[pos].value = value.clone();
                        plan.facts[pos].on = today;
                        log_fact(&mut plan, today, canonical, Some(from), Some(value), &reason);
                        changed = true;
                    } else {
                        if plan.facts.len() >= MAX_FACTS {
                            return Err(Error::Invalid(format!(
                                "a plan holds at most {MAX_FACTS} facts"
                            )));
                        }
                        plan.facts.push(PlanFact {
                            key: key.clone(),
                            value: value.clone(),
                            on: today,
                        });
                        log_fact(&mut plan, today, key, None, Some(value), &reason);
                        changed = true;
                    }
                }
                None => {
                    if let Some(pos) =
                        plan.facts.iter().position(|f| f.key.eq_ignore_ascii_case(&key))
                    {
                        let removed = plan.facts.remove(pos);
                        log_fact(&mut plan, today, removed.key, Some(removed.value), None, &reason);
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            goal.plan = if had_plan || !plan.is_empty() { Some(plan) } else { None };
            return Ok(goal);
        }
        goal.plan = Some(plan);
        self.put_goal_as_given(goal)
    }

    /// Records how far ahead the plan has written sessions.
    pub fn set_planned_through(&self, id: GoalId, through: Option<Date>) -> Result<Goal> {
        self.writable()?;
        let mut goal = self.goal(id)?;
        let current = goal.plan.as_ref().and_then(|p| p.planned_through);
        if current == through && (goal.plan.is_some() || through.is_none()) {
            return Ok(goal);
        }
        let mut plan = goal.plan.take().unwrap_or_default();
        plan.planned_through = through;
        goal.plan = Some(plan);
        self.put_goal_as_given(goal)
    }

    /// Writes sessions for a goal's plan, as tasks with origin Plan.
    pub fn plan_sessions(
        &self,
        id: GoalId,
        plan: SessionPlan,
        today: Date,
    ) -> Result<PlannedSessions> {
        self.writable()?;
        let mut goal = self.goal(id)?;
        if let Some(horizon) = goal.horizon
            && (plan.planned_through > horizon || plan.sessions.iter().any(|s| s.date > horizon))
        {
            return Err(Error::Invalid(format!(
                "\u{201c}{}\u{201d} has a horizon of {horizon}; a session or plan date \
                     past that would look only at the gap",
                goal.title
            )));
        }
        for s in &plan.sessions {
            if s.title.trim().is_empty() {
                return Err(Error::Invalid("a session needs a title".into()));
            }
        }
        let first_date = plan.sessions.iter().map(|s| s.date).min().unwrap_or(today);
        let mut removed = Vec::new();
        if plan.replace && self.supports_tasks() {
            let pinned_blocks: HashSet<TaskId> = self
                .blocks(&BlockQuery::between(first_date, plan.planned_through))?
                .into_iter()
                .filter(|b| b.pinned)
                .filter_map(|b| b.subject.task_id())
                .collect();
            let under_way = self.tasks_under_way()?;
            let old: Vec<Task> = self
                .tasks(&TaskQuery::default())?
                .into_iter()
                .filter(|t| !under_way.contains(&t.id))
                .filter(|t| t.session.as_ref().is_some_and(|s| s.goal_id == id))
                .filter(|t| t.origin == TaskOrigin::Plan)
                .filter(|t| t.status.is_open())
                .filter(|t| t.pins.is_empty() && !pinned_blocks.contains(&t.id))
                .filter(|t| {
                    t.due_date
                        .is_some_and(|d| d >= today && d >= first_date && d <= plan.planned_through)
                })
                .collect();
            for task in old {
                self.delete_task(task.id)?;
                removed.push(task);
            }
        }
        let mut written = Vec::with_capacity(plan.sessions.len());
        for planned in plan.sessions {
            let mut task = Task::new(planned.title);
            task.due_date = Some(planned.date);
            task.due_time = planned.time;
            task.estimate_minutes = planned.minutes;
            task.purpose = None;
            task.time_sensitive = false;
            task.pins = Pins::default();
            task.origin = TaskOrigin::Plan;
            task.filed = Some(FilingMark::now(FilingOutcome::Left));
            let mut session = Session::new(id);
            session.items = planned.items;
            session.test = planned.test;
            session.activity = planned.activity;
            task.session = Some(session);
            self.save_task(&task)?;
            if let (Some(time), Some(minutes)) = (planned.time, planned.minutes) {
                self.write_session_block(&goal, task.id, planned.date, time, minutes)?;
            }
            written.push(self.task(task.id)?);
        }
        let mut state = goal.plan.take().unwrap_or_default();
        state.planned_through = Some(plan.planned_through);
        goal.plan = Some(state);
        self.put_goal_as_given(goal)?;
        Ok(PlannedSessions { written, removed })
    }

    /// Writes a planned block for one session of a goal, when the session
    /// has both a time and a length.
    fn write_session_block(
        &self,
        goal: &Goal,
        task: TaskId,
        date: Date,
        time: Time,
        minutes: u32,
    ) -> Result<()> {
        let zone = self.zone();
        let Ok(start) =
            zone.to_ambiguous_zoned(date.to_datetime(time)).later().map(|z| z.timestamp())
        else {
            return Err(Error::Invalid(format!("couldn’t place a session on {date} at that time")));
        };
        let tz = self.zone_name();
        // A session planned on a day that has already passed is still a
        // plan, not a record that it happened, so the clock does not settle
        // its kind here.
        let block = TimeBlock::new(BlockSubject::Task { id: task }, start, minutes, &tz)
            .for_purpose(goal.purpose());
        self.put_back_tasks(None, &[], std::slice::from_ref(&block))
    }

    /// Adds a weekly review to a goal, keeping the newest
    /// [`crate::purpose::MAX_GOAL_REVIEWS`]; a second review on the same day
    /// replaces the first.
    pub fn add_goal_review(&self, id: GoalId, review: GoalReview) -> Result<Goal> {
        self.writable()?;
        if review.summary.chars().count() > MAX_REVIEW_CHARS
            || review.next.chars().count() > MAX_REVIEW_CHARS
        {
            return Err(Error::Invalid(format!(
                "a review’s summary and next step are at most {MAX_REVIEW_CHARS} characters"
            )));
        }
        let mut goal = self.goal(id)?;
        goal.reviews.retain(|r| r.on != review.on);
        goal.reviews.push(review);
        goal.reviews.sort_by_key(|r| r.on);
        let extra = goal.reviews.len().saturating_sub(MAX_GOAL_REVIEWS);
        if extra > 0 {
            goal.reviews.drain(..extra);
        }
        self.put_goal_as_given(goal)
    }

    /// How a goal is doing, as of `today`: see [`GoalProgress`].
    pub fn goal_progress(&self, access: &Access, id: GoalId, today: Date) -> Result<GoalProgress> {
        let goal = self.goal(id)?;
        let week_from = Period::Week.start_of(today);
        let week_to = Period::Week.end_from(week_from);
        let now = jiff::Timestamp::now();

        let tasks =
            if self.supports_tasks() { self.tasks(&TaskQuery::default())? } else { Vec::new() };
        let sessions = self.goal_sessions(&goal, week_from, week_to)?;
        let mut linked_minutes: HashMap<TaskId, u32> = HashMap::new();
        for b in &sessions {
            if let Some(id) = b.subject.task_id() {
                *linked_minutes.entry(id).or_default() += block_minutes(b);
            }
        }
        let mut session_ids: HashSet<TaskId> = HashSet::new();
        let (mut planned, mut done, mut minutes_planned, mut minutes_done) = (0, 0, 0u32, 0u32);
        for t in &tasks {
            let Some(session) = &t.session else { continue };
            if session.goal_id != goal.id {
                continue;
            }
            session_ids.insert(t.id);
            if t.due_date.is_some_and(|d| d >= week_from && d <= week_to) {
                planned += 1;
                let minutes =
                    t.estimate_minutes.or_else(|| linked_minutes.get(&t.id).copied()).unwrap_or(0);
                minutes_planned += minutes;
                if t.status == TaskStatus::Done {
                    done += 1;
                    minutes_done += minutes;
                }
            }
        }
        for b in &sessions {
            if b.subject.task_id().is_some_and(|id| session_ids.contains(&id)) {
                continue;
            }
            let minutes = block_minutes(b);
            planned += 1;
            minutes_planned += minutes;
            if b.end <= now {
                done += 1;
                minutes_done += minutes;
            }
        }

        let (mut open_tasks, mut tasks_done_this_week) = (0, 0);
        if self.supports_tasks() {
            let filed = self.purposes_of_tasks(tasks.iter())?;
            let zone = self.zone();
            for t in tasks
                .iter()
                .filter(|t| !t.is_session() && filed.get(&t.id) == Some(&goal.purpose()))
            {
                if t.status.is_open() {
                    open_tasks += 1;
                } else if t.status == TaskStatus::Done
                    && t.completed_at.is_some_and(|c| {
                        let day = c.to_zoned(zone.clone()).date();
                        day >= week_from && day <= today
                    })
                {
                    tasks_done_this_week += 1;
                }
            }
        }

        let plan =
            goal.plan.as_ref().map(|p| p.prose.clone()).filter(|prose| !prose.trim().is_empty());
        Ok(GoalProgress {
            goal_id: id,
            plan,
            measures: self.goal_measures(access, &goal, today)?,
            sessions_planned: planned,
            sessions_done: done,
            minutes_planned,
            minutes_done,
            open_tasks,
            tasks_done_this_week,
            weeks_left: goal.horizon.map(|h| (h - today).get_days().div_euclid(7).into()),
            last_review: goal.reviews.last().cloned(),
        })
    }

    /// The time blocks filed under a goal -- by their own purpose, else their
    /// task's or project's -- on `from..=to`, in time order.
    fn goal_sessions(&self, goal: &Goal, from: Date, to: Date) -> Result<Vec<TimeBlock>> {
        if !self.supports_tasks() {
            return Ok(Vec::new());
        }
        let blocks = self.blocks(&BlockQuery::between(from, to))?;
        let mut tasks: HashMap<TaskId, Option<Purpose>> = HashMap::new();
        let mut projects: HashMap<ProjectId, Option<Purpose>> = HashMap::new();
        let mut mine = Vec::new();
        for b in blocks {
            let purpose = match (b.purpose, &b.subject) {
                (Some(p), _) => Some(p),
                (None, BlockSubject::Task { id }) => match tasks.get(id) {
                    Some(p) => *p,
                    None => {
                        let task = self.task(*id).ok();
                        let p = task.as_ref().and_then(|t| t.purpose).or_else(|| {
                            task.as_ref()
                                .and_then(|t| t.project_id)
                                .and_then(|pid| self.project_purpose(pid, &mut projects))
                        });
                        tasks.insert(*id, p);
                        p
                    }
                },
                (None, BlockSubject::Project { id }) => self.project_purpose(*id, &mut projects),
                (None, BlockSubject::Adhoc) => None,
            };
            if purpose == Some(goal.purpose()) {
                mine.push(b);
            }
        }
        mine.sort_by_key(|b| b.start);
        Ok(mine)
    }

    fn project_purpose(
        &self,
        id: ProjectId,
        cache: &mut HashMap<ProjectId, Option<Purpose>>,
    ) -> Option<Purpose> {
        *cache.entry(id).or_insert_with(|| self.project(id).ok().and_then(|p| p.purpose))
    }

    /// A goal's targets and check-in trackers, in words, with how they stand.
    fn goal_measures(&self, access: &Access, goal: &Goal, today: Date) -> Result<Vec<MeasureLine>> {
        if !self.supports_trackers() {
            return Ok(Vec::new());
        }
        let all = self.trackers(access)?;
        let lines = self.target_lines(access, std::slice::from_ref(goal), today)?;
        let mut out: Vec<MeasureLine> = Vec::new();
        let mut index: HashMap<crate::id::TrackerId, usize> = HashMap::new();
        for CountedTarget { line, points } in lines.into_iter().filter(|c| !c.line.tracker.archived)
        {
            let (words, standing) =
                measure_words(&line.tracker, &line.target, &line.progress, points);
            if let Some(&at) = index.get(&line.tracker.id) {
                out[at].line.push_str("; ");
                out[at].line.push_str(&words);
            } else {
                index.insert(line.tracker.id, out.len());
                out.push(MeasureLine {
                    tracker_id: line.tracker.id,
                    name: line.tracker.name.clone(),
                    line: words,
                    standing: standing.map(Into::into),
                    question: line.tracker.question.clone(),
                });
            }
        }
        for tracker in all
            .iter()
            .filter(|t| !t.archived && t.purpose == Some(goal.purpose()) && t.question.is_some())
        {
            if index.contains_key(&tracker.id) {
                continue;
            }
            let line = self.last_answer(access, tracker, today)?;
            out.push(MeasureLine {
                tracker_id: tracker.id,
                name: tracker.name.clone(),
                line,
                standing: None,
                question: tracker.question.clone(),
            });
        }
        Ok(out)
    }

    /// The latest value a tracker without a target has, in words.
    fn last_answer(&self, access: &Access, tracker: &Tracker, today: Date) -> Result<String> {
        let from = today.checked_sub(jiff::Span::new().days(90)).unwrap_or(today);
        let query =
            ReadingQuery { tracker_ids: vec![tracker.id], ..ReadingQuery::between(from, today) };
        let days = self.tracker_days(access, &query)?;
        Ok(match days.iter().filter(|d| tracker.recorded(d)).max_by_key(|d| d.date) {
            Some(d) => format!(
                "last: {} on {}",
                tracker.format_value(d.value_for(tracker.aggregate())),
                d.date
            ),
            None => "nothing recorded yet".into(),
        })
    }

    /// Every goal whose attention is not Quiet, each as a few plain lines for
    /// a dream's digest. Replaces `driven_goals_digest`.
    ///
    /// The assistant reads this by itself, so what it may only be asked about
    /// is left out.
    pub fn goals_digest(&self, today: Date) -> Result<Vec<String>> {
        if !self.supports_purpose() {
            return Ok(Vec::new());
        }
        let tasks =
            if self.supports_tasks() { self.tasks(&TaskQuery::default())? } else { Vec::new() };
        let access = Access::everything().unprompted();
        let mut out = Vec::new();
        for goal in self.goals(&GoalQuery::open())? {
            if goal.attention.is_quiet() {
                continue;
            }
            let progress = self.goal_progress(&access, goal.id, today)?;
            let left = match progress.weeks_left {
                Some(w) if w < 0 => format!("{} weeks past its date", -w),
                Some(w) => format!("{w} weeks left"),
                None => "no date".into(),
            };
            let mut lines =
                vec![format!("{} -- attention {}, {left}", goal.title, goal.attention.as_str())];
            let short = |text: &str, max: usize| -> String {
                let one: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
                if one.chars().count() > max {
                    format!("{}...", one.chars().take(max).collect::<String>())
                } else {
                    one
                }
            };
            if !goal.why.trim().is_empty() {
                lines.push(format!("Why: {}", short(&goal.why, 250)));
            }
            if let Some(plan) = &goal.plan {
                if !plan.prose.trim().is_empty() {
                    lines.push(format!("Plan: {}", short(&plan.prose, 300)));
                }
                if !plan.facts.is_empty() {
                    let facts = plan
                        .facts
                        .iter()
                        .map(|f| format!("{}: {}", f.key, f.value))
                        .collect::<Vec<_>>()
                        .join("; ");
                    lines.push(format!("Facts: {}", short(&facts, 300)));
                }
                if !plan.guardrails.trim().is_empty() {
                    lines.push(format!("Guardrails: {}", short(&plan.guardrails, 250)));
                }
                if let Some(through) = plan.planned_through {
                    lines.push(format!("Planned through {through}"));
                }
            }
            if goal.plan.as_ref().is_none_or(|p| p.is_empty()) {
                lines.push("No plan yet".into());
            }
            let targets = self.target_lines(&access, std::slice::from_ref(&goal), today)?;
            for CountedTarget { line, points } in
                targets.iter().filter(|c| !c.line.tracker.archived).take(5)
            {
                let (words, _) =
                    measure_words(&line.tracker, &line.target, &line.progress, *points);
                lines.push(format!("Target {}: {}", line.tracker.name, short(&words, 200)));
            }

            let week_from = Period::Week.start_of(today);
            let week_to = Period::Week.end_from(week_from);
            let mut days: HashSet<Date> = self
                .goal_sessions(&goal, week_from, week_to)?
                .into_iter()
                .map(|b| b.local_date)
                .collect();
            for t in
                tasks.iter().filter(|t| t.session.as_ref().is_some_and(|s| s.goal_id == goal.id))
            {
                if let Some(day) = t.due_date
                    && day >= week_from
                    && day <= week_to
                {
                    days.insert(day);
                }
            }
            let mut ahead = Vec::new();
            let mut day = today;
            while day <= week_to {
                if !days.contains(&day) {
                    ahead.push(day.strftime("%a").to_string());
                }
                day = match day.tomorrow() {
                    Ok(d) => d,
                    Err(_) => break,
                };
            }
            let none_ahead = if ahead.is_empty() {
                "every day left has one".to_string()
            } else {
                format!("no session on {}", ahead.join(", "))
            };
            lines.push(format!(
                "This week: {} of {} sessions done ({} of {} min); {none_ahead}",
                progress.sessions_done,
                progress.sessions_planned,
                progress.minutes_done,
                progress.minutes_planned
            ));
            for experiment in goal.experiments.iter().filter(|e| e.status.is_open()) {
                let status = match experiment.status {
                    ExperimentStatus::Collecting => "collecting",
                    ExperimentStatus::Running => "running",
                    _ => "open",
                };
                lines.push(format!(
                    "Experiment {}: {} -- {status}, check by {}",
                    experiment.id,
                    short(&experiment.question, 180),
                    experiment.check_by
                ));
            }
            if let Some(r) = goal.reviews.last() {
                let forecast = match r.forecast {
                    Forecast::OnTrack => "on track",
                    Forecast::AtRisk => "at risk",
                    Forecast::OffTrack => "off track",
                };
                let mut line =
                    format!("Last review {}: {forecast}. {}", r.on, short(&r.summary, 200));
                if !r.next.trim().is_empty() {
                    line.push_str(&format!(" Next: {}", short(&r.next, 200)));
                }
                lines.push(line);
            }
            lines.push(format!("goal id {}", goal.id));

            // Held to the cap by cutting the middle first: the heading and the
            // id at the ends are what the tools need.
            let mut total: usize = lines.iter().map(|l| l.chars().count() + 1).sum();
            while total > DIGEST_GOAL_CHARS && lines.len() > 2 {
                let cut = lines.remove(lines.len() - 2);
                total -= cut.chars().count() + 1;
            }
            out.push(lines.join("\n"));
        }
        Ok(out)
    }

    /// The watchdog: for a goal at Nudge or Push whose plan has not been
    /// topped up, copies the last seven days' sessions forward as bare
    /// placeholders. Returns how many it wrote.
    pub fn write_plan_placeholders(&self, today: Date) -> Result<usize> {
        self.writable()?;
        if !self.supports_purpose() || !self.supports_tasks() {
            return Ok(0);
        }
        let tasks = self.tasks(&TaskQuery::default())?;
        let soon = today.checked_add(jiff::Span::new().days(3)).unwrap_or(today);
        let next_end = today.checked_add(jiff::Span::new().days(7)).unwrap_or(today);
        let source_from = today.checked_sub(jiff::Span::new().days(6)).unwrap_or(today);
        let mut total = 0usize;
        for mut goal in self.goals(&GoalQuery::open())? {
            if goal.attention.is_quiet() {
                continue;
            }
            let Some(plan) = &goal.plan else { continue };
            let Some(through) = plan.planned_through else { continue };
            if through >= soon {
                continue;
            }
            let has_open_ahead = tasks.iter().any(|t| {
                t.status.is_open()
                    && t.session.as_ref().is_some_and(|s| s.goal_id == goal.id)
                    && t.due_date.is_some_and(|d| d > today && d <= next_end)
            });
            if has_open_ahead {
                continue;
            }
            let sources: Vec<Task> = tasks
                .iter()
                .filter(|t| {
                    t.session.as_ref().is_some_and(|s| s.goal_id == goal.id && !s.test)
                        && t.due_date.is_some_and(|d| d >= source_from && d <= today)
                })
                .cloned()
                .collect();
            let mut written = 0usize;
            let mut last_filled: Option<Date> = None;
            for source in sources {
                let Some(due) = source.due_date else { continue };
                let Some(target) = due
                    .checked_add(jiff::Span::new().days(7))
                    .ok()
                    .filter(|d| *d > today && *d <= next_end)
                else {
                    continue;
                };
                if goal.horizon.is_some_and(|h| target > h) {
                    continue;
                }
                let mut task = Task::new(source.title.clone());
                task.due_date = Some(target);
                task.due_time = source.due_time;
                task.estimate_minutes = source.estimate_minutes;
                task.purpose = None;
                task.time_sensitive = false;
                task.pins = Pins::default();
                task.origin = TaskOrigin::Plan;
                task.filed = Some(FilingMark::now(FilingOutcome::Left));
                let mut session = Session::new(goal.id);
                session.placeholder = true;
                task.session = Some(session);
                self.save_task(&task)?;
                if let (Some(time), Some(minutes)) = (source.due_time, source.estimate_minutes) {
                    self.write_session_block(&goal, task.id, target, time, minutes)?;
                }
                written += 1;
                last_filled = Some(last_filled.map_or(target, |d: Date| d.max(target)));
            }
            if written > 0 {
                let mut state = goal.plan.take().unwrap_or_default();
                state.planned_through = last_filled;
                goal.plan = Some(state);
                self.put_goal_as_given(goal)?;
                total += written;
            }
        }
        Ok(total)
    }
}

/// Log one fact change, keeping the newest [`MAX_FACT_LOG`].
fn log_fact(
    plan: &mut Plan,
    on: Date,
    key: String,
    from: Option<String>,
    to: Option<String>,
    reason: &str,
) {
    plan.fact_log.push(FactChange { on, key, from, to, reason: reason.to_string() });
    let extra = plan.fact_log.len().saturating_sub(MAX_FACT_LOG);
    if extra > 0 {
        plan.fact_log.drain(..extra);
    }
}

/// A block's minutes, whole.
fn block_minutes(b: &TimeBlock) -> u32 {
    u32::try_from(((b.end.as_second() - b.start.as_second()).max(0)) / 60).unwrap_or(u32::MAX)
}

/// One target in words, with how it stands: `met`, `onPace`, `short`, `over`
/// or `unrecorded`.
fn measure_words(
    t: &Tracker,
    target: &Target,
    p: &TargetProgress,
    points: Option<u32>,
) -> (String, Option<&'static str>) {
    let when = match target.per {
        Period::Day => "today",
        Period::Week => "this week",
        Period::Month => "this month",
        Period::Quarter => "this quarter",
        Period::Year => "this year",
    };
    // Not a miss: this build cannot tell what there is to count.
    if t.source.is_unknown() {
        return ("can’t be read here: this copy of Jatayu is out of date".into(), None);
    }
    let standing = if points == Some(0) {
        "unrecorded"
    } else if p.standing == Standing::Over {
        "over"
    } else if target.min.is_none() || p.standing == Standing::Within || p.kept {
        "met"
    } else if points.is_none() && p.value <= 0.0 {
        "unrecorded"
    } else if p.on_pace.is_some_and(|pace| p.value >= pace) {
        "onPace"
    } else {
        "short"
    };
    let word = match standing {
        "met" => "met",
        "onPace" => "on pace",
        "over" => "over",
        "unrecorded" => "nothing yet",
        _ => "behind",
    };
    let so_far = match points {
        Some(points) => measured_words(t, p.value, points, target.tally),
        None => t.format_value(p.value),
    };
    (format!("{so_far} {when}; target {} -- {word}", target.describe(&t.unit)), Some(standing))
}
