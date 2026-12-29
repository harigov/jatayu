//! What happened, as the vault sees it: written as it happens, read a page at a
//! time, and let go of. See [`crate::activity`].
//!
//! Nothing here calls `wrote()`: a row is written beside the thing it is
//! about, and a command that did that thing must not be seen to touch a record
//! it never declared.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::PoisonError;

use jiff::Timestamp;

use super::Vault;
use crate::activity::events::{HeldEvent, hold};
use crate::activity::{
    Activity, ActivityBook, ActivityCursor, ActivityKind, ActivityPage, ActivityQuery,
    ActivityTold, KEEP_CHOICES, MAX_LOOKED_THROUGH,
};
use crate::agent::changes::{Change, ChangeQuery};
use crate::error::{Error, Result};
use crate::id::{ActivityId, RoutineRunId};
use crate::job::Job;
use crate::routine::RoutineRun;
use crate::store::jobs::JobQuery;
use crate::store::routines::RunQuery;

/// Rows opened at a time while looking for some.
const BATCH: u32 = 200;

/// What waits here while the vault is locked. In the clear, and so only which
/// event, when, and on what device.
pub const HELD_EVENTS_FILE: &str = "held-events.json";

impl Vault {
    /// Write down that something happened, or that a row went on.
    ///
    /// Never fails what it is about: a vault that is locked or open only for
    /// reading keeps nothing, and a row that cannot be written is logged.
    pub fn record_activity(&self, row: Activity) {
        if self.writable().is_err() || !self.is_unlocked() {
            return;
        }
        if let Err(e) = self.put_activity(row) {
            tracing::warn!(why = e.code(), "what happened could not be written down");
        }
    }

    fn put_activity(&self, row: Activity) -> Result<()> {
        let _writing = self.edit_locks.activity.lock().unwrap_or_else(PoisonError::into_inner);
        self.put_activity_locked(row)
    }

    /// [`Vault::put_activity`] with `edit_locks.activity` held.
    fn put_activity_locked(&self, mut row: Activity) -> Result<()> {
        self.read(|u| {
            // Something from before it was cleared, or past what is kept,
            // saved again: its row was let go of and stays gone.
            if u.store.activity_book()?.lets_go_of(row.at, Timestamp::now()) {
                return Ok(());
            }
            // Each write of a stretch of use is a copy of its own, and two on
            // their way at once can arrive the wrong way round.
            if row.kind == ActivityKind::Use
                && let Some(was) = u.store.activity(row.id)?
                && was.until > row.until
            {
                return Ok(());
            }
            if row.kind == ActivityKind::Work
                && let Some(was) = u.store.activity(row.id)?
            {
                // Where the person was told of some work is kept on its own
                // row, whichever of the two is written last.
                row.told = ActivityTold::both(&was.told, &row.told);
                // What a run changed is kept for a month, and its row for
                // good: saved again later, it does not lose what it said.
                if was.parts.len() > row.parts.len() {
                    (row.text, row.parts, row.more) = (was.text, was.parts, was.more);
                }
            }
            if let Some(mut work) = row.about.map(|id| u.store.activity(id)).transpose()?.flatten()
            {
                let told = ActivityTold::both(&work.told, &row.told);
                if work.told != told {
                    work.told = told;
                    u.store.put_activity(&work)?;
                }
            }
            u.store.put_activity(&row)
        })
    }

    /// The row of a run that is over.
    pub(super) fn record_run(&self, run: &RoutineRun) {
        if !run.outcome.is_finished() {
            return;
        }
        let query = ChangeQuery { run_id: Some(run.id), ..ChangeQuery::default() };
        match self.changes(&query) {
            Ok(changes) => {
                if let Some(row) = Activity::of_run(run, &changes) {
                    self.record_work(row);
                }
            }
            // Better no row than one that says it changed nothing.
            Err(e) => tracing::warn!(why = e.code(), "a run's changes could not be read"),
        }
    }

    /// The row of a job that is over.
    pub(super) fn record_job(&self, job: &Job) {
        if let Some(row) = Activity::of_job(job) {
            self.record_work(row);
        }
    }

    /// The row of work that is over, with where the person was told of it
    /// while it had no row to keep that on.
    fn record_work(&self, mut row: Activity) {
        match self.notice_log() {
            Ok(log) => {
                for notice in log.notices.iter().map(Activity::of_notice) {
                    if notice.about == Some(row.id) {
                        row.told = ActivityTold::both(&row.told, &notice.told);
                    }
                }
            }
            Err(e) => tracing::warn!(why = e.code(), "where a run was told of could not be read"),
        }
        self.record_activity(row);
    }

    /// The row of a change made outside a run. One a run made is on the run's.
    pub(super) fn record_own_change(&self, change: &Change) {
        if change.run_id.is_none() {
            self.record_activity(Activity::of_change(change));
        }
    }

    /// One row.
    pub fn activity(&self, id: ActivityId) -> Result<Activity> {
        self.read(|u| u.store.activity(id))?.ok_or_else(|| Error::not_found("activity", id))
    }

    /// A page of what happened, newest first.
    ///
    /// Words and an app are in the sealed part of a row, so each row is opened
    /// to look: at most [`MAX_LOOKED_THROUGH`], after which this answers with
    /// what it found and where to go on from.
    pub fn activities(&self, query: &ActivityQuery) -> Result<ActivityPage> {
        let words: Vec<String> =
            query.words.to_lowercase().split_whitespace().map(str::to_string).collect();
        let app = query.app.as_deref().filter(|a| !a.is_empty());
        let limit = match query.limit {
            0 => 60,
            n => n.min(200),
        } as usize;
        let mut rows = Vec::new();
        let mut cursor = query.cursor;
        let mut looked = 0;
        // Whether the work a notice is about has its row, asked once each.
        let mut written: HashMap<ActivityId, bool> = HashMap::new();
        while looked < MAX_LOOKED_THROUGH {
            let batch =
                self.read(|u| u.store.activities(&query.kinds, query.failed, cursor, BATCH))?;
            let last = batch.len() < BATCH as usize;
            for row in batch {
                looked += 1;
                cursor = Some(ActivityCursor { at: row.at, id: row.id });
                let here = app.is_none_or(|a| row.app == a || row.parts.iter().any(|p| p.app == a));
                if !here || !row.says(&words) {
                    continue;
                }
                if query.main
                    && let Some(work) = row.about
                {
                    let known = match written.get(&work) {
                        Some(known) => *known,
                        None => self.read(|u| u.store.activity(work))?.is_some(),
                    };
                    written.insert(work, known);
                    if known {
                        continue;
                    }
                }
                rows.push(row);
                if rows.len() == limit {
                    return Ok(ActivityPage { rows, next: cursor });
                }
            }
            if last {
                return Ok(ActivityPage { rows, next: None });
            }
        }
        Ok(ActivityPage { rows, next: cursor })
    }

    /// How many days of it are kept; `None` for good.
    pub fn activity_kept_for(&self) -> Result<Option<u32>> {
        Ok(self.read(|u| u.store.activity_book())?.keep_days)
    }

    /// Keep it for this many days, or for good, and let go of what is now too
    /// old. Answers with how many rows went.
    pub fn keep_activity_for(&self, days: Option<u32>, now: Timestamp) -> Result<u64> {
        if days.is_some_and(|days| !KEEP_CHOICES.contains(&days)) {
            return Err(Error::Invalid("Choose a year, 90 days, 30 days or forever.".into()));
        }
        self.change_activity_book(|book| book.keep_days = days)?;
        self.purge_old_activity(now)
    }

    /// Let go of what is past how long it is kept.
    pub fn purge_old_activity(&self, now: Timestamp) -> Result<u64> {
        self.writable()?;
        self.read(|u| match u.store.activity_book()?.keeps_from(now) {
            Some(from) => u.store.purge_activity(Some(from), None),
            None => Ok(0),
        })
    }

    /// Forget all of it except what is about security. Not in Recently
    /// deleted: a record still kept after being cleared was not cleared.
    pub fn clear_activity(&self, now: Timestamp) -> Result<u64> {
        // First, so that what is still in the vault is not written down again.
        self.change_activity_book(|book| {
            book.begun_at = book.begun_at.or(Some(now));
            book.cleared_at = Some(now);
        })?;
        self.read(|u| u.store.purge_activity(None, Some(ActivityKind::Security)))
    }

    fn change_activity_book(&self, change: impl FnOnce(&mut ActivityBook)) -> Result<()> {
        self.writable()?;
        let _writing = self.edit_locks.activity.lock().unwrap_or_else(PoisonError::into_inner);
        self.read(|u| {
            let mut book = u.store.activity_book()?;
            change(&mut book);
            u.store.put_activity_book(&book)
        })
    }

    /// The first time, write down what the vault already says happened: the
    /// notices, runs, jobs and changes it still keeps. Says whether there was
    /// anything to do.
    ///
    /// Each lends its row its own id, so one stopped half way -- the vault
    /// locked -- begins again and changes nothing it had written.
    pub fn begin_activity(&self, now: Timestamp) -> Result<bool> {
        self.writable()?;
        if self.read(|u| u.store.activity_book())?.begun_at.is_some() {
            return Ok(false);
        }
        let mut by_run: HashMap<RoutineRunId, Vec<Change>> = HashMap::new();
        for change in self.every_change()? {
            match change.run_id {
                Some(run) => by_run.entry(run).or_default().push(change),
                None => self.put_activity(Activity::of_change(&change))?,
            }
        }
        for run in self.runs(&RunQuery::default())? {
            let changes = by_run.remove(&run.id).unwrap_or_default();
            if let Some(row) = Activity::of_run(&run, &changes) {
                self.put_activity(row)?;
            }
        }
        for job in self.jobs(&JobQuery::default())? {
            if let Some(row) = Activity::of_job(&job) {
                self.put_activity(row)?;
            }
        }
        for notice in &self.notice_log()?.notices {
            self.put_activity(Activity::of_notice(notice))?;
        }
        self.change_activity_book(|book| book.begun_at = Some(now))?;
        Ok(true)
    }

    /// Keep an event about security that happened while nothing could be
    /// sealed, in a small file beside the vault's header, until the next
    /// unlock ([`Vault::take_held_events`]).
    pub fn hold_event(&self, event: HeldEvent) {
        if self.writable().is_err() {
            return;
        }
        let _writing = self.edit_locks.activity.lock().unwrap_or_else(PoisonError::into_inner);
        let mut held = self.held_events();
        hold(&mut held, event);
        let kept = serde_json::to_vec(&held).map_err(Error::from).and_then(|bytes| {
            crate::fsutil::write_atomic_private(
                &self.held_path(),
                &bytes,
                &crate::fsutil::unique_tag(),
            )
        });
        if let Err(e) = kept {
            tracing::warn!(why = e.code(), "an event could not be kept for the next unlock");
        }
    }

    /// Write down what waited for the vault to be open.
    pub fn take_held_events(&self) {
        if self.writable().is_err() || !self.is_unlocked() {
            return;
        }
        // Held throughout, so that one kept meanwhile is not forgotten unread.
        let _writing = self.edit_locks.activity.lock().unwrap_or_else(PoisonError::into_inner);
        let held = self.held_events();
        if held.is_empty() {
            return;
        }
        // Forgotten only once every one of them is a row: one that waits for
        // the next unlock is written over itself then.
        for event in &held {
            if let Err(e) = self.put_activity_locked(event.row()) {
                tracing::warn!(why = e.code(), "what happened while locked still waits");
                return;
            }
        }
        let _ = std::fs::remove_file(self.held_path());
    }

    fn held_events(&self) -> Vec<HeldEvent> {
        std::fs::read(self.held_path())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn held_path(&self) -> PathBuf {
        self.root.join(HELD_EVENTS_FILE)
    }
}
