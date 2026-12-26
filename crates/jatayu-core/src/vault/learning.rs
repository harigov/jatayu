//! Prompts that learn, as the vault sees them: what each has learned, and the
//! cases it learns from. See [`crate::learning`].
//!
//! A case is kept here, in the vault call that does the thing -- an answer to
//! a suggestion, a change put back, a block moved by its owner -- so every way
//! of doing it is evidence, whichever screen, phone or tool it came from. None
//! of it can fail what the person was doing: a case not kept is a line not
//! learned, and nothing else.

use std::collections::HashSet;
use std::sync::PoisonError;

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Span, Timestamp};

use super::Vault;
use crate::agent::changes::{Change, ChangeArea, ChangeQuery, RecordRef};
use crate::error::{Error, Result};
use crate::id::{AccountId, BlockId, EntryId, LessonId, NoteId, TaskId};
use crate::learning::numbers::{self, PlanNumbers};
use crate::learning::{
    Act, COUNTED_DAYS, CaseFacts, CaseSource, KEEP_DAYS, KeptDraft, Learnable, Learned,
    LearnedView, LearningCase, Lesson, MAX_LINE_CHARS, MAX_OWN_LINES, Needs, PartOfDay, Section,
    Version, checks,
};
use crate::proposal::{
    DeclineReason, Outcome, Proposal, ProposalKind, ProposalSource, ProposedRecord,
};
use crate::store::proposals::ProposalQuery;
use crate::store::tasks::{BlockQuery, TaskQuery};
use crate::task::{Assignee, Task, TaskStatus, TimeBlock};

impl Vault {
    // ---- what was learned -----------------------------------------------

    /// What `prompt` has learned, and everything kept with it.
    pub fn learned(&self, prompt: Learnable) -> Result<Learned> {
        Ok(self.read(|u| u.store.learned(prompt))?.unwrap_or_else(|| Learned::new(prompt)))
    }

    /// The learned section `prompt` carries: empty when nothing was learned,
    /// or when it cannot be read, and then the prompt is what it always was.
    pub fn learned_section(&self, prompt: Learnable) -> Section {
        self.learned(prompt).map(|l| l.section()).unwrap_or_default()
    }

    /// Read what `prompt` has learned, change it, and save it, with no other
    /// such change in between. Saves only when `change` changed something,
    /// and nothing at all when it fails.
    pub fn change_learned<T>(
        &self,
        prompt: Learnable,
        change: impl FnOnce(&mut Learned) -> Result<T>,
    ) -> Result<T> {
        let _writing = self.edit_locks.learned.lock().unwrap_or_else(PoisonError::into_inner);
        self.writable()?;
        let before = self.learned(prompt)?;
        let mut learned = before.clone();
        let out = change(&mut learned)?;
        if learned != before {
            self.read(|u| u.store.put_learned(&learned))?;
        }
        Ok(out)
    }

    /// Forget what `prompt` learned and every case it learned from. The
    /// person's own lines stay.
    pub fn forget_learned(&self, prompt: Learnable, now: Timestamp) -> Result<()> {
        self.change_learned(prompt, |l| {
            l.forget(now);
            Ok(())
        })?;
        self.drop_cases(prompt, |_| true)
    }

    /// What the page shows of `prompt`. `cannot` is why nothing can be learned
    /// for it, which only the service knows.
    pub fn learned_view(
        &self,
        prompt: Learnable,
        cannot: Option<String>,
        now: Timestamp,
    ) -> Result<LearnedView> {
        let since = now - SignedDuration::from_hours(24 * COUNTED_DAYS);
        let recent = self.learning_cases(prompt, Some(since))?;
        Ok(LearnedView::new(&self.learned(prompt)?, &recent, cannot))
    }

    // ---- the cases --------------------------------------------------------

    /// `prompt`'s cases since `since`, oldest first.
    pub fn learning_cases(
        &self,
        prompt: Learnable,
        since: Option<Timestamp>,
    ) -> Result<Vec<LearningCase>> {
        self.read(|u| u.store.learning_cases(prompt, since))
    }

    /// Keep one case, unless the prompt it is for is switched off or its
    /// evidence may not be kept. [`LearningCase::version`] is the caller's to
    /// say: the one in force when Jatayu made what it is about
    /// ([`Learned::version_at`]).
    pub fn keep_case(&self, case: LearningCase) -> Result<()> {
        self.writable()?;
        let learned = self.learned(case.prompt)?;
        if learned.off || !self.may_keep(case.prompt) {
            return Ok(());
        }
        self.read(|u| u.store.put_learning_case(&case))
    }

    /// Save a case already kept: a label given to it, or what the person did
    /// with it since.
    pub fn update_case(&self, case: &LearningCase) -> Result<()> {
        self.writable()?;
        self.read(|u| u.store.put_learning_case(case))
    }

    /// Whether `prompt`'s evidence may be kept at all. Mail asks each account
    /// as well, where its cases are read (`jatayu_service::learning`).
    fn may_keep(&self, prompt: Learnable) -> bool {
        match prompt.spec().needs {
            Needs::Assistant => self.agent_settings().is_ok_and(|s| s.enabled),
            Needs::MailWriting => true,
        }
    }

    /// Cases past their year go, and the versions with them.
    pub fn purge_learning(&self, now: Timestamp) -> Result<u64> {
        self.writable()?;
        for prompt in Learnable::ALL {
            self.change_learned(prompt, |l| {
                l.let_go_of_old(now);
                Ok(())
            })?;
        }
        let before = now - SignedDuration::from_hours(24 * KEEP_DAYS);
        self.read(|u| u.store.purge_learning_cases(before))
    }

    fn drop_cases(&self, prompt: Learnable, gone: impl Fn(&LearningCase) -> bool) -> Result<()> {
        for case in self.learning_cases(prompt, None)? {
            if gone(&case) {
                self.read(|u| u.store.delete_learning_case(case.id))?;
            }
        }
        Ok(())
    }

    /// The cases drawn from a meeting go with its note, and so does what was
    /// to be told of the steps left in it.
    pub(super) fn forget_cases_of_note(&self, id: NoteId) {
        let gone = |c: &LearningCase| c.source == Some(CaseSource::Meeting { note: id });
        self.quietly("a meeting", self.drop_cases(Learnable::MeetingSteps, gone));
        let news = self.change_learned(Learnable::MeetingSteps, |l| {
            l.let_go_of_note(id);
            Ok(())
        });
        self.quietly("a meeting's steps", news);
    }

    /// A deleted plan takes what it taught with it, and its first draft.
    pub(super) fn forget_plan(&self, id: EntryId) {
        let gone = |c: &LearningCase| c.source == Some(CaseSource::Plan { entry: id });
        self.quietly("a plan", self.drop_cases(Learnable::WeekPlan, gone));
        let draft = self.change_learned(Learnable::WeekPlan, |l| {
            l.drafts.retain(|d| d.entry != id);
            Ok(())
        });
        self.quietly("a plan's first draft", draft);
    }

    /// The cases drawn from an account's mail go with it. What was learned
    /// stays: it says how the person writes, and never what a mail said.
    pub(super) fn forget_cases_of_account(&self, id: AccountId) {
        let gone = |c: &LearningCase| matches!(c.source, Some(CaseSource::Mail { account, .. }) if account == id);
        self.quietly("an account", self.drop_cases(Learnable::MailReplies, gone));
    }

    /// The cases whose mail has gone from the vault go too. Asked before the
    /// cases are read, since mail leaves by more doors than one.
    pub fn forget_cases_of_gone_mail(&self) -> Result<()> {
        self.drop_cases(Learnable::MailReplies, |c| match c.source {
            Some(CaseSource::Mail { message, .. }) => {
                matches!(self.mail_message(message), Err(Error::NotFound { .. }))
            }
            _ => false,
        })
    }

    /// Note what went wrong with evidence and carry on.
    fn quietly(&self, what: &str, done: Result<()>) {
        match done {
            Ok(()) | Err(Error::Unsupported(_)) => {}
            Err(e) => tracing::debug!(error = %e, what, "could not keep or let go of a case"),
        }
    }

    // ---- where cases come from ------------------------------------------------

    /// The person answered a suggestion: `saved` is what it became when they
    /// said yes.
    pub(super) fn learn_from_answer(&self, proposal: &Proposal, saved: Option<&ProposedRecord>) {
        let Some(case) = case_of_answer(proposal, saved) else { return };
        let case = at_version(self, case, proposal.made_at);
        self.quietly("an answer to a suggestion", self.keep_case(case));
    }

    /// [`Vault::learn_from_answer`] for a mail the person sent from a
    /// suggestion, which the service closes and not the vault.
    pub fn learn_from_sent_suggestion(&self, proposal: &Proposal) {
        self.learn_from_answer(proposal, None);
    }

    /// The cases to be had from suggestions answered before any were kept, for
    /// a first pass to begin from. One turned down with words of its own is
    /// passed over: that is also how one that could no longer be done was
    /// closed. So is one they changed first when what they made of it cannot
    /// be read any more, and one from a meeting whose note has gone.
    pub fn cases_so_far(&self, prompt: Learnable) -> Result<Vec<LearningCase>> {
        let mut out = Vec::new();
        for proposal in self.proposals(&ProposalQuery::default())? {
            let saved = match &proposal.outcome {
                Outcome::Declined { reason: Some(DeclineReason::Other { .. }), .. } => continue,
                Outcome::Accepted { saved_as, edited: true, .. } => {
                    match self.saved_record(proposal.kind, saved_as) {
                        Some(record) => Some(record),
                        None => continue,
                    }
                }
                _ => None,
            };
            let case = case_of_answer(&proposal, saved.as_ref()).filter(|c| c.prompt == prompt);
            let still_there = |c: &LearningCase| match c.source {
                Some(CaseSource::Meeting { note }) => self.note(note).is_ok(),
                _ => true,
            };
            out.extend(case.filter(still_there));
        }
        out.sort_by_key(|c| c.at);
        Ok(out)
    }

    /// What an accepted suggestion became, as it is now. `None` when it has
    /// gone, or is of a kind that is not looked up by its id.
    fn saved_record(&self, kind: ProposalKind, saved_as: &str) -> Option<ProposedRecord> {
        match kind {
            ProposalKind::Task => {
                let task = self.task(TaskId::parse(saved_as).ok()?).ok()?;
                Some(ProposedRecord::Task(Box::new(task)))
            }
            ProposalKind::Block => {
                self.block(BlockId::parse(saved_as).ok()?).ok().map(ProposedRecord::Block)
            }
            ProposalKind::Note => {
                self.note(NoteId::parse(saved_as).ok()?).ok().map(ProposedRecord::Note)
            }
            _ => None,
        }
    }

    /// The person put back something a run had changed on their schedule.
    pub(super) fn learn_from_undo(&self, change: &Change, now: Timestamp) {
        if change.area != ChangeArea::Schedule || change.run_id.is_none() {
            return;
        }
        let case = LearningCase::new(Learnable::DayPlan, Act::PutBack, now).made(&change.summary);
        self.quietly("a change put back", self.keep_case(at_version(self, case, change.at)));
    }

    /// The person moved a block by hand. Evidence only when Jatayu had put it
    /// where it was, and only the first time.
    pub(super) fn learn_from_moved_block(&self, was: &TimeBlock, is: &TimeBlock, now: Timestamp) {
        if was.pinned || !self.jatayu_scheduled(RecordRef::Block(was.id), now) {
            return;
        }
        let name = self.block_name(is);
        let case = LearningCase::new(Learnable::DayPlan, Act::Moved, now)
            .made(format!("{name}, {}", when(was)))
            .became(format!("{name}, {}", when(is)))
            .facts(block_facts(was));
        self.quietly(
            "a block moved by hand",
            self.keep_case(at_version(self, case, was.updated_at)),
        );
    }

    /// The person gave a task another day by hand, after Jatayu had moved it.
    /// Only the first time, as for a block: a day they gave it themselves is
    /// pinned, and is theirs to change their mind about.
    pub(super) fn learn_from_moved_task(&self, was: &Task, is: &Task, now: Timestamp) {
        let days = |t: &Task| (t.start_date, t.due_date);
        if days(was) == days(is)
            || was.pins.time
            || !self.jatayu_scheduled(RecordRef::Task(was.id), now)
        {
            return;
        }
        let case = LearningCase::new(Learnable::DayPlan, Act::Moved, now)
            .made(task_words(was))
            .became(task_words(is));
        self.quietly(
            "a task moved by hand",
            self.keep_case(at_version(self, case, was.updated_at)),
        );
    }

    /// Whether a run of Jatayu's put a record where it is. For one that is not
    /// pinned: a pin says the person has moved it since.
    fn jatayu_scheduled(&self, record: RecordRef, now: Timestamp) -> bool {
        let query = ChangeQuery {
            since: now.checked_sub(SignedDuration::from_hours(24 * 30)).ok(),
            area: Some(ChangeArea::Schedule),
            ..ChangeQuery::default()
        };
        let changed = self.changes(&query).is_ok_and(|changes| {
            changes.iter().any(|c| c.run_id.is_some() && c.records().contains(&record))
        });
        changed || self.accepted_from_a_run(record)
    }

    /// Whether the person accepted it as a suggestion a run had made.
    fn accepted_from_a_run(&self, record: RecordRef) -> bool {
        let RecordRef::Block(id) = record else { return false };
        self.proposals(&ProposalQuery {
            kinds: vec![ProposalKind::Block],
            ..ProposalQuery::default()
        })
        .is_ok_and(|all| {
            all.iter().any(|p| {
                matches!(p.made_by, Some(ProposalSource::Run { .. }))
                    && matches!(&p.outcome, Outcome::Accepted { saved_as, .. } if *saved_as == id.to_string())
            })
        })
    }

    fn block_name(&self, block: &TimeBlock) -> String {
        let own = block.title.trim();
        if !own.is_empty() {
            return own.to_string();
        }
        let id: Option<TaskId> = block.subject.task_id();
        id.and_then(|id| self.task(id).ok()).map_or_else(|| "Time set aside".into(), |t| t.title)
    }

    /// A week's plan was written for the first time: its first draft, kept
    /// because the page is written over.
    pub(super) fn keep_first_draft(&self, entry: EntryId, text: &str, at: Timestamp) {
        let kept = self.change_learned(Learnable::WeekPlan, |l| {
            if !l.off {
                l.keep_draft(KeptDraft { entry, text: text.to_string(), at });
            }
            Ok(())
        });
        self.quietly("a first draft", kept);
    }

    /// The person agreed to a week's plan: what they agreed to beside the
    /// first draft of it.
    pub(super) fn learn_from_agreed_plan(&self, entry: EntryId, agreed: &str, now: Timestamp) {
        let draft = self.change_learned(Learnable::WeekPlan, |l| {
            let at = l.drafts.iter().position(|d| d.entry == entry);
            Ok(at.map(|at| l.drafts.remove(at)))
        });
        let Ok(Some(draft)) = draft else { return };
        let (gone, new) = crate::learning::difference(&draft.text, agreed);
        let act = if gone.is_empty() && new.is_empty() { Act::Kept } else { Act::Changed };
        let mut case = LearningCase::new(Learnable::WeekPlan, act, now)
            .made(&draft.text)
            .from(CaseSource::Plan { entry });
        if act == Act::Changed {
            // A plan is longer than a case; what they changed is the point.
            case = case.made(changed_lines(&gone, &draft.text)).became(changed_lines(&new, agreed));
        }
        self.quietly("an agreed plan", self.keep_case(at_version(self, case, draft.at)));
    }

    /// How the last weeks went against what was planned for them, counted: the
    /// sessions towards goals by when they were put, and the tasks given a
    /// day. For the prompts that plan, as numbers -- see
    /// [`crate::learning::numbers`].
    pub fn plan_numbers(&self, today: Date) -> Result<PlanNumbers> {
        let mut out = PlanNumbers::default();
        if !self.supports_tasks() {
            return Ok(out);
        }
        let from = today.checked_sub(Span::new().weeks(numbers::WEEKS)).unwrap_or(today);
        let past = |day: Date| from <= day && day < today;
        let tasks = self.tasks(&TaskQuery { has_due: Some(true), ..TaskQuery::default() })?;
        let blocks = self.blocks(&BlockQuery::between(from, today))?;
        let zone = self.agent_settings().map_or(TimeZone::UTC, |s| s.zone());
        for task in &tasks {
            let Some(day) = task.due_date else { continue };
            let done_on = task.completed_at.map(|at| at.to_zoned(zone.clone()).date());
            if task.is_session() {
                if !past(day) || task.status == TaskStatus::Cancelled {
                    continue;
                }
                let at = blocks.iter().find(|b| {
                    b.subject.task_id() == Some(task.id) && b.local_date == day && !b.all_day
                });
                let part =
                    at.map(|b| PartOfDay::of_hour(b.start.to_zoned(zone_of(b)).time().hour()));
                out.session(day.weekday(), part, task.status == TaskStatus::Done);
            } else if task.assignee == Assignee::Owner {
                let put_off = task.deferred_from.iter().filter(|d| past(**d)).count();
                out.tasks_planned += u32::try_from(put_off).unwrap_or(u32::MAX);
                if past(day) && task.status != TaskStatus::Cancelled {
                    out.tasks_planned += 1;
                    out.tasks_done += u32::from(done_on.is_some_and(|done| done <= day));
                }
            }
        }
        Ok(out)
    }

    // ---- moving mail's own notes here -------------------------------------------

    /// Carry over the notes writing help kept before there was one place for
    /// what is learned: as the first version of the section, in force as they
    /// were -- or, when the person had edited them, as lines of their own.
    /// Does nothing once it has been done, which is when the old notes are
    /// empty: something else may have begun the section first.
    pub fn carry_over_voice_notes(&self) -> Result<bool> {
        self.writable()?;
        if !self.read(|u| Ok(u.store.capabilities().mail))? {
            return Ok(false);
        }
        let first = self.read(|u| u.store.learned(Learnable::MailReplies))?.is_none();
        let mut old = self.voice_learning()?;
        let learn = self.mail_writing()?.learn;
        let notes: Vec<String> = old
            .notes
            .lines()
            .map(|l| checks::bare(l).to_string())
            .filter(|l| !l.is_empty())
            .collect();
        if notes.is_empty() && (!first || (learn && old.learned_through.is_none())) {
            return Ok(false);
        }
        let at = old.learned_at.unwrap_or_else(Timestamp::now);
        let edited = old.edited;
        self.change_learned(Learnable::MailReplies, |l| {
            if first {
                l.off = !learn;
                l.read_through = old.learned_through;
            }
            if edited {
                for note in as_own_lines(&notes) {
                    l.add_own(&note, at)?;
                }
            } else if !notes.is_empty() && l.versions.is_empty() {
                let lines: Vec<Lesson> = notes
                    .iter()
                    .map(|text| Lesson {
                        id: LessonId::new(),
                        text: text.clone(),
                        why: "Learned from the replies you sent.".into(),
                        since: at,
                        cases: Vec::new(),
                        from: Vec::new(),
                    })
                    .collect();
                l.lines.clone_from(&lines);
                l.version = 1;
                l.versions.push(Version {
                    number: 1,
                    before: Vec::new(),
                    lines,
                    changes: Vec::new(),
                    same: 0,
                    made_at: at,
                    told_at: at,
                    undone_at: None,
                });
            }
            Ok(())
        })?;
        old.notes = String::new();
        old.edited = false;
        self.save_voice_learning(&old)?;
        Ok(true)
    }
}

/// Which prompt an answer to a suggestion teaches, if any: one learner for
/// each kind of evidence. Keeping in touch proposes in code, with its own
/// cool-off, and what was put off for later in a chat was asked for there.
pub fn learns_from(proposal: &Proposal) -> Option<Learnable> {
    match (&proposal.made_by, proposal.kind) {
        (_, ProposalKind::Log) => None,
        (Some(ProposalSource::Meeting { .. }), _) => Some(Learnable::MeetingSteps),
        (Some(ProposalSource::Run { .. }), ProposalKind::Block) => Some(Learnable::DayPlan),
        (Some(ProposalSource::Run { .. }), _) => Some(Learnable::Suggestions),
        (Some(ProposalSource::KeepInTouch | ProposalSource::Conversation { .. }), _) => None,
        (None, _) => proposal.from_meeting().then_some(Learnable::MeetingSteps),
    }
}

/// The case an answered suggestion makes. `None` when it teaches nothing: not
/// answered by anybody, or closed because it could no longer be done.
pub fn case_of_answer(proposal: &Proposal, saved: Option<&ProposedRecord>) -> Option<LearningCase> {
    let prompt = learns_from(proposal)?;
    let made = proposal.payload.record().map_or_else(|| proposal.caption.clone(), record_words);
    let (act, at, became, why) = match &proposal.outcome {
        Outcome::Accepted { at, .. } => {
            let became = saved.map(record_words).filter(|b| *b != made);
            match became {
                Some(became) => (Act::Changed, *at, became, String::new()),
                None => (Act::Kept, *at, String::new(), String::new()),
            }
        }
        Outcome::Declined { at, reason } => (
            Act::Dismissed,
            *at,
            String::new(),
            reason.as_ref().map(reason_words).unwrap_or_default(),
        ),
        Outcome::Pending | Outcome::Expired { .. } => return None,
    };
    let mut facts = match proposal.payload.record() {
        Some(ProposedRecord::Block(block)) => block_facts(block),
        _ => CaseFacts::default(),
    };
    let case = LearningCase::new(prompt, act, at).became(became).why(why);
    let words = proposal.words.trim();
    let mut case = if prompt == Learnable::MeetingSteps && !words.is_empty() && words != made {
        case.made(format!("{made}\n(the notes said: {words})"))
    } else {
        case.made(&made)
    };
    if prompt == Learnable::MeetingSteps {
        facts.dated = Some(matches!(
            proposal.payload.record(),
            Some(ProposedRecord::Task(t)) if t.due_date.is_some()
        ));
        if let Some(note) = proposal
            .about
            .as_ref()
            .filter(|a| a.kind == crate::proposal::AboutKind::Note)
            .and_then(|a| NoteId::parse(&a.id).ok())
        {
            case = case.from(CaseSource::Meeting { note });
        }
    }
    Some(case.facts(facts))
}

/// `case` filed under the version in force when Jatayu made what it is about.
fn at_version(vault: &Vault, mut case: LearningCase, made_at: Timestamp) -> LearningCase {
    case.version = vault.learned(case.prompt).map(|l| l.version_at(made_at)).unwrap_or(0);
    case
}

fn reason_words(reason: &DeclineReason) -> String {
    match reason {
        DeclineReason::NotNow => "not now".into(),
        DeclineReason::WrongTime => "the wrong time".into(),
        DeclineReason::NeverThis => "never this".into(),
        DeclineReason::Other { text } => text.clone(),
    }
}

/// A proposed record in the words a case has: what it is, and when.
fn record_words(record: &ProposedRecord) -> String {
    match record {
        ProposedRecord::Task(task) => task_words(task),
        ProposedRecord::Block(block) => {
            let title = block.title.trim();
            let title = if title.is_empty() { "Time set aside" } else { title };
            format!("{title}, {}", when(block))
        }
        ProposedRecord::Memory(memory) => format!("Remember: {}", memory.text.trim()),
        ProposedRecord::Routine(routine) => format!("Routine: {}", routine.name.trim()),
        ProposedRecord::Note(note) => format!("Note: {}", note.title.trim()),
        ProposedRecord::Skill(skill) => format!("Skill: {}", skill.name.trim()),
        ProposedRecord::Log(log) => format!("Catch-up with {}", log.asked_as.trim()),
    }
}

fn task_words(task: &Task) -> String {
    let mut out = task.title.trim().to_string();
    if let Some(day) = task.start_date {
        out.push_str(&format!("; starts {}", day.strftime("%a %b %-d")));
    }
    if let Some(day) = task.due_date {
        out.push_str(&format!("; due {}", day.strftime("%a %b %-d")));
    }
    out
}

fn zone_of(block: &TimeBlock) -> TimeZone {
    TimeZone::get(&block.tz).unwrap_or(TimeZone::UTC)
}

fn when(block: &TimeBlock) -> String {
    let start = block.start.to_zoned(zone_of(block));
    if block.all_day {
        return start.strftime("%A, all day").to_string();
    }
    let end = block.end.to_zoned(zone_of(block));
    format!("{} to {}", start.strftime("%A %H:%M"), end.strftime("%H:%M"))
}

fn block_facts(block: &TimeBlock) -> CaseFacts {
    let minutes = block.end.duration_since(block.start).as_mins();
    CaseFacts {
        minutes: u32::try_from(minutes).ok().filter(|_| !block.all_day),
        ..CaseFacts::at(&block.start.to_zoned(zone_of(block)))
    }
}

/// The lines of a plan that differ, or the start of it when none are lines of
/// their own.
fn changed_lines(lines: &[String], whole: &str) -> String {
    let distinct: HashSet<&String> = lines.iter().collect();
    if distinct.is_empty() {
        return whole.lines().take(1).collect();
    }
    lines.join("\n")
}

/// Notes of theirs as lines of the length and number there may be now, with
/// all of their words: a long one becomes several, and while there are too many
/// the two shortest neighbours are put together.
fn as_own_lines(notes: &[String]) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for note in notes {
        let mut line = String::new();
        for word in note.split_whitespace() {
            // Only an address is as long as that, and a line has no use for one.
            let word: String = word.chars().take(MAX_LINE_CHARS).collect();
            let longer = line.chars().count() + 1 + word.chars().count();
            if !line.is_empty() && longer > MAX_LINE_CHARS {
                lines.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(&word);
        }
        lines.push(line);
    }
    let long = |line: &String| line.chars().count();
    while lines.len() > MAX_OWN_LINES {
        let pairs = 0..lines.len() - 1;
        let Some(at) = pairs.min_by_key(|i| long(&lines[*i]) + long(&lines[i + 1])) else { break };
        let next = lines.remove(at + 1);
        let joined = if lines[at].ends_with(['.', '!', '?', ';', ':', ',']) { " " } else { "; " };
        lines[at].push_str(joined);
        lines[at].push_str(&next);
    }
    lines
}
