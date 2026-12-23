//! Experiments on a goal: start one, read its numbers, conclude it. See
//! `docs/plans/goals-and-plans.md`, 5.3.

use jiff::Span;
use jiff::civil::Date;

use super::Vault;
use super::session::Domain;
use crate::error::{Error, Result};
use crate::experiment::{before_window, compare, days_in, during_window, sample};
use crate::health::Adherence;
use crate::id::{GoalId, TrackerId};
use crate::measure::Access;
use crate::plan::{
    Baseline, DateSpan, Experiment, ExperimentChange, ExperimentDraft, ExperimentNumbers,
    ExperimentRow, ExperimentStatus, ExperimentUpdate, Exposure, ExposureNumbers, MAX_EXPERIMENTS,
    MAX_QUESTION_CHARS, MAX_VERDICT_CHARS, MIN_EXPERIMENT_DAYS, MIN_EXPOSURE, MeasureComparison,
};
use crate::purpose::Goal;
use crate::record::RecordKind;
use crate::store::purpose::GoalQuery;
use crate::store::tasks::TaskQuery;
use crate::store::trackers::ReadingQuery;
use crate::task::TaskStatus;
use crate::timestamped::Timestamped;
use crate::tracker::Tracker;

impl Vault {
    /// Starts an experiment on a goal. A collected baseline starts in
    /// [`ExperimentStatus::Collecting`]; any other baseline starts running
    /// today. Empty measures follow the goal's targets.
    pub fn start_experiment(
        &self,
        goal: GoalId,
        draft: ExperimentDraft,
        today: Date,
    ) -> Result<Experiment> {
        self.writable()?;
        let mut goal = self.goal(goal)?;
        if !goal.status.is_open() {
            return Err(Error::Invalid(format!(
                "\u{201c}{}\u{201d} is {}, so an experiment cannot be started on it",
                goal.title,
                goal.status.as_str()
            )));
        }
        if goal.experiments.len() >= MAX_EXPERIMENTS {
            return Err(Error::Invalid(format!(
                "a goal holds at most {MAX_EXPERIMENTS} experiments"
            )));
        }
        let question = clip(&draft.question, MAX_QUESTION_CHARS);
        if question.is_empty() {
            return Err(Error::Invalid("an experiment needs a question".into()));
        }
        if draft.check_by <= today {
            return Err(Error::Invalid("an experiment's check-by date must be after today".into()));
        }
        // The before has to be over before the trial starts, today, or the
        // two overlap and the comparison means nothing; and collecting it
        // has to leave some trial before the check-by date.
        match draft.baseline {
            Baseline::Window { from, to } if from > to || to >= today => {
                return Err(Error::Invalid(
                    "an experiment's baseline is days already recorded: from no later than to, \
                     and ending before today"
                        .into(),
                ));
            }
            Baseline::Collect { days } => {
                let trial_starts = today.checked_add(jiff::Span::new().days(i64::from(days))).ok();
                if trial_starts.is_none_or(|start| start >= draft.check_by) {
                    return Err(Error::Invalid(format!(
                        "collecting {days} days first leaves no trial before the check-by date"
                    )));
                }
            }
            Baseline::Window { .. } => {}
        }
        let mut measures = draft.measures.clone();
        if measures.is_empty() {
            for target in &goal.targets {
                if !measures.contains(&target.metric) {
                    measures.push(target.metric);
                }
            }
        }
        let (status, started) = match draft.baseline {
            Baseline::Collect { .. } => (ExperimentStatus::Collecting, None),
            _ => (ExperimentStatus::Running, Some(today)),
        };
        let experiment = Experiment {
            id: new_experiment_id(&goal),
            question,
            measures,
            deciding: draft.deciding,
            exposure: draft.exposure,
            baseline: draft.baseline,
            created: today,
            started,
            check_by: draft.check_by,
            changes: draft.changes,
            status,
            verdict: None,
            decision: None,
        };
        goal.experiments.push(experiment.clone());
        self.put_experiments(goal)?;
        Ok(experiment)
    }

    /// Changes an experiment's status, verdict, decision or dates. Status
    /// moves only forwards (or to abandoned), and a concluded experiment
    /// only takes the person's keep or drop decision.
    pub fn update_experiment(
        &self,
        goal: GoalId,
        experiment: &str,
        change: ExperimentUpdate,
    ) -> Result<Experiment> {
        self.writable()?;
        let mut goal = self.goal(goal)?;
        let held =
            goal.experiments.iter_mut().find(|e| e.id == experiment).ok_or_else(|| {
                Error::NotFound { kind: "experiment", id: experiment.to_string() }
            })?;
        let current = held.status;
        if let Some(next) = change.status
            && next != current
            && !allowed_transition(current, next)
        {
            return Err(Error::Invalid(format!(
                "an experiment that is {} cannot move to {}",
                status_name(current),
                status_name(next)
            )));
        }
        if current == ExperimentStatus::Concluded
            && (change.verdict.is_some()
                || change.check_by.is_some()
                || change.started.is_some()
                || change.status.is_some_and(|next| next != ExperimentStatus::Concluded))
        {
            return Err(Error::Invalid(
                "a concluded experiment only takes a keep or drop decision".into(),
            ));
        }
        if let Some(status) = change.status {
            held.status = status;
        }
        if let Some(mut verdict) = change.verdict {
            verdict.text = clip(&verdict.text, MAX_VERDICT_CHARS);
            held.verdict = Some(verdict);
        }
        if let Some(decision) = change.decision {
            held.decision = Some(decision);
        }
        if let Some(check_by) = change.check_by {
            held.check_by = check_by;
        }
        if let Some(started) = change.started {
            held.started = Some(started);
        }
        let updated = held.clone();
        self.put_experiments(goal)?;
        Ok(updated)
    }

    /// Every experiment on every goal, newest first.
    pub fn experiments(&self) -> Result<Vec<ExperimentRow>> {
        if !self.supports_purpose() {
            return Ok(Vec::new());
        }
        let mut rows = Vec::new();
        for goal in self.goals(&GoalQuery::default())? {
            for experiment in &goal.experiments {
                rows.push(ExperimentRow {
                    goal_id: goal.id,
                    goal_title: goal.title.clone(),
                    experiment: experiment.clone(),
                });
            }
        }
        rows.sort_by(|a, b| {
            b.experiment
                .created
                .cmp(&a.experiment.created)
                .then_with(|| b.experiment.id.cmp(&a.experiment.id))
                .then_with(|| a.goal_id.cmp(&b.goal_id))
        });
        Ok(rows)
    }

    /// The before and during numbers of one experiment, as of `today`.
    pub fn experiment_numbers(
        &self,
        access: &Access,
        goal: GoalId,
        experiment: &str,
        today: Date,
    ) -> Result<ExperimentNumbers> {
        let goal = self.goal(goal)?;
        let held =
            goal.experiments.iter().find(|e| e.id == experiment).ok_or_else(|| {
                Error::NotFound { kind: "experiment", id: experiment.to_string() }
            })?;
        let before_span = before_window(held, today);
        let during_span = during_window(held, today);
        let mut measures = Vec::new();
        for id in measure_ids(&goal, held) {
            // A measure whose tracker was deleted since has no numbers to
            // give; the others still do.
            let tracker = match self.tracker(access, id) {
                Ok(tracker) => tracker,
                Err(Error::NotFound { .. }) => continue,
                Err(e) => return Err(e),
            };
            let before_values = daily_values(self, access, &tracker, before_span)?;
            let during_values = daily_values(self, access, &tracker, during_span)?;
            let before = sample(&before_values);
            let during = sample(&during_values);
            let (change, effect) = compare(&before, &during);
            measures.push(MeasureComparison {
                tracker_id: tracker.id,
                name: tracker.name.clone(),
                unit: tracker.unit.clone(),
                before,
                during,
                change,
                effect,
                decides: false,
                events: None,
            });
        }
        let exposure = match held.exposure {
            None => None,
            Some(Exposure::Tracker { id }) => match self.tracker(access, id) {
                Ok(tracker) => {
                    let expected = days_in(during_span);
                    let done =
                        u32::try_from(daily_values(self, access, &tracker, during_span)?.len())
                            .unwrap_or(u32::MAX);
                    Some(ExposureNumbers { expected, done, ratio: ratio(done, expected) })
                }
                Err(Error::NotFound { .. }) => None,
                Err(e) => return Err(e),
            },
            Some(Exposure::Medication { id }) => {
                let adherence = if during_span.to < during_span.from {
                    Adherence::default()
                } else {
                    self.medication_adherence(Some(id), during_span.from, during_span.to, "")?
                };
                Some(ExposureNumbers {
                    expected: adherence.due,
                    done: adherence.taken,
                    ratio: ratio(adherence.taken, adherence.due),
                })
            }
            Some(Exposure::Sessions) => {
                let (expected, done) = sessions_exposure(self, &goal, during_span)?;
                Some(ExposureNumbers { expected, done, ratio: ratio(done, expected) })
            }
        };
        let inconclusive_because = inconclusive(&measures, exposure.as_ref());
        let other_changes = self.other_changes(&goal, held, during_span)?;
        Ok(ExperimentNumbers {
            experiment_id: held.id.clone(),
            before: before_span,
            during: during_span,
            measures,
            exposure,
            other_changes,
            inconclusive_because,
        })
    }

    /// Moves experiments that were collecting a baseline to running once
    /// their baseline days have passed. Returns how many it moved.
    pub fn advance_experiments(&self, today: Date) -> Result<usize> {
        self.writable()?;
        if !self.supports_purpose() {
            return Ok(0);
        }
        let mut moved = 0usize;
        for mut goal in self.goals(&GoalQuery::default())? {
            let mut changed = false;
            for experiment in &mut goal.experiments {
                if experiment.status != ExperimentStatus::Collecting {
                    continue;
                }
                let Baseline::Collect { days } = experiment.baseline else {
                    continue;
                };
                let Ok(due) = experiment.created.checked_add(Span::new().days(i64::from(days)))
                else {
                    continue;
                };
                if today < due {
                    continue;
                }
                experiment.status = ExperimentStatus::Running;
                experiment.started = Some(due);
                changed = true;
                moved += 1;
            }
            if changed {
                self.put_experiments(goal)?;
            }
        }
        Ok(moved)
    }

    /// Saves a goal with its experiments as given, which the owner's save
    /// path never does.
    fn put_experiments(&self, mut goal: Goal) -> Result<Goal> {
        goal.touch();
        self.with_domain(Domain::Purpose, |s| s.purpose().map(|p| p.put_goal(&goal)))?;
        self.wrote(RecordKind::Goal, goal.id);
        self.goal(goal.id)
    }

    fn other_changes(
        &self,
        goal: &Goal,
        experiment: &Experiment,
        during: DateSpan,
    ) -> Result<Vec<String>> {
        let mut out = Vec::new();
        let in_during = |day: Date| day >= during.from && day <= during.to;
        if let Some(plan) = &goal.plan {
            for version in &plan.versions {
                if !in_during(version.on) {
                    continue;
                }
                let linked = experiment.changes.iter().any(|change| {
                    matches!(change, ExperimentChange::PlanVersion { on } if *on == version.on)
                });
                if linked {
                    continue;
                }
                let reason = version.reason.trim();
                if reason.is_empty() {
                    out.push(format!("plan changed on {}", version.on));
                } else {
                    out.push(format!("plan changed on {}: {reason}", version.on));
                }
            }
        }
        if self.supports_health() {
            for medication in self.list_medications()? {
                let linked = experiment.changes.iter().any(|change| {
                    matches!(change, ExperimentChange::Medication { id } if *id == medication.id)
                });
                if linked {
                    continue;
                }
                let mut events = Vec::new();
                for change in &medication.history {
                    if in_during(change.on) {
                        events.push(format!("dose changed on {}", change.on));
                    }
                }
                if let Some(started) = medication.started
                    && in_during(started)
                {
                    events.push(format!("started on {started}"));
                }
                if let Some(stopped) = medication.stopped
                    && in_during(stopped)
                {
                    events.push(format!("stopped on {stopped}"));
                }
                if !events.is_empty() {
                    out.push(format!("medication {}: {}", medication.name, events.join(", ")));
                }
            }
        }
        for other in &goal.experiments {
            if other.id == experiment.id {
                continue;
            }
            let overlaps = other.created <= during.to && other.check_by >= during.from;
            if !overlaps {
                continue;
            }
            let question = other.question.trim();
            if question.is_empty() {
                out.push(format!("another experiment overlapped ({})", other.id));
            } else {
                out.push(format!("another experiment overlapped: {question}"));
            }
        }
        Ok(out)
    }
}

fn new_experiment_id(goal: &Goal) -> String {
    loop {
        let raw = uuid::Uuid::new_v4().simple().to_string();
        let id = format!("x{}", &raw[..8]);
        if !goal.experiments.iter().any(|experiment| experiment.id == id) {
            return id;
        }
    }
}

fn allowed_transition(from: ExperimentStatus, to: ExperimentStatus) -> bool {
    matches!(
        (from, to),
        (ExperimentStatus::Collecting, ExperimentStatus::Running | ExperimentStatus::Abandoned)
            | (
                ExperimentStatus::Running,
                ExperimentStatus::Concluded | ExperimentStatus::Abandoned
            )
    )
}

fn status_name(status: ExperimentStatus) -> &'static str {
    match status {
        ExperimentStatus::Collecting => "collecting",
        ExperimentStatus::Running => "running",
        ExperimentStatus::Concluded => "concluded",
        ExperimentStatus::Abandoned => "abandoned",
    }
}

fn clip(text: &str, max: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max {
        trimmed.to_string()
    } else {
        trimmed.chars().take(max).collect()
    }
}

fn measure_ids(goal: &Goal, experiment: &Experiment) -> Vec<TrackerId> {
    if !experiment.measures.is_empty() {
        return experiment.measures.clone();
    }
    let mut ids = Vec::new();
    for target in &goal.targets {
        if !ids.contains(&target.metric) {
            ids.push(target.metric);
        }
    }
    ids
}

fn daily_values(
    vault: &Vault,
    access: &Access,
    tracker: &Tracker,
    span: DateSpan,
) -> Result<Vec<f64>> {
    if span.to < span.from {
        return Ok(Vec::new());
    }
    let query =
        ReadingQuery { tracker_ids: vec![tracker.id], ..ReadingQuery::between(span.from, span.to) };
    let days = vault.tracker_days(access, &query)?;
    let mut values = Vec::new();
    for day in days {
        if day.tracker_id != tracker.id || !tracker.recorded(&day) {
            continue;
        }
        let value = day.value_for(tracker.aggregate());
        if value.is_finite() {
            values.push(value);
        }
    }
    Ok(values)
}

fn sessions_exposure(vault: &Vault, goal: &Goal, span: DateSpan) -> Result<(u32, u32)> {
    if span.to < span.from || !vault.supports_tasks() {
        return Ok((0, 0));
    }
    let tasks = vault.tasks(&TaskQuery::default())?;
    let mut expected = 0u32;
    let mut done = 0u32;
    for task in tasks {
        let Some(session) = &task.session else {
            continue;
        };
        if session.goal_id != goal.id || task.status == TaskStatus::Cancelled {
            continue;
        }
        let Some(due) = task.due_date else {
            continue;
        };
        if due < span.from || due > span.to {
            continue;
        }
        expected += 1;
        if task.status == TaskStatus::Done {
            done += 1;
        }
    }
    Ok((expected, done))
}

fn ratio(done: u32, expected: u32) -> f64 {
    if expected == 0 { 0.0 } else { f64::from(done) / f64::from(expected) }
}

fn inconclusive(
    measures: &[MeasureComparison],
    exposure: Option<&ExposureNumbers>,
) -> Option<String> {
    // With nothing measured there is nothing to compare, however many
    // days have gone by.
    if measures.is_empty() {
        return Some("nothing is measured".into());
    }
    let before_days = measures.iter().map(|m| m.before.days).min().unwrap_or(0);
    let during_days = measures.iter().map(|m| m.during.days).min().unwrap_or(0);
    if before_days < MIN_EXPERIMENT_DAYS {
        return Some("fewer than 7 days before".into());
    }
    if during_days < MIN_EXPERIMENT_DAYS {
        return Some("fewer than 7 days during".into());
    }
    if let Some(exposure) = exposure
        && exposure.ratio < MIN_EXPOSURE
    {
        return Some("the change was kept on fewer than 70% of days".into());
    }
    None
}
