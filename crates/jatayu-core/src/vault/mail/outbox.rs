//! The queue of what is still to be done on the server.

use super::super::Vault;
use crate::error::Result;
use crate::id::{AccountId, OpId, ThreadId};
use crate::mail::Op;
use crate::record::RecordKind;
use jiff::Timestamp;

impl Vault {
    // ---- the outbox ----------------------------------------------------------

    pub fn enqueue_op(&self, op: &Op) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.enqueue_op(op))?;
        self.wrote(RecordKind::Op, op.id);
        Ok(())
    }

    pub fn due_ops(&self, account: AccountId, now: Timestamp, limit: u32) -> Result<Vec<Op>> {
        self.with_mail(|m| m.due_ops(account, now, limit))
    }

    /// See [`MailStore::due_unthreaded_ops`].
    pub fn due_unthreaded_ops(
        &self,
        account: AccountId,
        now: Timestamp,
        limit: u32,
    ) -> Result<Vec<Op>> {
        self.with_mail(|m| m.due_unthreaded_ops(account, now, limit))
    }

    /// The earliest `not_before` among `account`'s still-pending ops --
    /// what the account task sleeps until, on top of its poll and `IDLE`
    /// waits, so a send-at or undo-send op is drained the moment its window
    /// expires. See [`MailStore::next_pending_op_at`].
    pub fn next_pending_op_at(&self, account: AccountId) -> Result<Option<Timestamp>> {
        self.with_mail(|m| m.next_pending_op_at(account))
    }

    /// Every op of `account`'s stranded [`crate::mail::OpState::InFlight`]
    /// by a crash mid-drain. See [`MailStore::in_flight_ops`].
    pub fn in_flight_ops(&self, account: AccountId) -> Result<Vec<Op>> {
        self.with_mail(|m| m.in_flight_ops(account))
    }

    pub fn update_op(&self, op: &Op) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.update_op(op))?;
        self.wrote(RecordKind::Op, op.id);
        Ok(())
    }

    pub fn op(&self, id: OpId) -> Result<Op> {
        self.with_mail(|m| m.get_op(id))
    }

    /// Every op of one origin kind -- `"person"`, `"assistant"`, `"routine"`
    /// or `"mcp"` -- most recently due first. What "what did the assistant
    /// do" reads.
    pub fn ops_by_origin(&self, kind: &str, limit: u32) -> Result<Vec<Op>> {
        self.with_mail(|m| m.ops_by_origin(kind, limit))
    }

    /// A thread's own "recent actions" -- see [`MailStore::ops_for_thread`].
    pub fn ops_for_thread(&self, thread: ThreadId, limit: u32) -> Result<Vec<Op>> {
        self.with_mail(|m| m.ops_for_thread(thread, limit))
    }
}
