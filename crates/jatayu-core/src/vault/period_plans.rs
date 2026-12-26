//! Plans for a week, a month, a quarter or a year -- see
//! [`crate::period_plan`].
//!
//! They are entries of one journal, so everything an entry has (the editor,
//! search, Recently deleted, a conflict told rather than written over) they
//! have too. What is here is the rest: the journal itself, which plan is for
//! which period, and the marks only the vault may put on one.

use jiff::Timestamp;
use jiff::civil::Date;

use super::{Unlocked, Vault};
use crate::error::{Error, Result};
use crate::files::{RefKind, RefOwner};
use crate::id::{EntryId, JournalId};
use crate::model::{Entry, EntrySummary, Journal};
use crate::period_plan::{EntryPlan, MAX_PERIOD_PLAN_CHARS, PLANS_JOURNAL_NAME};
use crate::record::RecordKind;
use crate::richtext::RichDoc;
use crate::store::{EntryQuery, SortOrder};
use crate::timestamped::Timestamped;
use crate::tracker::Period;

/// A plan's text, on its way in. See [`Vault::write_period_plan`].
#[derive(Debug, Clone)]
pub struct PeriodPlanText<'a> {
    pub period: Period,
    /// Any day in the period.
    pub day: Date,
    /// `None` keeps the title it has, or gives a new plan the period's name.
    pub title: Option<&'a str>,
    /// Markdown.
    pub body: &'a str,
    /// The `updated_at` of the plan the caller read; `None` for a period that
    /// has no plan yet.
    pub expect: Option<Timestamp>,
}

/// A change to how far a plan has got, or to what it is for. See
/// [`Vault::mark_period_plan`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanMark {
    /// This page is the plan for the `period` that `day` falls in.
    For { period: Period, day: Date },
    /// The person agreed to it, on this day.
    Agreed(Date),
    /// It is a draft again.
    Draft,
    /// It is not a plan for any period: an ordinary page.
    NotAPlan,
}

impl Vault {
    /// The journal of plans, if there has been one yet. See
    /// [`Journal::plans`]. The older, should two devices each have made one.
    pub fn plans_journal(&self) -> Result<Option<Journal>> {
        Ok(self.journals()?.into_iter().filter(|j| j.plans).min_by_key(|j| j.created_at))
    }

    /// The journal of plans, made if there is none: the first plan is what
    /// brings it into being.
    pub fn plans_journal_or_new(&self) -> Result<Journal> {
        if let Some(journal) = self.plans_journal()? {
            return Ok(journal);
        }
        self.writable()?;
        let mut journal = Journal::new(PLANS_JOURNAL_NAME).with_icon("\u{1f9ed}");
        journal.description = "Your plans for the week, the month, the quarter and the year. You \
                              and Jatayu write them together, and Jatayu always reads them."
            .into();
        journal.plans = true;
        // Looked for again, and made, under the one write lock, as the
        // assistant's own journal is.
        let made = self.write(|u| {
            let journals = u.store.list_journals()?;
            if let Some(existing) = journals.iter().filter(|j| j.plans).min_by_key(|j| j.created_at)
            {
                return Ok(existing.clone());
            }
            journal.sort_order = journals.iter().map(|j| j.sort_order).max().unwrap_or(0) + 1;
            u.store.put_journal(&journal)?;
            Ok(journal.clone())
        })?;
        if made.id == journal.id {
            self.wrote(RecordKind::Journal, made.id);
        }
        Ok(made)
    }

    /// The journals that are not the person's own writing -- the assistant's
    /// notes to itself, and the plans the two of them wrote -- for a reader
    /// that asks what the person wrote to leave out.
    pub fn journals_not_theirs(&self) -> Result<Vec<JournalId>> {
        Ok(self.journals()?.into_iter().filter(|j| j.assistant || j.plans).map(|j| j.id).collect())
    }

    /// Every period plan whose period overlaps `from..=to`, of one `period`
    /// or of all of them, newest period first; within one start, the longer
    /// period first.
    pub fn period_plans(
        &self,
        period: Option<Period>,
        from: Option<Date>,
        to: Option<Date>,
    ) -> Result<Vec<EntrySummary>> {
        let Some(journal) = self.plans_journal()? else { return Ok(Vec::new()) };
        let mut found: Vec<(EntryPlan, EntrySummary)> = self
            .entries(&EntryQuery::in_journal(journal.id))?
            .into_iter()
            .filter_map(|e| e.plan.map(|plan| (plan, e)))
            .filter(|(plan, _)| period.is_none_or(|p| p == plan.period))
            .filter(|(plan, _)| from.is_none_or(|day| plan.ends() >= day))
            .filter(|(plan, _)| to.is_none_or(|day| plan.starts <= day))
            .collect();
        found.sort_by(|(a, x), (b, y)| {
            b.starts
                .cmp(&a.starts)
                .then(b.period.days().cmp(&a.period.days()))
                .then(y.updated_at.cmp(&x.updated_at))
        });
        Ok(found.into_iter().map(|(_, e)| e).collect())
    }

    /// The plan for the `period` that `day` falls in, in full, if there is
    /// one.
    pub fn period_plan(&self, period: Period, day: Date) -> Result<Option<Entry>> {
        let Some(journal) = self.plans_journal()? else { return Ok(None) };
        let wanted = EntryPlan::draft(period, day);
        let id = self.read(|u| Ok(plan_for(u, journal.id, &wanted)?.map(|e| e.id)))?;
        id.map(|id| self.entry(id)).transpose()
    }

    /// The plans whose periods `day` falls in, in full, the longest period
    /// first: the year, the quarter, the month, the week, the day -- as many
    /// as there are. Drafts too; each says so ([`EntryPlan::status`]).
    pub fn period_plans_in_force(&self, day: Date) -> Result<Vec<Entry>> {
        let mut out = Vec::new();
        for period in Period::ALL.into_iter().rev() {
            out.extend(self.period_plan(period, day)?);
        }
        Ok(out)
    }

    /// Write the plan for a period: a new draft, or new words over the plan
    /// it has. Answers with the entry and whether it was made.
    ///
    /// Rewriting needs `expect`, the version the caller read, and is refused
    /// as [`Error::Conflict`] when the plan has changed since: the person
    /// edits these pages too, and their edit is never written over by
    /// somebody who has not seen it. An agreement stands through a rewrite.
    pub fn write_period_plan(&self, text: PeriodPlanText<'_>, tz: &str) -> Result<(Entry, bool)> {
        self.writable()?;
        check_length(text.body)?;
        if text.body.trim().is_empty() {
            return Err(Error::Invalid("a plan needs some words in it".into()));
        }
        let journal = self.plans_journal_or_new()?;
        let wanted = EntryPlan::draft(text.period, text.day);
        let body = RichDoc::from_markdown(text.body);
        body.validate()?;
        let title = text.title.map(str::trim).filter(|t| !t.is_empty());
        let (entry, created) = self.write_in(&self.gates.text, |u| {
            let (entry, created) = match plan_for(u, journal.id, &wanted)? {
                Some(found) => {
                    let mut entry = u.store.get_entry(found.id)?;
                    let Some(read) = text.expect else {
                        return Err(Error::Invalid(format!(
                            "there is already a plan for {}: read it before writing over it",
                            wanted.title()
                        )));
                    };
                    if read != entry.updated_at {
                        return Err(Error::Conflict { kind: "entry" });
                    }
                    refuse_with_files(&entry)?;
                    entry.body = body;
                    if let Some(title) = title {
                        entry.title = title.to_string();
                    }
                    entry.touch();
                    u.store.put_entry_if(&entry, Some(read))?;
                    (entry, false)
                }
                None => {
                    // They deleted the plan the caller read.
                    if text.expect.is_some() {
                        return Err(Error::Conflict { kind: "entry" });
                    }
                    let mut entry = Entry::new(journal.id, tz);
                    entry.local_date = wanted.starts;
                    entry.title = title.map_or_else(|| wanted.title(), str::to_string);
                    entry.body = body;
                    entry.plan = Some(wanted);
                    u.store.put_entry_if(&entry, None)?;
                    (entry, true)
                }
            };
            u.index.put_entry(&entry);
            Ok((entry, created))
        })?;
        self.track_file_refs(RefOwner::new(RefKind::Entry, entry.id), entry.body.file_refs());
        self.wrote(RecordKind::Entry, entry.id);
        if created && text.period == Period::Week {
            self.keep_first_draft(entry.id, &entry.body.to_markdown(), entry.created_at);
        }
        Ok((entry, created))
    }

    /// Put a look back at the end of a plan, under a heading of its own, and
    /// mark the plan reviewed on `today`. What the plan said stays as it was:
    /// it is what the look back is measured against. A second look back is
    /// added after the first.
    pub fn review_period_plan(
        &self,
        id: EntryId,
        review: &str,
        today: Date,
        expect: Timestamp,
    ) -> Result<Entry> {
        let review = review.trim();
        if review.is_empty() {
            return Err(Error::Invalid("a look back needs some words in it".into()));
        }
        self.change_plan_entry(id, Some(expect), |_, entry, plan| {
            refuse_with_files(entry)?;
            let was = entry.body.to_markdown();
            let text = format!(
                "{}\n\n## How it went ({})\n\n{review}",
                was.trim_end(),
                today.strftime("%b %-d, %Y")
            );
            check_length(&text)?;
            entry.body = RichDoc::from_markdown(&text);
            plan.reviewed = Some(today);
            Ok(())
        })
    }

    /// Mark a plan agreed on `today`, in the version they said yes to: a page
    /// changed since is refused as [`Error::Conflict`], because nobody has
    /// agreed to what it says now.
    pub fn agree_period_plan(&self, id: EntryId, today: Date, read: Timestamp) -> Result<Entry> {
        let entry = self.change_plan_entry(id, Some(read), |_, _, plan| {
            plan.agreed = Some(today);
            Ok(())
        })?;
        self.learn_from_agreed_plan(entry.id, &entry.body.to_markdown(), Timestamp::now());
        Ok(entry)
    }

    /// Say what a page in the journal of plans is for, or how far it has got.
    pub fn mark_period_plan(&self, id: EntryId, mark: PlanMark) -> Result<Entry> {
        match mark {
            PlanMark::Agreed(day) => {
                let entry = self.change_plan_entry(id, None, |_, _, plan| {
                    plan.agreed = Some(day);
                    Ok(())
                })?;
                let agreed = entry.body.to_markdown();
                self.learn_from_agreed_plan(entry.id, &agreed, Timestamp::now());
                Ok(entry)
            }
            PlanMark::Draft => self.change_plan_entry(id, None, |_, _, plan| {
                plan.agreed = None;
                plan.reviewed = None;
                Ok(())
            }),
            PlanMark::NotAPlan => self.change_entry_plan(id, None, |_, entry| {
                entry.plan = None;
                Ok(())
            }),
            PlanMark::For { period, day } => {
                let journal = self.plans_journal()?.map(|j| j.id);
                let wanted = EntryPlan::draft(period, day);
                self.change_entry_plan(id, None, |u, entry| {
                    if Some(entry.journal_id) != journal {
                        return Err(Error::Invalid(format!(
                            "only a page in {PLANS_JOURNAL_NAME} can be the plan for a period: \
                             move it there first"
                        )));
                    }
                    if entry.plan.is_some_and(|plan| plan.same_period(&wanted)) {
                        return Ok(());
                    }
                    if plan_for(u, entry.journal_id, &wanted)?.is_some() {
                        return Err(Error::Invalid(format!(
                            "there is already a plan for {}",
                            wanted.title()
                        )));
                    }
                    entry.plan = Some(wanted);
                    entry.local_date = wanted.starts;
                    Ok(())
                })
            }
        }
    }

    /// [`Vault::change_entry_plan`] for a page that has to be a plan already.
    fn change_plan_entry(
        &self,
        id: EntryId,
        expect: Option<Timestamp>,
        change: impl FnOnce(&Unlocked, &mut Entry, &mut EntryPlan) -> Result<()>,
    ) -> Result<Entry> {
        self.change_entry_plan(id, expect, |u, entry| {
            let Some(mut plan) = entry.plan else {
                return Err(Error::Invalid(
                    "that page isn’t the plan for any period: say which period it is for first"
                        .into(),
                ));
            };
            change(u, entry, &mut plan)?;
            entry.plan = Some(plan);
            Ok(())
        })
    }

    /// Read an entry, change it, and save it, under one hold of the gate its
    /// other writers take -- so nothing written in between is lost.
    fn change_entry_plan(
        &self,
        id: EntryId,
        expect: Option<Timestamp>,
        change: impl FnOnce(&Unlocked, &mut Entry) -> Result<()>,
    ) -> Result<Entry> {
        self.writable()?;
        let entry = self.write_in(&self.gates.text, |u| {
            let mut entry = u.store.get_entry(id)?;
            let read = entry.updated_at;
            if expect.is_some_and(|expect| expect != read) {
                return Err(Error::Conflict { kind: "entry" });
            }
            change(u, &mut entry)?;
            entry.touch();
            u.store.put_entry_if(&entry, Some(read))?;
            u.index.put_entry(&entry);
            Ok(entry)
        })?;
        self.track_file_refs(RefOwner::new(RefKind::Entry, entry.id), entry.body.file_refs());
        self.wrote(RecordKind::Entry, entry.id);
        Ok(entry)
    }
}

/// `entry` as it may be saved by anyone but this module: with the mark that is
/// stored, whatever the copy says, and none once it is out of the journal of
/// plans. See [`EntryPlan`].
pub(super) fn keeping_plan(u: &Unlocked, entry: &Entry) -> Result<Entry> {
    let mut entry = entry.clone();
    entry.plan = match u.store.get_entry(entry.id) {
        Ok(stored) => stored.plan,
        Err(Error::NotFound { .. }) => None,
        Err(e) => return Err(e),
    };
    if entry.plan.is_some()
        && !u.store.list_journals()?.iter().any(|j| j.id == entry.journal_id && j.plans)
    {
        entry.plan = None;
    }
    Ok(entry)
}

/// The plan `journal` holds for the period `wanted` names. Should there be two
/// -- one put back from Recently deleted -- the one that got furthest, then
/// the one changed last.
fn plan_for(u: &Unlocked, journal: JournalId, wanted: &EntryPlan) -> Result<Option<EntrySummary>> {
    Ok(u.store
        .list_entries(&EntryQuery { sort: SortOrder::DateDesc, ..EntryQuery::in_journal(journal) })?
        .into_iter()
        .filter(|e| e.plan.is_some_and(|plan| plan.same_period(wanted)))
        .max_by_key(|e| (e.plan.is_some_and(|plan| plan.agreed.is_some()), e.updated_at)))
}

/// Markdown cannot carry a photograph back into the page, so a page that has
/// one is not rewritten from it.
fn refuse_with_files(entry: &Entry) -> Result<()> {
    if entry.body.blob_refs().is_empty() && entry.body.file_refs().is_empty() {
        return Ok(());
    }
    Err(Error::Invalid(
        "this plan has photographs or files in it, and rewriting it would take them off the page. \
         Say what to change and let its owner edit it."
            .into(),
    ))
}

fn check_length(markdown: &str) -> Result<()> {
    let chars = markdown.chars().count();
    if chars > MAX_PERIOD_PLAN_CHARS {
        return Err(Error::Invalid(format!(
            "the plan is {chars} characters; the limit is {MAX_PERIOD_PLAN_CHARS}. Keep what \
             matters most"
        )));
    }
    Ok(())
}
