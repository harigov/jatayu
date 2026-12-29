//! The row a record that already says what happened makes: a notice, a run, a
//! job, a change. Each lends the row its own id.

use super::{
    Activity, ActivityKind, ActivityOutcome, ActivityPart, ActivityRecord, ActivityTold,
    MAX_DETAIL_CHARS, clip,
};
use crate::agent::changes::{Change, ChangeArea, RecordRef};
use crate::job::{Job, JobOutput, JobStatus};
use crate::notice::{Notice, Urgency};
use crate::routine::{Outcome, RoutineRun};

impl From<&RecordRef> for ActivityRecord {
    fn from(record: &RecordRef) -> Self {
        // The words change events use, which the interface opens records by.
        let (kind, id) = match record {
            RecordRef::Memory(id) => ("memory", id.to_string()),
            RecordRef::MemoryTopic(id) => ("memoryTopic", id.to_string()),
            RecordRef::Task(id) => ("task", id.to_string()),
            RecordRef::Block(id) => ("block", id.to_string()),
            RecordRef::Note(id) => ("note", id.to_string()),
            RecordRef::Goal(id) => ("goal", id.to_string()),
            RecordRef::Event(id) => ("event", id.to_string()),
        };
        ActivityRecord { kind: kind.into(), id }
    }
}

/// The app a change is about, as the interface names it.
fn app_of(change: &Change) -> &'static str {
    match change.area {
        ChangeArea::Memory => "assistant",
        ChangeArea::Goal => "todo",
        ChangeArea::Schedule if change.touches_events() => "calendar",
        ChangeArea::Schedule => "todo",
    }
}

impl ActivityPart {
    pub fn of_change(change: &Change) -> Self {
        let mut part = ActivityPart::new(change.at, &change.summary);
        part.app = app_of(change).into();
        part.record = change.records().first().map(ActivityRecord::from);
        part.change = Some(change.id);
        part
    }
}

impl Activity {
    /// A change made outside a run: a job's, or an answered request's.
    pub fn of_change(change: &Change) -> Self {
        let mut row = Activity::new(ActivityKind::Work, change.at, &change.summary);
        row.id = (*change.id.as_uuid()).into();
        row.app = app_of(change).into();
        row.why = clip(&change.why, MAX_DETAIL_CHARS);
        row.add(ActivityPart::of_change(change));
        row
    }

    /// A run that is over, with the changes it made. `None` for one still
    /// going.
    pub fn of_run(run: &RoutineRun, changes: &[Change]) -> Option<Self> {
        if !run.outcome.is_finished() {
            return None;
        }
        let name = match run.routine_name.trim() {
            "" => "A routine",
            name => name,
        };
        let text = match (&run.outcome, changes.len()) {
            (Outcome::Failed, _) => format!("{name} could not finish"),
            (Outcome::Skipped, _) => format!("{name} did not run"),
            (_, 0) => name.to_string(),
            (_, 1) => format!("{name}: 1 change"),
            (_, n) => format!("{name}: {n} changes"),
        };
        // When it ended, which is when the person was told: one begun a month
        // ago is not a month down the list, nor let go of as it is written.
        let at = run.finished_at.unwrap_or(run.started_at);
        let mut row = Activity::new(ActivityKind::Work, at, text).by(name);
        row.id = (*run.id.as_uuid()).into();
        row.outcome = match run.outcome {
            Outcome::Failed => ActivityOutcome::Failed,
            Outcome::Skipped => ActivityOutcome::Stopped,
            _ => ActivityOutcome::Done,
        };
        let said = match &run.brief {
            Some(brief) if !brief.headline.trim().is_empty() => &brief.headline,
            _ => &run.summary,
        };
        let detail = if run.outcome == Outcome::Done { said } else { &run.reason };
        row.detail = clip(detail, MAX_DETAIL_CHARS);
        row.why = clip(run.subject.as_deref().unwrap_or_default(), MAX_DETAIL_CHARS);
        for change in changes.iter().rev() {
            row.add(ActivityPart::of_change(change));
        }
        row.source = "run".into();
        row.run = Some(run.id);
        row.conversation = run.conversation_id;
        Some(row)
    }

    /// Background work that is over.
    pub fn of_job(job: &Job) -> Option<Self> {
        if !job.status.is_finished() {
            return None;
        }
        let what = format!("{}: {}", job.kind.label(), job.title());
        // When it ended, as a run's is.
        let at = job.finished_at.or(job.started_at).unwrap_or(job.created_at);
        let mut row = Activity::new(ActivityKind::Work, at, what).by(job.kind.label());
        row.id = (*job.id.as_uuid()).into();
        row.outcome = match job.status {
            JobStatus::Failed => ActivityOutcome::Failed,
            JobStatus::Done => ActivityOutcome::Done,
            _ => ActivityOutcome::Stopped,
        };
        let detail = if row.outcome == ActivityOutcome::Done { &job.summary } else { &job.reason };
        row.detail = clip(detail, MAX_DETAIL_CHARS);
        for update in &job.updates {
            row.add(ActivityPart::new(update.at, &update.text));
        }
        for JobOutput::Note { note_id } in &job.outputs {
            let mut part = ActivityPart::new(at, "Wrote a note");
            part.app = "notes".into();
            part.record = Some(ActivityRecord { kind: "note".into(), id: note_id.to_string() });
            row.add(part);
        }
        row.source = "job".into();
        row.job = Some(job.id);
        row.conversation = job.conversation_id.or(job.asked_in);
        Some(row)
    }

    /// Something the person was told.
    pub fn of_notice(notice: &Notice) -> Self {
        let mut row = Activity::new(ActivityKind::Notice, notice.created_at, &notice.title);
        row.id = (*notice.id.as_uuid()).into();
        if notice.text.trim() != notice.title.trim() {
            row.detail = clip(&notice.text, MAX_DETAIL_CHARS);
        }
        row.source = notice.source.clone();
        row.app = crate::notice::app_for_key(notice.key.as_deref(), notice.domain.as_deref())
            .unwrap_or_default()
            .into();
        row.domain = notice.domain.clone();
        if notice.failed {
            row.outcome = ActivityOutcome::Failed;
        }
        row.asks = notice.asks();
        row.weighty = notice.urgency >= Urgency::High || row.asks;
        row.answer = notice.answer.as_ref().map(|a| clip(&a.value, 200)).unwrap_or_default();
        row.told = notice
            .deliveries
            .iter()
            .map(|d| ActivityTold { channel: d.channel, at: d.at, ok: d.ok })
            .collect();
        row.job = notice.job;
        row.run = notice.run;
        row.conversation = notice.conversation;
        row.opens = Some(notice.address());
        // A question is a thing of its own, whatever work asked it; what only
        // says how that work went is drawn on the work.
        if !row.asks {
            let work = notice.run.map(|r| *r.as_uuid()).or(notice.job.map(|j| *j.as_uuid()));
            row.about = work.map(Into::into);
        }
        row
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::RoutineRunId;
    use crate::job::{Job, JobStatus};

    #[test]
    fn work_still_going_has_no_row_and_what_is_over_keeps_its_id() {
        let mut job = Job::research("heat pumps", "", None);
        assert_eq!(Activity::of_job(&job), None);
        job.status = JobStatus::Done;
        job.summary = "Two are worth a look.".into();
        let row = Activity::of_job(&job).unwrap();
        assert_eq!(row.id.as_uuid(), job.id.as_uuid());
        assert_eq!(row.text, "Research: heat pumps");
        assert_eq!(row.detail, "Two are worth a look.");
    }

    #[test]
    fn a_notice_about_a_run_is_drawn_on_it_unless_it_asks() {
        let now = "2026-12-28T02:04:00Z".parse().unwrap();
        let run = RoutineRunId::new();
        let mut notice =
            Notice::new("schedule", "Rescheduled for you", "Moved it", Urgency::Low, now);
        notice.run = Some(run);
        let row = Activity::of_notice(&notice);
        assert_eq!(row.about.map(|a| *a.as_uuid()), Some(*run.as_uuid()));
        assert_eq!((row.text.as_str(), row.detail.as_str()), ("Rescheduled for you", "Moved it"));
        notice.answers = vec![crate::notice::NoticeAnswer::new("Yes", "yes")];
        let asked = Activity::of_notice(&notice);
        assert!(asked.asks && asked.about.is_none());
    }
}
