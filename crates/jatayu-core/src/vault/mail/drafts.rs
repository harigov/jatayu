//! Drafts: saving, sending, undoing a send, discarding and moving them.

use super::super::Vault;
use crate::error::{Error, Result};
use crate::id::{AccountId, DraftId, MailMessageId, ThreadId};
use crate::mail::{AttendeeResponse, Draft, DraftState, Op, OpKind, OpState, OpTarget, Origin};
use crate::record::RecordKind;
use crate::store::mail::MailStore;
use crate::timestamped::Timestamped;
use jiff::Timestamp;

impl Vault {
    // ---- drafts ------------------------------------------------------------

    pub fn save_draft(&self, draft: &Draft) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.put_draft(draft))?;
        self.wrote(RecordKind::Draft, draft.id);
        Ok(())
    }

    pub fn draft(&self, id: DraftId) -> Result<Draft> {
        self.with_mail(|m| m.get_draft(id))
    }

    pub fn drafts(&self, account: AccountId) -> Result<Vec<Draft>> {
        self.with_mail(|m| m.list_drafts(account))
    }

    /// `account`'s drafts being written or queued to send -- see
    /// [`MailStore::list_open_drafts`].
    pub fn open_drafts(&self, account: AccountId) -> Result<Vec<Draft>> {
        self.with_mail(|m| m.list_open_drafts(account))
    }

    /// [`Vault::open_drafts`], and the sent ones touched since `sent_since`
    /// -- see [`MailStore::list_live_drafts`].
    pub fn live_drafts(&self, account: AccountId, sent_since: Timestamp) -> Result<Vec<Draft>> {
        self.with_mail(|m| m.list_live_drafts(account, sent_since))
    }

    /// Take `ops` for running: each one still [`OpState::Pending`] *as
    /// stored* becomes [`OpState::InFlight`], in one write, and comes back;
    /// one that moved meanwhile -- a send stopped, undone or discarded
    /// between the drain reading it and now -- is left as it is and not
    /// returned. Writing the drain's own earlier copy instead put `InFlight`
    /// over a `Cancelled` and sent what the person had just stopped.
    pub fn claim_ops(&self, ops: &[Op]) -> Result<Vec<Op>> {
        self.writable()?;
        self.write(|u| {
            let mail = u.mail()?;
            let mut claimed = Vec::with_capacity(ops.len());
            for op in ops {
                let mut stored = match mail.get_op(op.id) {
                    Ok(stored) => stored,
                    Err(Error::NotFound { .. }) => continue,
                    Err(e) => return Err(e),
                };
                if !matches!(stored.state, OpState::Pending) {
                    continue;
                }
                stored.transition_to(OpState::InFlight)?;
                mail.update_op(&stored)?;
                // The hold a move left in place while it could be undone --
                // see [`Vault::apply_thread_ops_at`].
                if let OpTarget::Thread(thread) = stored.target
                    && matches!(stored.kind, OpKind::Archive | OpKind::Trash | OpKind::Move { .. })
                {
                    mail.release_screener_thread(thread)?;
                }
                claimed.push(stored);
            }
            Ok(claimed)
        })
    }

    /// Every `Send` of `account`'s waiting out a retry's backoff, due now:
    /// what new server settings ask for, since the ones they failed with are
    /// gone. One write, reading each op as stored, so an op a drain has
    /// claimed meanwhile is left alone. Returns how many moved.
    pub fn retry_sends_now(&self, account: AccountId, now: Timestamp) -> Result<usize> {
        self.writable()?;
        self.write(|u| {
            let mail = u.mail()?;
            let horizon = now + jiff::SignedDuration::from_hours(24 * 366);
            let mut moved = 0;
            for mut op in mail.due_ops(account, horizon, 1_000)? {
                if matches!(op.kind, OpKind::Send)
                    && matches!(op.state, OpState::Pending)
                    && op.attempts > 0
                    && op.not_before > now
                {
                    op.not_before = now;
                    mail.update_op(&op)?;
                    moved += 1;
                }
            }
            Ok(moved)
        })
    }

    pub fn delete_draft(&self, id: DraftId) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.delete_draft(id))
    }

    /// Read `id`'s current [`Draft`], let `f` mutate exactly the fields it
    /// names, and write the result back -- all under the one write guard
    /// [`Vault::write`] takes for the whole call, so nothing else saving
    /// this same draft (a person's own debounced autosave, landing on the
    /// blocking pool at the same moment, most often) can interleave between
    /// this read and this write and lose either side's change.
    ///
    /// `f` returns whether it actually changed anything; a `false` skips
    /// the write (and the `updated_at` bump that would otherwise
    /// accompany it) entirely, which is what lets a caller check a
    /// condition -- "is this draft still queued under the op I think it
    /// is" -- and walk away cleanly when it no longer holds, exactly the
    /// way the bare read-then-save each of `jatayu_service::mail::outbox`'s
    /// `set_draft_message_id`, `on_success`'s `Appended` arm and
    /// `mark_draft_sent` used to before this existed, and the very race
    /// [`Vault::apply_thread_ops`], [`Vault::queue_draft_send`] and
    /// [`Vault::undo_send`] already avoid by holding the same guard for
    /// their own multi-step writes. Returns the draft either way -- a
    /// caller that skipped the write often still wants to see what is
    /// actually there.
    pub fn with_draft(&self, id: DraftId, f: impl FnOnce(&mut Draft) -> bool) -> Result<Draft> {
        self.writable()?;
        let mut wrote = false;
        let draft = self.write(|u| {
            let mail = u.mail()?;
            let mut draft = mail.get_draft(id)?;
            if f(&mut draft) {
                draft.touch();
                mail.put_draft(&draft)?;
                wrote = true;
            }
            Ok(draft)
        })?;
        if wrote {
            self.wrote(RecordKind::Draft, id);
        }
        Ok(draft)
    }

    /// Set message `id`'s [`crate::mail::Invite`] directly -- what
    /// `jatayu_service::domains::mail::respond_to_invite` calls once the
    /// reply is queued, so [`crate::mail::Invite::my_response`] reflects the
    /// answer immediately rather than waiting for a resync of the sent
    /// reply's own copy.
    pub fn set_message_invite(
        &self,
        id: MailMessageId,
        invite: Option<crate::mail::Invite>,
    ) -> Result<()> {
        self.writable()?;
        let response = invite.as_ref().and_then(|i| i.my_response);
        let thread = self.write(|u| {
            let mail = u.mail()?;
            mail.set_message_invite(id, invite.clone())?;
            sync_thread_invite_response(mail, id, response)
        })?;
        self.wrote(RecordKind::MailMessage, id);
        if let Some(thread) = thread {
            self.wrote(RecordKind::Thread, thread);
        }
        Ok(())
    }

    /// Undo `respond_to_invite`'s own optimistic write to `message_id`'s
    /// [`crate::mail::Invite::my_response`], once the RSVP it queued has
    /// failed permanently or been cancelled and the organiser was never
    /// actually told. Clears the field back to `None` -- "not yet
    /// responded" -- rather than restoring whatever it held before: nothing
    /// durable remembers that earlier value (an [`Op`] is a table row with
    /// no room for a snapshot of a message it does not even target), and
    /// `None` is the truthful state once the one write that would have
    /// justified anything else never reached the server. A message that
    /// carries no invitation, or none any more, is left alone -- there is
    /// nothing to revert, and this must never manufacture one.
    pub fn revert_invite_response(&self, message_id: MailMessageId) -> Result<()> {
        self.writable()?;
        let (changed, thread) = self.write(|u| {
            let mail = u.mail()?;
            let message = mail.get_message(message_id)?;
            let Some(mut invite) = message.invite else { return Ok((false, None)) };
            invite.my_response = None;
            mail.set_message_invite(message_id, Some(invite))?;
            let thread = sync_thread_invite_response(mail, message_id, None)?;
            Ok((true, thread))
        })?;
        if changed {
            self.wrote(RecordKind::MailMessage, message_id);
        }
        if let Some(thread) = thread {
            self.wrote(RecordKind::Thread, thread);
        }
        Ok(())
    }

    /// Take back the "asked" an unsubscribe marked `message_id` with
    /// ([`crate::mail::ListUnsubscribe::asked_at`]), once the email it queued
    /// has failed for good and the sender was never told -- the
    /// [`Self::revert_invite_response`] of unsubscribing. A message that is
    /// gone, or carries no such mark, is left alone.
    pub fn forget_unsubscribe_asked(&self, message_id: MailMessageId) -> Result<()> {
        self.writable()?;
        let changed = self.with_mail(|m| {
            let message = match m.get_message(message_id) {
                Ok(message) => message,
                Err(crate::Error::NotFound { .. }) => return Ok(false),
                Err(e) => return Err(e),
            };
            let Some(header) = message.unsubscribe.filter(|h| h.asked_at.is_some()) else {
                return Ok(false);
            };
            m.set_message_unsubscribe(
                message_id,
                Some(crate::mail::ListUnsubscribe { asked_at: None, ..header }),
            )?;
            Ok(true)
        })?;
        if changed {
            self.wrote(RecordKind::MailMessage, message_id);
        }
        Ok(())
    }

    // ---- sending and saving a draft -----------------------------------------

    /// `draft`'s local write and its `Send` op, together: sets
    /// `Draft::state` to [`DraftState::Queued`] naming the freshly enqueued
    /// op, whose `not_before` is `not_before` — the undo-send window, or a
    /// later moment for send-later. Returns the updated draft and the op.
    pub fn queue_draft_send(
        &self,
        draft_id: DraftId,
        not_before: Timestamp,
        origin: Origin,
    ) -> Result<(Draft, Op)> {
        self.writable()?;
        let result = self.write(|u| {
            let mail = u.mail()?;
            let mut draft = mail.get_draft(draft_id)?;
            if !matches!(draft.state, DraftState::Editing) {
                return Err(Error::Invalid(format!(
                    "a draft in state {:?} cannot be queued to send",
                    draft.state
                )));
            }
            let op = Op::new(draft.account_id, OpKind::Send, OpTarget::Draft(draft_id), origin)
                .not_before(not_before);
            mail.enqueue_op(&op)?;
            draft.state = DraftState::Queued { op: op.id };
            draft.send_error = None;
            draft.touch();
            mail.put_draft(&draft)?;
            Ok((draft, op))
        })?;
        self.wrote(RecordKind::Draft, draft_id);
        Ok(result)
    }

    /// Cancel a queued send, provided its op is still [`OpState::Pending`],
    /// has never actually been attempted, and its `not_before` has not yet
    /// passed -- undo send's whole implementation.
    ///
    /// "Never actually been attempted" is its own check, separate from the
    /// window: the drain loop's retry arm
    /// (`jatayu_service::mail::outbox::drain_outbox`) returns a `Send` op that
    /// failed with a *retryable* error to exactly `Pending`, with
    /// `not_before` pushed out by the backoff schedule (thirty seconds up
    /// to an hour) -- so `state == Pending && now < not_before` alone would
    /// reopen the undo-send window for up to an hour after an attempt that
    /// may already have reached the SMTP server. `jatayu_mail::outbox::send`'s
    /// own docs explain why: a `Network` error after `DATA`'s final `.`
    /// looks, from here, identical to one before the server ever saw a
    /// byte, so an op with `attempts > 0` (bumped the moment any attempt
    /// fails) or a draft that already carries a minted `message_id`
    /// (stamped, and persisted, immediately before that same attempt) has
    /// to be treated as "may have gone out" for good -- undo can no longer
    /// promise the thing it promises. Past that point the account task may
    /// already be mid-send anyway, so this refuses with [`Error::Invalid`]
    /// rather than risk racing it; the draft stays `Queued` and the caller
    /// is told plainly why, with a distinct message for each reason a
    /// person might otherwise mistake for "it's too late" -- an op that
    /// simply failed and was never sent has nothing to undo, which is a
    /// different thing to hear than "this may already be sent".
    ///
    /// `message_id` is deliberately left on `draft` when this *does*
    /// succeed: the checks above already guarantee it is `None` whenever
    /// undo is still possible (a `Send` op that has never been attempted
    /// never reached the point in `send` that mints one), so there is
    /// nothing to clear. Clearing it defensively here would cost the very
    /// guarantee `docs/plans/mail.md`'s stable-`Message-ID` design exists
    /// for: a *later* send of this same draft, after a genuine edit, still
    /// deserves a fresh id of its own the first time `send` builds it, and
    /// it gets one -- `send` only reuses `draft.message_id` when it is
    /// already `Some`.
    pub fn undo_send(&self, draft_id: DraftId, now: Timestamp) -> Result<Draft> {
        self.writable()?;
        let draft = self.write(|u| {
            let mail = u.mail()?;
            let mut draft = mail.get_draft(draft_id)?;
            let DraftState::Queued { op: op_id } = draft.state else {
                return Err(Error::Invalid("this draft is not queued to send".into()));
            };
            let mut op = mail.get_op(op_id)?;

            if !matches!(op.state, OpState::Pending) {
                let message = match &op.state {
                    OpState::InFlight => {
                        "this message is being sent right now and cannot be undone"
                    }
                    OpState::Cancelled => "this send has already been cancelled",
                    OpState::Failed { permanent: true, .. } => {
                        "this send already failed and was never sent; there is nothing to undo"
                    }
                    // `Pending` is excluded by the outer `matches!`, and
                    // `Failed { permanent: false }` never actually reaches
                    // `Queued`'s own op -- a retryable failure goes back to
                    // `Pending`, not `Failed` -- but a future caller of
                    // `transition_to` is not this match's business to
                    // predict, so it still gets a true answer rather than
                    // a wildcard borrowing `Done`'s.
                    OpState::Done => "this message has already been sent",
                    OpState::Failed { permanent: false, .. } | OpState::Pending => {
                        "the undo-send window has passed; this message may already be sent"
                    }
                };
                return Err(Error::Invalid(message.into()));
            }
            if op.attempts > 0 || draft.message_id.is_some() {
                return Err(Error::Invalid(
                    "this message has already been attempted and may have reached the server; \
                     it can no longer be undone"
                        .into(),
                ));
            }
            if now >= op.not_before {
                return Err(Error::Invalid(
                    "the undo-send window has passed; this message may already be sent".into(),
                ));
            }

            op.transition_to(OpState::Cancelled)?;
            mail.update_op(&op)?;
            draft.state = DraftState::Editing;
            draft.touch();
            mail.put_draft(&draft)?;
            Ok(draft)
        })?;
        self.wrote(RecordKind::Draft, draft_id);
        Ok(draft)
    }

    /// Stop trying to send a draft whose send has failed and is waiting to be
    /// tried again, and give it back to be written -- what a person reaches
    /// for when a send keeps failing. [`Vault::undo_send`] refuses here, and
    /// rightly: a failed attempt may still have reached the server, so it is
    /// not an undo. The draft keeps its `message_id`, so sending it again
    /// first asks the server whether that attempt arrived after all.
    ///
    /// Refused unless the draft is queued, its op is still
    /// [`OpState::Pending`] and has been attempted at least once.
    pub fn stop_send(&self, draft_id: DraftId) -> Result<Draft> {
        self.writable()?;
        let draft = self.write(|u| {
            let mail = u.mail()?;
            let mut draft = mail.get_draft(draft_id)?;
            let DraftState::Queued { op: op_id } = draft.state else {
                return Err(Error::Invalid("this draft is not queued to send".into()));
            };
            let mut op = mail.get_op(op_id)?;
            if !matches!(op.state, OpState::Pending) || op.attempts == 0 {
                return Err(Error::Invalid(
                    "only a send that failed and is waiting to be tried again can be stopped"
                        .into(),
                ));
            }
            op.transition_to(OpState::Cancelled)?;
            mail.update_op(&op)?;
            draft.state = DraftState::Editing;
            draft.touch();
            mail.put_draft(&draft)?;
            Ok(draft)
        })?;
        self.wrote(RecordKind::Draft, draft_id);
        Ok(draft)
    }

    /// Save `draft`, and — when `append` says to — enqueue an
    /// [`OpKind::AppendDraft`] in the same write. The debounce that decides
    /// `append` (no more than once every thirty seconds per draft) is
    /// `jatayu_service::domains::mail::save_draft`'s job, not this one's:
    /// it needs to remember *when* a draft last appended across calls,
    /// which is session state, not a vault write.
    pub fn save_draft_and_append(
        &self,
        draft: &Draft,
        append: bool,
        origin: Origin,
    ) -> Result<Option<Op>> {
        self.writable()?;
        let op = self.write(|u| {
            let mail = u.mail()?;
            mail.put_draft(draft)?;
            if !append {
                return Ok(None);
            }
            let op =
                Op::new(draft.account_id, OpKind::AppendDraft, OpTarget::Draft(draft.id), origin);
            mail.enqueue_op(&op)?;
            Ok(Some(op))
        })?;
        self.wrote(RecordKind::Draft, draft.id);
        Ok(op)
    }

    /// Discard `draft`: [`DraftState::Discarded`], one write, plus an
    /// [`OpKind::DiscardDraft`] op when the draft ever had a
    /// [`Draft::server_copy`] -- a copy an earlier `AppendDraft` left on the
    /// server does not go away just because this process stops thinking
    /// about the draft locally, so the account task is told to remove it.
    /// A draft discarded before its first autosave ever reached the server
    /// has nothing to delete, so no op is enqueued for it. Uses `draft`'s
    /// own [`Draft::origin`] for the op's, on the same reasoning
    /// [`Vault::apply_thread_ops`]'s callers already lean on: whoever wrote
    /// the draft is who this bookkeeping op is done on behalf of, and it
    /// keeps this method's own signature exactly what every existing caller
    /// already passes.
    pub fn discard_draft(&self, draft_id: DraftId) -> Result<(Draft, Option<Op>)> {
        self.writable()?;
        let result = self.write(|u| {
            let mail = u.mail()?;
            let mut draft = mail.get_draft(draft_id)?;
            // A discard racing a still-pending `Send` must win: otherwise
            // the op the person just asked to cancel by discarding drains
            // anyway, mailing the very message they discarded, while the
            // draft row itself already reads `Discarded`. This is exactly
            // [`Vault::undo_send`]'s own `Pending` -> `Cancelled`
            // transition, reached from a different door -- an op that has
            // moved past `Pending` (already `InFlight`, or further) is left
            // alone, on the same reasoning `undo_send` refuses past that
            // point: the account task may already be mid-send, and racing
            // it here would not stop anything. `send`'s own executor
            // (`jatayu_mail::outbox::send`) refuses to run at all against
            // a `Discarded` draft regardless, as the last line of defence
            // for exactly that race.
            if let DraftState::Queued { op: op_id } = draft.state {
                let mut queued = mail.get_op(op_id)?;
                if matches!(queued.state, OpState::Pending) {
                    queued.transition_to(OpState::Cancelled)?;
                    mail.update_op(&queued)?;
                }
            }
            draft.state = DraftState::Discarded;
            draft.touch();
            mail.put_draft(&draft)?;
            let op = match &draft.server_copy {
                Some(_) => {
                    let op = Op::new(
                        draft.account_id,
                        OpKind::DiscardDraft,
                        OpTarget::Draft(draft.id),
                        draft.origin.clone(),
                    );
                    mail.enqueue_op(&op)?;
                    Some(op)
                }
                None => None,
            };
            Ok((draft, op))
        })?;
        self.wrote(RecordKind::Draft, draft_id);
        Ok(result)
    }

    /// Send `draft` from another account: a fresh draft on `account`, sent as
    /// `identity`, holding what the person has written (`edited`, the compose
    /// window's copy), and the old one discarded -- with its
    /// [`OpKind::DiscardDraft`] when it had a copy on the old account's server.
    /// Returns the new draft and that op.
    ///
    /// A new record rather than the old one re-pointed: the old one's
    /// [`Draft::server_copy`] lives on the other account's server, and the
    /// discard is what knows how to take it off there. Refused unless the
    /// draft is still being written, `account` sends mail, and `identity` is
    /// one of its addresses.
    pub fn move_draft(
        &self,
        edited: &Draft,
        account: AccountId,
        identity: &str,
    ) -> Result<(Draft, Option<Op>)> {
        self.writable()?;
        let target = self.account(account)?;
        if !target.services.mail {
            return Err(Error::Invalid(format!("{} does not send mail here", target.address)));
        }
        let identity = std::iter::once(&target.address)
            .chain(target.identities.iter().map(|i| &i.address))
            .find(|a| a.trim().eq_ignore_ascii_case(identity.trim()))
            .cloned()
            .ok_or_else(|| {
                Error::Invalid(format!("{identity} is not an address of {}", target.address))
            })?;
        let old_id = edited.id;
        let result = self.write(|u| {
            let mail = u.mail()?;
            // A draft never saved yet has no row: only what was written moves.
            let mut old = match mail.get_draft(old_id) {
                Ok(old) => old,
                Err(Error::NotFound { .. }) => {
                    let mut moved = edited.clone();
                    moved.id = DraftId::new();
                    moved.account_id = account;
                    moved.identity = identity;
                    moved.server_copy = None;
                    moved.message_id = None;
                    moved.send_error = None;
                    moved.recipients_changed_by = None;
                    moved.state = DraftState::Editing;
                    moved.touch();
                    mail.put_draft(&moved)?;
                    return Ok((moved, None));
                }
                Err(e) => return Err(e),
            };
            if !matches!(old.state, DraftState::Editing) {
                return Err(Error::Invalid(format!(
                    "a draft in state {:?} cannot move to another account",
                    old.state
                )));
            }
            let mut moved = Draft::new(account, identity, old.origin.clone());
            moved.in_reply_to = edited.in_reply_to;
            moved.to = edited.to.clone();
            moved.cc = edited.cc.clone();
            moved.bcc = edited.bcc.clone();
            moved.subject = edited.subject.clone();
            moved.body_html = edited.body_html.clone();
            moved.attachments = edited.attachments.clone();
            moved.calendar_part = edited.calendar_part.clone();
            moved.recipients_changed_by = old.recipients_changed_by.clone();
            moved.created_at = old.created_at;
            mail.put_draft(&moved)?;

            old.state = DraftState::Discarded;
            old.touch();
            mail.put_draft(&old)?;
            let op = match &old.server_copy {
                Some(_) => {
                    let op = Op::new(
                        old.account_id,
                        OpKind::DiscardDraft,
                        OpTarget::Draft(old.id),
                        old.origin.clone(),
                    );
                    mail.enqueue_op(&op)?;
                    Some(op)
                }
                None => None,
            };
            Ok((moved, op))
        })?;
        self.wrote(RecordKind::Draft, old_id);
        self.wrote(RecordKind::Draft, result.0.id);
        Ok(result)
    }

    /// Undo [`Vault::discard_draft`]: the same record back to
    /// [`DraftState::Editing`], so whatever it remembers -- who last changed
    /// its recipients among them -- comes back with it. A draft not discarded
    /// is left as it is.
    ///
    /// A `DiscardDraft` op the discard queued is left to find this out for
    /// itself when it comes due: `jatayu_mail::outbox` deletes a server copy
    /// only for a draft still `Discarded`. One that already ran leaves
    /// [`Draft::server_copy`] naming a uid the server has no more, which the
    /// next `AppendDraft` asks it to flag and it ignores.
    pub fn restore_draft(&self, draft_id: DraftId) -> Result<Draft> {
        self.with_draft(draft_id, |draft| {
            if !matches!(draft.state, DraftState::Discarded) {
                return false;
            }
            draft.state = DraftState::Editing;
            true
        })
    }
}

/// Keep the thread's invite mark in step with the message it names when
/// that message's own `my_response` changes -- what `respond_to_invite` and
/// its revert write through the message.
fn sync_thread_invite_response(
    mail: &dyn MailStore,
    message: MailMessageId,
    response: Option<AttendeeResponse>,
) -> Result<Option<ThreadId>> {
    let Some(thread_id) = mail.thread_of(message)? else { return Ok(None) };
    let (thread, _) = mail.thread(thread_id)?;
    let Some(mut mark) = thread.invite else { return Ok(None) };
    if mark.message != message || mark.my_response == response {
        return Ok(None);
    }
    mark.my_response = response;
    mail.set_thread_invite(thread_id, Some(mark))?;
    Ok(Some(thread_id))
}
