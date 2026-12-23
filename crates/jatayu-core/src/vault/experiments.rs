//! Experiments on a goal: start one, read its numbers, conclude it. See
//! `docs/plans/goals-and-plans.md`, 5.3.

use std::collections::HashMap;

use jiff::Span;
use jiff::civil::Date;
use jiff::tz::TimeZone;

use super::Vault;
use super::session::Domain;
use crate::agent::tools::Domain as PrivacyDomain;
use crate::error::{Error, Result};
use crate::experiment::{before_window, compare, days_in, during_window, sample};
use crate::health::Adherence;
use crate::id::{GoalId, TrackerId, TranscriptId};
use crate::measure::{
    Access, MeasureInfo, ObservationQuery, Origin, Point, PointQuery, compare as by_event,
};
use crate::plan::{
    Baseline, DateSpan, EventComparison, Experiment, ExperimentChange, ExperimentDraft,
    ExperimentNumbers, ExperimentRow, ExperimentStatus, ExperimentUpdate, Exposure,
    ExposureNumbers, MAX_EXPERIMENTS, MAX_QUESTION_CHARS, MAX_VERDICT_CHARS, MIN_EXPERIMENT_DAYS,
    MIN_EXPOSURE, MeasureComparison,
};
use crate::purpose::Goal;
use crate::record::RecordKind;
use crate::store::purpose::GoalQuery;
use crate::store::tasks::TaskQuery;
use crate::store::trackers::ReadingQuery;
use crate::task::TaskStatus;
use crate::timestamped::Timestamped;
use crate::tracker::{Aggregate, Tracker};

impl Vault {
    /// Starts an experiment on a goal. A collected baseline starts in
    /// [`ExperimentStatus::Collecting`]; any other baseline starts running
    /// today. Empty measures follow the goal's targets, and the measure that
    /// decides is the first of them unless the draft names another.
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
        let deciding = match draft.deciding {
            Some(id) if !measures.contains(&id) => {
                return Err(Error::Invalid(
                    "the measure that decides must be one of the experiment's measures".into(),
                ));
            }
            named => named.or_else(|| measures.first().copied()),
        };
        // A measure compared event by event says nothing until it has events on
        // so many days a side, so a shorter before could never reach a verdict.
        let days_before = match draft.baseline {
            Baseline::Collect { days } => days,
            Baseline::Window { from, to } => days_in(DateSpan { from, to }),
        };
        if (days_before as usize) < by_event::MIN_EVENT_DAYS
            && let Some(id) = deciding
            && let Some(tracker) = self.tracker_if_there(id)?
            && tracker.source.measure().is_some_and(|info| info.is_observed())
        {
            // Not named: it may be a target's tracker, which nobody who may
            // not see it asked for. Weeks, since most have none at weekends.
            return Err(Error::Invalid(format!(
                "the measure that decides needs events on {} different days before the change: \
                 collect for about three weeks, or take a window that long already recorded",
                by_event::MIN_EVENT_DAYS,
            )));
        }
        let (status, started) = match draft.baseline {
            Baseline::Collect { .. } => (ExperimentStatus::Collecting, None),
            _ => (ExperimentStatus::Running, Some(today)),
        };
        let experiment = Experiment {
            id: new_experiment_id(&goal),
            question,
            measures,
            deciding,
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
        let mut kept_back = false;
        let mut zones = None;
        for id in measure_ids(&goal, held) {
            // A measure whose tracker was deleted since, or that this caller
            // may not see, has no numbers to give; the others still do.
            let tracker = match self.tracker(access, id) {
                Ok(tracker) => tracker,
                Err(Error::NotFound { .. }) => {
                    kept_back |= self.hidden_tracker(access, id)?;
                    continue;
                }
                Err(e) => return Err(e),
            };
            // What is only worked out from an app's records, a workout among
            // them, is compared a day at a time.
            let info = tracker.source.measure().filter(|info| info.is_observed());
            let mut events = None;
            if let Some(info) = &info {
                if zones.is_none() {
                    zones = Some(self.observed_zones(access, before_span, during_span)?);
                }
                events = Some(self.event_comparison(
                    access,
                    &tracker,
                    info,
                    zones.as_ref(),
                    before_span,
                    during_span,
                )?);
            }
            // A day of a measured number is the median of what was compared,
            // so that two methods or two microphones never make one figure. An
            // amount is added up, like any other.
            let observed = info.as_ref().filter(|_| tracker.aggregate() != Aggregate::Sum);
            let (before_values, during_values) = match (observed, &events) {
                (Some(_), Some(events)) => by_event::daily(events),
                _ => (
                    daily_values(self, access, &tracker, before_span)?,
                    daily_values(self, access, &tracker, during_span)?,
                ),
            };
            let before = sample(&before_values);
            let during = sample(&during_values);
            let apart = observed.is_some() && events.as_ref().is_some_and(|e| e.change.is_none());
            let (change, effect) = if apart { (None, None) } else { compare(&before, &during) };
            measures.push(MeasureComparison {
                tracker_id: tracker.id,
                name: tracker.name.clone(),
                unit: tracker.unit.clone(),
                before,
                during,
                change,
                effect,
                decides: held.deciding == Some(tracker.id),
                events,
            });
        }
        let mut exposure_kept_back = false;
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
                Err(Error::NotFound { .. }) => {
                    exposure_kept_back = self.hidden_tracker(access, id)?;
                    None
                }
                Err(e) => return Err(e),
            },
            Some(Exposure::Medication { .. }) if !access.reads(PrivacyDomain::Health) => {
                exposure_kept_back = true;
                None
            }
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
        // A deciding measure that has since been deleted decides nothing, and
        // the rest are judged as where none was named. One that is only hidden
        // from this caller still decides.
        let deciding = match held.deciding {
            Some(id) if self.tracker_if_there(id)?.is_none() => None,
            named => named,
        };
        let inconclusive_because =
            why_inconclusive(deciding, &measures, exposure.as_ref(), kept_back).or_else(|| {
                exposure_kept_back
                    .then(|| "whether the change was made cannot be checked here".into())
            });
        let other_changes = self.other_changes(access, &goal, held, during_span)?;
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

    /// Is there a tracker under `id` that `access` keeps from its caller, as
    /// against none at all?
    fn hidden_tracker(&self, access: &Access, id: TrackerId) -> Result<bool> {
        Ok(self.tracker_if_there(id)?.is_some_and(|tracker| !access.tracker(&tracker)))
    }

    /// The tracker under `id`, whoever may see it; `None` once it is deleted.
    fn tracker_if_there(&self, id: TrackerId) -> Result<Option<Tracker>> {
        match self.tracker(&Access::everything(), id) {
            Ok(tracker) => Ok(Some(tracker)),
            Err(Error::NotFound { .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The zone each observed event of the two windows happened in, which a
    /// point does not carry.
    fn observed_zones(
        &self,
        access: &Access,
        before: DateSpan,
        during: DateSpan,
    ) -> Result<HashMap<Origin, TimeZone>> {
        if !self.supports_observations() {
            return Ok(HashMap::new());
        }
        let query = ObservationQuery {
            from: Some(before.from.min(during.from)),
            to: Some(before.to.max(during.to)),
            app: None,
        };
        Ok(self
            .observations(access, &query)?
            .into_iter()
            .filter_map(|o| Some((o.origin, TimeZone::get(&o.tz).ok()?)))
            .collect())
    }

    /// One measure's events before and during, against its own past.
    fn event_comparison(
        &self,
        access: &Access,
        tracker: &Tracker,
        info: &MeasureInfo,
        zones: Option<&HashMap<Origin, TimeZone>>,
        before: DateSpan,
        during: DateSpan,
    ) -> Result<EventComparison> {
        let first = before
            .from
            .checked_sub(Span::new().days(by_event::HISTORY_DAYS))
            .unwrap_or(before.from);
        let query = PointQuery::of_tracker(tracker.id, first, before.to.max(during.to));
        let points = self.measured(access, &query)?;
        let own = self.zone();
        let zone = |p: &Point| {
            p.origin
                .as_ref()
                .and_then(|origin| zones?.get(origin))
                .cloned()
                .unwrap_or_else(|| own.clone())
        };
        let series = |p: &Point| self.meeting_title(access, p.origin.as_ref()?);
        let about = by_event::About { measure: &info.key, zone: &zone, series: &series };
        Ok(by_event::events(&about, &points, before, during))
    }

    /// The title of the note a meeting's numbers came from, where the caller
    /// may read notes and it is still there: one imported from another vault
    /// is not.
    fn meeting_title(&self, access: &Access, origin: &Origin) -> Option<String> {
        if !access.reads(PrivacyDomain::Notes) || origin.kind != RecordKind::Transcript.aad_word() {
            return None;
        }
        let id: TranscriptId = origin.id.parse().ok()?;
        let note = self.transcript(id).ok()?.note_id;
        Some(self.note(note).ok()?.title)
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

    /// What else happened during the trial, as far as `access` may be told
    /// of it.
    fn other_changes(
        &self,
        access: &Access,
        goal: &Goal,
        experiment: &Experiment,
        during: DateSpan,
    ) -> Result<Vec<String>> {
        let mut out = Vec::new();
        let in_during = |day: Date| day >= during.from && day <= during.to;
        if let Some(plan) = &goal.plan
            && access.reads(PrivacyDomain::Purpose)
        {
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
        if self.supports_health() && access.reads(PrivacyDomain::Health) {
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
            if other.id == experiment.id || !access.reads(PrivacyDomain::Purpose) {
                continue;
            }
            let overlaps = other.created <= during.to && other.check_by >= during.from;
            if !overlaps {
                continue;
            }
            // Its question is likely to name what it measures or changes.
            let mut names_hidden = !access.reads(PrivacyDomain::Health)
                && (matches!(other.exposure, Some(Exposure::Medication { .. }))
                    || other
                        .changes
                        .iter()
                        .any(|c| matches!(c, ExperimentChange::Medication { .. })));
            let exposed = match other.exposure {
                Some(Exposure::Tracker { id }) => Some(id),
                _ => None,
            };
            for id in measure_ids(goal, other).into_iter().chain(exposed) {
                names_hidden |= self.hidden_tracker(access, id)?;
            }
            let question = other.question.trim();
            if names_hidden {
                out.push("another experiment overlapped".into());
            } else if question.is_empty() {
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

/// Why the numbers cannot support a verdict. With a measure named to decide,
/// only its shortfall counts: the others are also looked at. Experiments from
/// before one was named need enough of every measure.
fn why_inconclusive(
    deciding: Option<TrackerId>,
    measures: &[MeasureComparison],
    exposure: Option<&ExposureNumbers>,
    kept_back: bool,
) -> Option<String> {
    if deciding.is_none() {
        if measures.is_empty() && kept_back {
            return Some("the measures are not available here".into());
        }
        return inconclusive(measures, exposure)
            .or_else(|| measures.iter().find_map(|m| m.events.as_ref()?.too_few.clone()));
    }
    let Some(decider) = measures.iter().find(|m| m.decides) else {
        return Some("the deciding measure is not available here".into());
    };
    match &decider.events {
        Some(events) => events.too_few.clone().or_else(|| too_little_kept(exposure)),
        None => inconclusive(std::slice::from_ref(decider), exposure),
    }
}

fn too_little_kept(exposure: Option<&ExposureNumbers>) -> Option<String> {
    exposure
        .filter(|e| e.ratio < MIN_EXPOSURE)
        .map(|_| "the change was kept on fewer than 70% of days".into())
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
    too_little_kept(exposure)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::Sample;

    fn measure(before: u32, during: u32, decides: bool) -> MeasureComparison {
        let days = |days| Sample { days, mean: None, sd: None };
        MeasureComparison {
            tracker_id: TrackerId::new(),
            name: "A".into(),
            unit: String::new(),
            before: days(before),
            during: days(during),
            change: None,
            effect: None,
            decides,
            events: None,
        }
    }

    #[test]
    fn an_experiment_that_names_no_deciding_measure_needs_enough_of_every_one() {
        let measures = [measure(9, 9, false), measure(9, 3, false)];
        assert_eq!(
            why_inconclusive(None, &measures, None, false).as_deref(),
            Some("fewer than 7 days during")
        );
        assert_eq!(
            why_inconclusive(None, &[], None, false).as_deref(),
            Some("nothing is measured")
        );
        // The same numbers, with the first named to decide.
        let measures = [measure(9, 9, true), measure(9, 3, false)];
        assert_eq!(why_inconclusive(Some(measures[0].tracker_id), &measures, None, false), None);
        let poorly = ExposureNumbers { expected: 10, done: 6, ratio: 0.6 };
        assert_eq!(
            why_inconclusive(Some(measures[0].tracker_id), &measures, Some(&poorly), false)
                .as_deref(),
            Some("the change was kept on fewer than 70% of days")
        );
    }
}
