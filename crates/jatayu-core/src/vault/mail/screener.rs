//! The Screener's vault door: its one sealed record and which threads it
//! holds, read and changed with the rest of mail's writes.

use std::collections::HashSet;

use super::super::Vault;
use crate::error::Result;
use crate::id::{AccountId, MailboxId, ThreadId};
use crate::mail::{Screener, ScreenerHeld};
use crate::record::RecordKind;
use crate::store::mail::MailStore;
use jiff::Timestamp;

impl Vault {
    /// The Screener's settings and waiting list -- see
    /// [`crate::mail::screener`]. The defaults until somebody saves it.
    pub fn screener(&self) -> Result<Screener> {
        self.with_mail(|m| m.screener())
    }

    /// Read the Screener, change it and write it back as one write, with no
    /// other edit in between. Saves only when something changed.
    pub fn update_screener<T>(&self, change: impl FnOnce(&mut Screener) -> T) -> Result<T> {
        self.writable()?;
        self.write(|u| {
            let mail = u.mail()?;
            let mut screener = mail.screener()?;
            let before = screener.clone();
            let out = change(&mut screener);
            if screener != before {
                mail.put_screener(&screener)?;
            }
            Ok(out)
        })
    }

    /// Replace the Screener record whole -- what tests and snapshots seed
    /// with; commands use [`Vault::update_screener`].
    pub fn save_screener(&self, screener: &Screener) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.put_screener(screener))
    }

    /// Hold `thread`: record it in `screener_held` and hide it from the
    /// account's Inbox. A thread already held keeps its first held time and
    /// stays hidden when new mail arrives.
    pub fn hold_screener_thread(
        &self,
        thread: ThreadId,
        account: AccountId,
        inbox: MailboxId,
        held: Timestamp,
    ) -> Result<()> {
        self.writable()?;
        self.write(|u| u.mail()?.hold_screener_thread(thread, account, inbox, held))?;
        self.wrote(RecordKind::Thread, thread);
        Ok(())
    }

    /// Release `thread` from the Screener: delete its `screener_held` row and
    /// clear the Inbox hide marker so it shows there again -- unless a move
    /// of it elsewhere is still to run. Answers whether it was held.
    pub fn release_screener_thread(&self, thread: ThreadId) -> Result<bool> {
        self.writable()?;
        let released = self.write(|u| {
            let mail = u.mail()?;
            let Some(account) = mail.release_screener_thread(thread)? else {
                return Ok(false);
            };
            if let Some(inbox) = inbox_of(mail, account)?
                && !super::still_leaving(mail, thread, inbox)?
            {
                mail.unhide_thread_from_mailbox(thread, inbox)?;
            }
            Ok(true)
        })?;
        if released {
            self.wrote(RecordKind::Thread, thread);
        }
        Ok(released)
    }

    /// Every held thread, one account's when given, newest first.
    pub fn screener_held(&self, account: Option<AccountId>) -> Result<Vec<ScreenerHeld>> {
        self.with_mail(|m| m.screener_held(account))
    }

    /// Whether `thread` is held by the Screener.
    pub fn is_screener_held(&self, thread: ThreadId) -> Result<bool> {
        self.with_mail(|m| m.is_screener_held(thread))
    }

    /// Which of `threads` are held by the Screener.
    pub fn screener_held_threads(&self, threads: &[ThreadId]) -> Result<HashSet<ThreadId>> {
        self.with_mail(|m| m.screener_held_threads(threads))
    }
}

/// Keep a held thread hidden from the Inbox when new mail arrives on it: the
/// store's ingest clears a hide marker for a new message as a reply to an
/// archived thread would, which must not release a Screener hold.
pub(super) fn rehide_held(
    mail: &dyn MailStore,
    account: AccountId,
    threads: &[ThreadId],
) -> Result<()> {
    let held = mail.screener_held_threads(threads)?;
    if held.is_empty() {
        return Ok(());
    }
    let Some(inbox) = inbox_of(mail, account)? else {
        return Ok(());
    };
    for thread in held {
        mail.hide_thread_from_mailbox(thread, inbox)?;
    }
    Ok(())
}

/// Unhide a thread from a mailbox unless the Screener holds it: a failed op's
/// revert must not bring a held thread back into the Inbox.
pub(super) fn unhide_unless_held(
    mail: &dyn MailStore,
    thread: ThreadId,
    mailbox: MailboxId,
) -> Result<()> {
    if mail.is_screener_held(thread)? {
        return Ok(());
    }
    mail.unhide_thread_from_mailbox(thread, mailbox)
}

/// The account's Inbox: by role, or by the name IMAP reserves on a server
/// that never said which folder was which.
fn inbox_of(mail: &dyn MailStore, account: AccountId) -> Result<Option<MailboxId>> {
    Ok(mail
        .list_mailboxes(account)?
        .into_iter()
        .find(|m| {
            m.role == crate::mail::MailboxRole::Inbox
                || m.remote_name.trim_start_matches('\\').eq_ignore_ascii_case("INBOX")
        })
        .map(|m| m.id))
}
