//! Actions on many threads at once, and undoing them.

use super::super::Vault;
use super::*;
use crate::error::{Error, Result};
use crate::id::{AccountId, MailMessageId, MailboxId, OpId, ThreadId};
use crate::mail::{
    Mailbox, MailboxRole, Message, Op, OpKind, OpState, OpTarget, Origin, Thread, apply_optimistic,
};
use crate::record::RecordKind;
use crate::store::mail::{LocalChange, MailStore};
use jiff::Timestamp;

impl Vault {
    // ---- batch thread actions ----------------------------------------------
    //
    // The one entry point every write command in `jatayu_service::domains::mail`
    // that acts on a batch of threads goes through: `docs/plans/mail.md`'s
    // "What an action does" asks for one vault write per action, covering
    // both the optimistic local change and the `Op` that tells the account
    // task to make the server agree. A single [`Vault::write`] closure below
    // is what makes that literally one write -- the vault's own state lock
    // is held for the whole batch, so nothing else reading through this
    // `Vault` ever observes a thread whose local row has changed but whose
    // op has not been enqueued yet, or the other way round.

    /// Apply `kind`'s local effect to every thread in `threads`, and enqueue
    /// one [`Op`] per thread with `origin`. Returns the enqueued ops, so a
    /// command can hand back change ids without a second read.
    ///
    /// What "local effect" means depends on `kind`:
    ///
    /// * [`OpKind::MarkRead`], `MarkUnread`, `Star`, `Unstar`, `Label` and
    ///   `Unlabel` — [`apply_optimistic`] applied to every message of the
    ///   thread in turn, and each one it changed written back as
    ///   [`MailStore::set_message_flags`] or
    ///   [`MailStore::set_message_labels`] would (see `flag_changes`).
    /// * [`OpKind::Archive`], `Trash` and `Move` — the thread is hidden from
    ///   the account's Inbox mailbox (see
    ///   [`MailStore::hide_thread_from_mailbox`]) if it is filed there. A
    ///   thread reached through a view other than the inbox is not
    ///   otherwise touched locally; the sync engine's own ingest of the
    ///   op's eventual confirmation is what actually files it under its new
    ///   home.
    /// * [`OpKind::Snooze`] — [`MailStore::set_thread_snoozed_until`].
    ///
    /// Every local change and every op of the batch is one store write
    /// ([`MailStore::apply_and_enqueue`]): all of it lands, or none of it.
    ///
    /// [`OpKind::DeleteForever`] is refused with [`Error::Invalid`]: it names
    /// the messages it deletes, which [`Vault::delete_forever`] and
    /// [`Vault::empty_mailbox`] work out. [`OpKind::Send`] and
    /// [`OpKind::AppendDraft`] are refused with
    /// [`Error::Invalid`]: both target a [`crate::id::DraftId`], never a
    /// thread, and belong to [`Vault::queue_draft_send`] and
    /// [`Vault::save_draft_and_append`] instead.
    pub fn apply_thread_ops(
        &self,
        threads: &[ThreadId],
        kind: OpKind,
        origin: Origin,
    ) -> Result<Vec<Op>> {
        self.apply_thread_ops_at(threads, kind, origin, None)
    }

    /// [`Vault::apply_thread_ops`], with the server told no earlier than
    /// `not_before`: an archive or trash that can still be undone. The local
    /// change is made now either way; [`Vault::cancel_thread_moves`] takes
    /// both back while the ops wait.
    pub fn apply_thread_ops_at(
        &self,
        threads: &[ThreadId],
        kind: OpKind,
        origin: Origin,
        not_before: Option<Timestamp>,
    ) -> Result<Vec<Op>> {
        if matches!(kind, OpKind::Send | OpKind::AppendDraft | OpKind::DiscardDraft) {
            return Err(Error::Invalid(format!("{kind:?} does not target a thread")));
        }
        if matches!(kind, OpKind::DeleteForever { .. }) {
            return Err(Error::Invalid(
                "deleting for good names its messages: see Vault::delete_forever".into(),
            ));
        }
        self.writable()?;
        let ops = self.write(|u| {
            let mail = u.mail()?;
            let mut changes = Vec::new();
            let mut ops = Vec::with_capacity(threads.len());
            let mut op_for = |account: AccountId, thread: ThreadId| {
                let op = Op::new(account, kind.clone(), OpTarget::Thread(thread), origin.clone());
                ops.push(match not_before {
                    Some(not_before) => op.not_before(not_before),
                    None => op,
                });
            };
            if kind.is_flag_change() {
                for &thread_id in threads {
                    let (thread, messages) = mail.thread(thread_id)?;
                    flag_changes(&messages, &kind, &mut changes);
                    op_for(thread.account_id, thread_id);
                }
            } else {
                // An archive or a snooze needs each thread's own row, for its
                // account, and none of its messages.
                let rows: std::collections::HashMap<ThreadId, Thread> =
                    mail.threads_by_ids(threads)?.into_iter().map(|t| (t.id, t)).collect();
                let mut inboxes: std::collections::HashMap<AccountId, Option<MailboxId>> =
                    std::collections::HashMap::new();
                for &thread_id in threads {
                    let thread = rows.get(&thread_id).ok_or_else(|| {
                        Error::not_found(RecordKind::Thread.not_found_noun(), thread_id)
                    })?;
                    match &kind {
                        OpKind::Archive | OpKind::Trash | OpKind::Move { .. } => {
                            let inbox = match inboxes.get(&thread.account_id) {
                                Some(inbox) => *inbox,
                                None => {
                                    let inbox = inbox_mailbox(mail, thread.account_id)?;
                                    inboxes.insert(thread.account_id, inbox);
                                    inbox
                                }
                            };
                            match (&kind, inbox) {
                                (OpKind::Move { to }, Some(inbox)) if *to == inbox => {
                                    changes.push(LocalChange::Unhide(thread_id, inbox));
                                }
                                (_, Some(inbox)) => {
                                    changes.push(LocalChange::Hide(thread_id, inbox));
                                }
                                (_, None) => {}
                            }
                        }
                        OpKind::Snooze { until } => {
                            changes.push(LocalChange::Snooze(thread_id, Some(*until)));
                        }
                        // Flag changes took the branch above; the rest were
                        // refused before this closure.
                        OpKind::MarkRead
                        | OpKind::MarkUnread
                        | OpKind::Star
                        | OpKind::Unstar
                        | OpKind::Label { .. }
                        | OpKind::Unlabel { .. }
                        | OpKind::Send
                        | OpKind::AppendDraft
                        | OpKind::DiscardDraft
                        | OpKind::DeleteForever { .. } => {
                            unreachable!("handled above or refused before this is called")
                        }
                    }
                    op_for(thread.account_id, thread_id);
                }
            }
            // A thread the Screener held and that now leaves for somewhere
            // else is no longer waiting: drop its hold, or a later move back
            // to the Inbox would find it still hidden there. One that can
            // still be undone keeps it until the move is run
            // ([`Vault::claim_ops`]), so an Undo leaves it held.
            let undoable = not_before.is_some()
                && !changes.iter().any(|c| matches!(c, LocalChange::Unhide(..)));
            if !undoable && matches!(kind, OpKind::Archive | OpKind::Trash | OpKind::Move { .. }) {
                for thread_id in mail.screener_held_threads(threads)? {
                    mail.release_screener_thread(thread_id)?;
                }
            }
            // The whole batch -- every local change and every op -- in one
            // commit, rather than one or two per thread.
            mail.apply_and_enqueue(&changes, &ops)?;
            Ok(ops)
        })?;
        // Each thread is what every command built on this announces --
        // `mark_read`, `star`, `archive` and the rest all declare
        // `Thread/Updated` with the same thread ids their own arguments
        // named. The messages the batch rewrote underneath and
        // the `Op` each thread enqueued are exactly what `events.rs`'s
        // `Kind::Thread` is documented to fold both of into: recording them
        // here too would be truer to what was physically written, but would
        // only ever restate the same thread id a second and third time.
        for &thread_id in threads {
            self.wrote(RecordKind::Thread, thread_id);
        }
        Ok(ops)
    }

    /// Delete for good what `threads` have in any of `from` -- each a Trash
    /// or Spam, and [`Error::Invalid`] before anything is written if one is
    /// not (see [`MailboxRole::empties`]). One [`OpKind::DeleteForever`] per
    /// thread and mailbox it is listed in, naming the messages it has there
    /// now.
    ///
    /// Mailboxes rather than a role, because what is on screen decides: the
    /// "All accounts" Trash is every account's Trash at once, and an account
    /// can have two mailboxes taken for Trash. A thread listed in none of
    /// them is left alone -- a missing one, or one already waiting to be
    /// deleted -- rather than queued for nothing: the hidden marker such an
    /// op would leave behind would keep the thread out of that mailbox later,
    /// once something of it really is filed there.
    pub fn delete_forever(
        &self,
        threads: &[ThreadId],
        from: &[MailboxId],
        origin: Origin,
    ) -> Result<Vec<Op>> {
        self.writable()?;
        let ops = self.write(|u| {
            let mail = u.mail()?;
            let boxes = from.iter().map(|&id| emptiable(mail, id)).collect::<Result<Vec<_>>>()?;
            let mut ops = Vec::new();
            for from in &boxes {
                ops.extend(delete_forever_from(mail, from, Some(threads), &origin)?);
            }
            Ok(ops)
        })?;
        // Every thread asked about, as `apply_thread_ops` announces them: one
        // left alone is a reload that finds nothing changed.
        for &thread in threads {
            self.wrote(RecordKind::Thread, thread);
        }
        Ok(ops)
    }

    /// Take copies of a draft off the server: what deleting a draft from its
    /// thread does to the copies another device saved, or old autosaves. One
    /// [`OpKind::DeleteForever`] per thread and mailbox, from the account's
    /// Drafts where a copy is filed there and its All Mail otherwise (Gmail
    /// keeps an archived old copy there), which the outbox sends to Gmail's
    /// Trash or deletes elsewhere. A message that is no draft, or is filed in
    /// neither, is left alone.
    ///
    /// Nothing is hidden first, unlike [`Vault::delete_forever`]: the thread
    /// stays in Drafts with whatever draft it keeps, and the copies leave the
    /// vault once the server has them gone.
    pub fn delete_draft_copies(
        &self,
        messages: &[MailMessageId],
        origin: Origin,
    ) -> Result<Vec<Op>> {
        self.writable()?;
        let ops = self.write(|u| {
            let mail = u.mail()?;
            let mut by_place: std::collections::BTreeMap<
                (AccountId, ThreadId, MailboxId),
                Vec<MailMessageId>,
            > = std::collections::BTreeMap::new();
            for &id in messages {
                let message: Message = mail.get_message(id)?;
                let mailboxes = mail.list_mailboxes(message.account_id)?;
                let filed: Vec<&Mailbox> = mail
                    .message_locations(id)?
                    .into_iter()
                    .filter_map(|(mailbox, _)| mailboxes.iter().find(|m| m.id == mailbox))
                    .collect();
                let in_drafts = filed.iter().any(|m| m.role == MailboxRole::Drafts);
                if !message.flags.draft && !in_drafts {
                    continue;
                }
                let from = filed
                    .iter()
                    .find(|m| m.role == MailboxRole::Drafts)
                    .or_else(|| filed.iter().find(|m| m.role == MailboxRole::All));
                if let Some(from) = from {
                    by_place
                        .entry((message.account_id, message.thread_id, from.id))
                        .or_default()
                        .push(id);
                }
            }
            let mut ops = Vec::with_capacity(by_place.len());
            for ((account, thread, from), messages) in by_place {
                let op = Op::new(
                    account,
                    OpKind::DeleteForever { from, messages },
                    OpTarget::Thread(thread),
                    origin.clone(),
                );
                mail.enqueue_op(&op)?;
                ops.push(op);
            }
            Ok(ops)
        })?;
        for op in &ops {
            if let OpTarget::Thread(thread) = op.target {
                self.wrote(RecordKind::Thread, thread);
            }
        }
        Ok(ops)
    }

    /// Delete for good every thread listed in `mailbox`, which must be a
    /// Trash or Spam ([`Error::Invalid`] otherwise) -- "Empty Trash". One
    /// [`OpKind::DeleteForever`] per thread, so the outbox sends them the way
    /// it sends any bulk action: a run of them together, a `SELECT` and a few
    /// commands for the lot.
    ///
    /// Everything listed, whatever the list on screen is filtered to, snoozed
    /// threads included. What arrives after this returns is not touched: each
    /// op names the messages it deletes.
    pub fn empty_mailbox(&self, mailbox: MailboxId, origin: Origin) -> Result<Vec<Op>> {
        self.writable()?;
        let ops = self.write(|u| {
            let mail = u.mail()?;
            let from = emptiable(mail, mailbox)?;
            delete_forever_from(mail, &from, None, &origin)
        })?;
        for op in &ops {
            if let OpTarget::Thread(thread) = op.target {
                self.wrote(RecordKind::Thread, thread);
            }
        }
        Ok(ops)
    }

    /// Undo [`Vault::apply_thread_ops`]'s local effect for one thread, once
    /// its op has failed permanently -- see
    /// [`crate::mail::outbox::apply_optimistic`]'s own docs on why a
    /// flag-changing op's exact undo is its logical opposite (`MarkRead`
    /// undoes with `MarkUnread`, and so on) rather than a snapshot carried
    /// forward from enqueue time: an [`Op`] is a table row that can survive
    /// a restart, and nothing on it holds a message-by-message "what it was
    /// before" to replay days later.
    pub fn revert_thread_op(&self, thread: ThreadId, kind: &OpKind) -> Result<()> {
        self.writable()?;
        self.write(|u| {
            let mail = u.mail()?;
            match inverse_of(kind) {
                Inverse::Flag(inverse) => {
                    let (_, messages) = mail.thread(thread)?;
                    let mut changes = Vec::new();
                    flag_changes(&messages, &inverse, &mut changes);
                    mail.apply_and_enqueue(&changes, &[])
                }
                // Only the Inbox marker the op set, never another op's:
                // a thread split between Trash and the Inbox can have an
                // archive and a delete forever waiting at once.
                Inverse::UnhideInbox => {
                    let (t, _) = mail.thread(thread)?;
                    match inbox_mailbox(mail, t.account_id)? {
                        Some(inbox) => screener::unhide_unless_held(mail, thread, inbox),
                        None => Ok(()),
                    }
                }
                Inverse::Unhide(mailbox) => screener::unhide_unless_held(mail, thread, mailbox),
                Inverse::ClearSnooze => mail.set_thread_snoozed_until(thread, None),
                Inverse::None => Ok(()),
            }
        })?;
        self.wrote(RecordKind::Thread, thread);
        Ok(())
    }

    /// Take back archives, trashes and moves the server has not been told of:
    /// each of `ops` still [`OpState::Pending`] and never attempted is
    /// cancelled, and its thread is shown in the Inbox again. Returns the
    /// threads put back, and the ones whose op was already running, done or
    /// failed, or is gone -- those have to be moved back by an op of their
    /// own.
    ///
    /// One write, reading each op as stored, so an op the drain claims
    /// meanwhile ([`Vault::claim_ops`]) is either cancelled here or run
    /// there, never both. Whether the window has passed does not matter: an
    /// op nobody has claimed has done nothing yet, offline for an hour
    /// included.
    ///
    /// A thread another waiting op also takes out of the Inbox stays hidden:
    /// undoing the trash of something archived a moment before must not
    /// bring it back.
    pub fn cancel_thread_moves(&self, ops: &[OpId]) -> Result<(Vec<ThreadId>, Vec<ThreadId>)> {
        self.writable()?;
        let (undone, late) = self.write(|u| {
            let mail = u.mail()?;
            let (mut undone, mut late) = (Vec::new(), Vec::new());
            let mut inboxes: std::collections::HashMap<AccountId, Option<MailboxId>> =
                std::collections::HashMap::new();
            for &id in ops {
                let mut op = match mail.get_op(id) {
                    Ok(op) => op,
                    Err(Error::NotFound { .. }) => continue,
                    Err(e) => return Err(e),
                };
                let OpTarget::Thread(thread) = op.target else {
                    return Err(Error::Invalid(format!("{:?} is not a move", op.kind)));
                };
                if !matches!(op.kind, OpKind::Archive | OpKind::Trash | OpKind::Move { .. }) {
                    return Err(Error::Invalid(format!("{:?} is not a move", op.kind)));
                }
                if !matches!(op.state, OpState::Pending) || op.attempts > 0 {
                    late.push(thread);
                    continue;
                }
                op.transition_to(OpState::Cancelled)?;
                mail.update_op(&op)?;
                undone.push(thread);
                let inbox = match inboxes.get(&op.account_id) {
                    Some(inbox) => *inbox,
                    None => {
                        let inbox = inbox_mailbox(mail, op.account_id)?;
                        inboxes.insert(op.account_id, inbox);
                        inbox
                    }
                };
                let Some(inbox) = inbox else { continue };
                if !still_leaving(mail, thread, inbox)? {
                    screener::unhide_unless_held(mail, thread, inbox)?;
                }
            }
            Ok((undone, late))
        })?;
        for &thread in &undone {
            self.wrote(RecordKind::Thread, thread);
        }
        Ok((undone, late))
    }
}

/// What [`Vault::revert_thread_op`] undoes a given [`OpKind`] with.
enum Inverse {
    Flag(OpKind),
    /// What an archive, trash or move hid: the account's Inbox.
    UnhideInbox,
    /// What a delete forever hid: the mailbox it was deleting from.
    Unhide(MailboxId),
    ClearSnooze,
    /// [`OpKind::Snooze`]'s own moment has not been reverted-into by
    /// anything but [`ClearSnooze`] above; this arm exists only so the
    /// match in [`Vault::revert_thread_op`] is total without a wildcard
    /// hiding a future [`OpKind`] this function has not been taught yet.
    None,
}

fn inverse_of(kind: &OpKind) -> Inverse {
    match kind {
        OpKind::MarkRead => Inverse::Flag(OpKind::MarkUnread),
        OpKind::MarkUnread => Inverse::Flag(OpKind::MarkRead),
        OpKind::Star => Inverse::Flag(OpKind::Unstar),
        OpKind::Unstar => Inverse::Flag(OpKind::Star),
        OpKind::Label { label } => Inverse::Flag(OpKind::Unlabel { label: label.clone() }),
        OpKind::Unlabel { label } => Inverse::Flag(OpKind::Label { label: label.clone() }),
        OpKind::Archive | OpKind::Trash | OpKind::Move { .. } => Inverse::UnhideInbox,
        OpKind::DeleteForever { from, .. } => Inverse::Unhide(*from),
        OpKind::Snooze { .. } => Inverse::ClearSnooze,
        OpKind::Send | OpKind::AppendDraft | OpKind::DiscardDraft => Inverse::None,
    }
}

/// What `kind`, a flag or label change, writes for one thread's `messages`
/// (oldest first): [`apply_optimistic`] for each, and a write for each one it
/// changes -- none for a message it leaves as it was, which used to cost a
/// commit each: opening a long conversation with one new reply rewrote every
/// message in it.
///
/// A thread it changes nothing in still has its newest message written, as
/// it stands, so the thread is recomputed as it always was by this action --
/// what puts right a thread whose own counts had drifted from its messages.
fn flag_changes(messages: &[Message], kind: &OpKind, out: &mut Vec<LocalChange>) {
    let change = |m: &Message| match kind {
        OpKind::Label { .. } | OpKind::Unlabel { .. } => {
            LocalChange::Labels(m.id, m.labels.clone())
        }
        _ => LocalChange::Flags(m.id, m.flags),
    };
    let before = out.len();
    for message in messages {
        let mut changed = message.clone();
        if apply_optimistic(kind, &mut changed).is_none() {
            continue;
        }
        if changed.flags != message.flags || changed.labels != message.labels {
            out.push(change(&changed));
        }
    }
    if out.len() == before
        && kind.is_flag_change()
        && let Some(newest) = messages.last()
    {
        out.push(change(newest));
    }
}

/// `id`'s mailbox, when it is one whose mail can be deleted for good -- see
/// [`MailboxRole::empties`].
fn emptiable(mail: &dyn MailStore, id: MailboxId) -> Result<Mailbox> {
    let mailbox = mail.get_mailbox(id)?;
    if !mailbox.role.empties() {
        return Err(Error::Invalid(format!(
            "mail in {} cannot be deleted forever",
            mailbox.role.as_str()
        )));
    }
    Ok(mailbox)
}

/// One [`OpKind::DeleteForever`] for each thread listed in `from` -- of
/// `threads`, when given -- naming the messages it has there, each thread
/// hidden from `from` and every op queued in one transaction. Ids only:
/// nothing is decrypted to find them.
fn delete_forever_from(
    mail: &dyn MailStore,
    from: &Mailbox,
    threads: Option<&[ThreadId]>,
    origin: &Origin,
) -> Result<Vec<Op>> {
    let mut by_thread: std::collections::BTreeMap<ThreadId, Vec<MailMessageId>> =
        std::collections::BTreeMap::new();
    for (thread, message) in mail.listed_messages_in(from.id, threads)? {
        by_thread.entry(thread).or_default().push(message);
    }
    let ops: Vec<Op> = by_thread
        .into_iter()
        .map(|(thread, messages)| {
            let kind = OpKind::DeleteForever { from: from.id, messages };
            Op::new(from.account_id, kind, OpTarget::Thread(thread), origin.clone())
        })
        .collect();
    mail.hide_and_enqueue(from.id, &ops)?;
    Ok(ops)
}
