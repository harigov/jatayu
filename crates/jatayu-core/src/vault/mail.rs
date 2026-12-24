//! Mail: mailboxes, messages, threads, bodies, drafts and the outbox.
//!
//! On exactly the terms every other domain in this module is: an optional
//! store, reached through [`Vault::with_domain`], refusing to mutate when
//! the vault holds no write claim. See [`crate::store::mail`] for the trait
//! this mirrors and the two-views-of-a-thread design behind it.
//!
//! Phase 2 wired the read-only trio (`list_mailboxes`, `list_threads`,
//! `get_thread`). Phase 3 adds the write surface: the batch thread actions
//! (`apply_thread_ops`/`revert_thread_op`) and the draft lifecycle
//! (`queue_draft_send`/`undo_send`/`save_draft_and_append`/`discard_draft`)
//! `jatayu_service::domains::mail`'s write commands are built on. What is
//! still missing is the sync engine's own write path -- ingest, flag
//! confirmation, reset -- which arrives with the account task that drives
//! it.

mod screener;

use super::Vault;
use super::session::Domain;
use crate::error::Result;
use crate::id::{AccountId, MailMessageId, MailboxId, ThreadId};
use crate::mail::{
    Body, Category, ContactBook, Mailbox, MailboxRole, Message, MessageFlags, OpKind, OpState,
    RemoteImageSettings, SortedBy, Thread, TidyRun,
};
use crate::packstore::{PackRef, PackStore};
use crate::record::RecordKind;
use crate::store::mail::{
    CategoryCount, IngestMessage, MailStore, SortCount, SortFilter, THREAD_INVITE_BACKFILL,
    THREAD_SORT_BACKFILL, ThreadFilter, ThreadPage, UnreadBadge, UnreadTarget,
};
use jiff::Timestamp;

mod batch;
mod categorisation;
mod drafts;
mod outbox;

impl Vault {
    /// Does this vault's backend store mail?
    pub fn supports_mail(&self) -> bool {
        self.with_mail(|_| Ok(())).is_ok()
    }

    fn with_mail<T>(&self, f: impl FnOnce(&dyn MailStore) -> Result<T>) -> Result<T> {
        self.with_domain(Domain::Mail, |s| s.mail().map(f))
    }

    /// Reach the backend's own pack store, for a backend that keeps raw
    /// messages in its tables rather than beside itself on disk -- Postgres,
    /// chiefly. See [`crate::store::JournalStore::mail_packs`] for why this
    /// is the exception rather than the rule: a local backend's pack store
    /// is opened directly from [`Vault::store_root`] and never reaches this
    /// method at all.
    pub fn with_mail_packs<T>(&self, f: impl FnOnce(&dyn PackStore) -> Result<T>) -> Result<T> {
        self.with_domain(Domain::Mail, |s| s.mail_packs().map(f))
    }

    /// A [`crate::packstore::ReferencedSnapshot`] safe to hand
    /// [`PackStore::compact`] for `account` -- see
    /// [`MailStore::referenced_snapshot`] for how it is built. What
    /// `jatayu_service::mail::sync::task` calls before every compaction
    /// attempt.
    pub fn mail_referenced_snapshot(
        &self,
        packs: &dyn PackStore,
        account: AccountId,
    ) -> Result<crate::packstore::ReferencedSnapshot> {
        self.with_mail(|m| m.referenced_snapshot(packs, account))
    }

    /// Rewrite the pack address of every message [`PackStore::compact`]
    /// moved -- see [`MailStore::remap_packs`] for the whole contract this
    /// is the vault-level entry point for.
    pub fn remap_packs(&self, account: AccountId, remap: &[(PackRef, PackRef)]) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.remap_packs(account, remap))
    }

    // ---- mailboxes ----------------------------------------------------------

    pub fn mailboxes(&self, account: AccountId) -> Result<Vec<Mailbox>> {
        self.with_mail(|m| m.list_mailboxes(account))
    }

    pub fn mailbox(&self, id: MailboxId) -> Result<Mailbox> {
        self.with_mail(|m| m.get_mailbox(id))
    }

    pub fn save_mailbox(&self, mailbox: &Mailbox) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.put_mailbox(mailbox))?;
        self.wrote(RecordKind::Mailbox, mailbox.id);
        Ok(())
    }

    /// See [`crate::store::mail::MailStore::delete_mailbox`] for what the
    /// returned pairs are and why: whoever calls this is expected to tell
    /// the pack store and the search index to forget each one, the same way
    /// `jatayu_service::mail::sync::passes` already does for
    /// [`Vault::remove_mail_uids`]'s own pairs.
    pub fn delete_mailbox(&self, id: MailboxId) -> Result<Vec<(MailMessageId, PackRef)>> {
        self.writable()?;
        let removed = self.with_mail(|m| m.delete_mailbox(id))?;
        self.wrote(RecordKind::Mailbox, id);
        Ok(removed)
    }

    // ---- bulk header ingest ------------------------------------------------

    pub fn ingest_mail(&self, account: AccountId, messages: Vec<IngestMessage>) -> Result<()> {
        self.writable()?;
        let key = self.derive_subkey(MAIL_MESSAGE_KEY_LABEL)?;
        let keys: Vec<(String, MailMessageId)> = messages
            .iter()
            .filter(|i| keyable(&i.message.message_id_header))
            .map(|i| (message_key(&key, &i.message.message_id_header), i.message.id))
            .collect();
        let threads: Vec<ThreadId> = messages.iter().map(|i| i.message.thread_id).collect();
        self.with_mail(|m| {
            m.ingest(account, messages)?;
            screener::rehide_held(m, account, &threads)?;
            m.put_message_keys(account, &keys)
        })
    }

    /// The keyed hash a `Message-ID` is found by -- BLAKE3 keyed under a
    /// subkey of this vault's own, hex. Keyed for the reason `news_key` is:
    /// the clear column it lives in cannot be checked against a list of known
    /// ids. See the `mail_message_keys` table.
    pub fn mail_message_key(&self, message_id_header: &str) -> Result<String> {
        Ok(message_key(&self.derive_subkey(MAIL_MESSAGE_KEY_LABEL)?, message_id_header))
    }

    /// The message already stored in `account` under this `Message-ID`, if
    /// any -- what sync asks before storing a message it has not seen this
    /// run, so a message filed in a second mailbox stays one row. `None` for
    /// a message with no `Message-ID` of its own (its stand-in, `uid:N`,
    /// names nothing outside one mailbox).
    pub fn mail_message_by_header(
        &self,
        account: AccountId,
        message_id_header: &str,
    ) -> Result<Option<MailMessageId>> {
        if !keyable(message_id_header) {
            return Ok(None);
        }
        let key = self.mail_message_key(message_id_header)?;
        self.with_mail(|m| m.message_by_key(account, &key))
    }

    /// Key `account`'s messages stored before keys existed, once, merging
    /// every message stored more than once on the way -- the same
    /// `Message-ID`, date and size: Gmail's Sent and All Mail copies of one
    /// message, stored twice when a sync task that had not seen the first
    /// met the second. Returns the rows merged away with their pack
    /// addresses, for the caller to mark dead and take out of the search
    /// index. Nothing, and no scan, once done.
    pub fn key_existing_mail(&self, account: AccountId) -> Result<Vec<(MailMessageId, PackRef)>> {
        self.writable()?;
        if self.with_mail(|m| m.account_keyed(account))? {
            return Ok(Vec::new());
        }
        let key = self.derive_subkey(MAIL_MESSAGE_KEY_LABEL)?;
        // Per key: (id, date, size, has its raw bytes).
        let mut by_key: std::collections::HashMap<
            String,
            Vec<(MailMessageId, Timestamp, u64, bool)>,
        > = std::collections::HashMap::new();
        self.with_mail(|m| {
            m.each_message(account, &mut |message| {
                if keyable(&message.message_id_header) {
                    by_key
                        .entry(message_key(&key, &message.message_id_header))
                        .or_default()
                        .push((message.id, message.date, message.size, message.pack.len > 0));
                }
            })
        })?;
        let mut removed = Vec::new();
        let mut keys = Vec::with_capacity(by_key.len());
        for (k, mut rows) in by_key {
            // The one kept: downloaded already, then the first stored.
            rows.sort_by_key(|(id, _, _, has_pack)| (!*has_pack, *id));
            let (keep, date, size, _) = rows[0];
            let same: Vec<MailMessageId> = rows[1..]
                .iter()
                .filter(|(_, d, s, _)| *d == date && *s == size)
                .map(|(id, ..)| *id)
                .collect();
            if !same.is_empty() {
                removed.extend(self.with_mail(|m| m.merge_messages(keep, &same))?);
            }
            keys.push((k, keep));
        }
        self.with_mail(|m| {
            m.put_message_keys(account, &keys)?;
            m.mark_account_keyed(account)
        })?;
        Ok(removed)
    }

    /// Threads whose unread count still counts a draft, recomputed -- see
    /// [`MailStore::recount_draft_unread`]. Returns how many there were.
    pub fn recount_draft_unread(&self, account: AccountId) -> Result<usize> {
        self.writable()?;
        self.with_mail(|m| m.recount_draft_unread(account))
    }

    // ---- flag / label changes, and removal -----------------------------------

    pub fn update_message_flags(
        &self,
        mailbox: MailboxId,
        uid: u32,
        flags: MessageFlags,
    ) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.update_flags(mailbox, uid, flags))
    }

    /// The stored flags of each of `uids` filed in `mailbox` that is known,
    /// for the sync engine to skip the ones a server reports unchanged. A
    /// uid the mailbox does not hold is left out of the map. Read from the
    /// clear column -- see [`MailStore::stored_flags`].
    pub fn mail_stored_flags(
        &self,
        mailbox: MailboxId,
        uids: &[u32],
    ) -> Result<std::collections::HashMap<u32, MessageFlags>> {
        self.with_mail(|m| m.stored_flags(mailbox, uids))
    }

    /// [`Self::update_message_flags`] for many uids of one mailbox at once,
    /// each change applied exactly as that applies one -- see
    /// [`MailStore::update_flags_many`].
    pub fn update_message_flags_many(
        &self,
        mailbox: MailboxId,
        changes: &[(u32, MessageFlags)],
    ) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.update_flags_many(mailbox, changes))
    }

    pub fn update_message_labels(
        &self,
        mailbox: MailboxId,
        uid: u32,
        labels: Vec<String>,
    ) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.update_labels(mailbox, uid, labels))
    }

    /// See [`crate::store::mail::MailStore::remove_uids`] for what the
    /// returned pairs are: every message this removal made genuinely dead,
    /// paired with the pack address it was stored under. The caller is
    /// expected to mark each one dead in the pack store and drop it from
    /// the search index -- see `jatayu_service::mail::sync::passes`'s own
    /// callers of this method for where that actually happens.
    pub fn remove_mail_uids(
        &self,
        mailbox: MailboxId,
        uids: &[u32],
    ) -> Result<Vec<(MailMessageId, PackRef)>> {
        self.writable()?;
        self.with_mail(|m| m.remove_uids(mailbox, uids))
    }

    // ---- the inbox query ----------------------------------------------------

    pub fn list_threads(
        &self,
        mailbox: MailboxId,
        filter: &ThreadFilter,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<ThreadPage> {
        self.with_mail(|m| m.list_threads(mailbox, filter, cursor, limit))
    }

    /// Several mailboxes' threads as one list, newest first -- the unified
    /// Inbox. See [`crate::store::mail::MailStore::list_threads_across`],
    /// including why a thread filed in two of `mailboxes` is deduplicated
    /// within a page but not across pages.
    pub fn list_threads_across(
        &self,
        mailboxes: &[MailboxId],
        filter: &ThreadFilter,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<ThreadPage> {
        self.with_mail(|m| m.list_threads_across(mailboxes, filter, cursor, limit))
    }

    /// For each of `lists`, the threads its first page of `limit` would list,
    /// with their unread counts, nothing decrypted -- see
    /// [`MailStore::listed_unread`].
    pub fn mail_listed_unread(
        &self,
        lists: &[(MailboxId, ThreadFilter)],
        limit: u32,
    ) -> Result<Vec<Vec<(ThreadId, u32)>>> {
        self.with_mail(|m| m.listed_unread(lists, limit))
    }

    /// One mailbox's listing as thread ids and the dates they are listed by
    /// -- see [`MailStore::list_thread_keys`].
    pub fn mail_thread_keys(
        &self,
        mailbox: MailboxId,
        filter: &ThreadFilter,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<crate::store::mail::ThreadKeyPage> {
        self.with_mail(|m| m.list_thread_keys(mailbox, filter, cursor, limit))
    }

    /// The thread records named in `ids`, without their messages, in no
    /// particular order -- see [`MailStore::threads_by_ids`].
    pub fn mail_threads(&self, ids: &[ThreadId]) -> Result<Vec<Thread>> {
        self.with_mail(|m| m.threads_by_ids(ids))
    }

    /// See [`crate::store::mail::MailStore::threads_listed`].
    pub fn threads_listed(
        &self,
        mailboxes: &[MailboxId],
        filter: &ThreadFilter,
        threads: &[ThreadId],
    ) -> Result<Vec<ThreadId>> {
        self.with_mail(|m| m.threads_listed(mailboxes, filter, threads))
    }

    pub fn threads_in_category(
        &self,
        account: AccountId,
        category: Category,
        cursor: Option<&str>,
        limit: u32,
    ) -> Result<ThreadPage> {
        self.with_mail(|m| m.threads_in_category(account, category, cursor, limit))
    }

    /// The ids of every thread placed in any of `sorts` -- see
    /// [`MailStore::thread_ids_in_sorts`].
    pub fn mail_thread_ids_in_sorts(
        &self,
        accounts: Option<&[AccountId]>,
        sorts: &[SortFilter],
    ) -> Result<Vec<ThreadId>> {
        self.with_mail(|m| m.thread_ids_in_sorts(accounts, sorts))
    }

    /// The ids of every thread carrying an invitation -- see
    /// [`MailStore::thread_ids_with_invite`].
    pub fn mail_thread_ids_with_invite(
        &self,
        accounts: Option<&[AccountId]>,
    ) -> Result<Vec<ThreadId>> {
        self.with_mail(|m| m.thread_ids_with_invite(accounts))
    }

    /// The ids of every thread currently listed in any of `mailboxes` --
    /// see [`MailStore::thread_ids_in_mailboxes`].
    pub fn mail_thread_ids_in_mailboxes(
        &self,
        accounts: Option<&[AccountId]>,
        mailboxes: &[MailboxId],
    ) -> Result<Vec<ThreadId>> {
        self.with_mail(|m| m.thread_ids_in_mailboxes(accounts, mailboxes))
    }

    /// Which mailboxes each of `threads` is currently listed in -- see
    /// [`MailStore::thread_mailbox_memberships`].
    pub fn mail_thread_mailbox_memberships(
        &self,
        threads: &[ThreadId],
    ) -> Result<Vec<(ThreadId, MailboxId)>> {
        self.with_mail(|m| m.thread_mailbox_memberships(threads))
    }

    // ---- thread detail ------------------------------------------------------

    pub fn thread(&self, id: ThreadId) -> Result<(Thread, Vec<Message>)> {
        self.with_mail(|m| m.thread(id))
    }

    /// Fold `others` into `keep` -- see
    /// [`crate::store::mail::MailStore::merge_threads`].
    pub fn merge_mail_threads(&self, keep: ThreadId, others: &[ThreadId]) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.merge_threads(keep, others))?;
        self.wrote(RecordKind::Thread, keep);
        for id in others {
            self.wrote(RecordKind::Thread, *id);
        }
        Ok(())
    }

    pub fn mail_message(&self, id: MailMessageId) -> Result<Message> {
        self.with_mail(|m| m.get_message(id))
    }

    // ---- bodies ------------------------------------------------------------

    pub fn save_body(&self, body: &Body) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.put_body(body))
    }

    /// [`Vault::save_body`] for a whole batch -- see
    /// [`MailStore::put_bodies`] for why the bodies pass calls this instead
    /// of a loop.
    pub fn save_bodies(&self, bodies: &[Body]) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.put_bodies(bodies))
    }

    pub fn body(&self, message_id: MailMessageId) -> Result<Body> {
        self.with_mail(|m| m.get_body(message_id))
    }

    // ---- resolution and reset ------------------------------------------------

    /// Every `(mailbox, uid)` pair message `id` is currently filed under --
    /// what the outbox executor's `Lookups` implementation resolves a
    /// target against.
    pub fn mail_message_locations(&self, id: MailMessageId) -> Result<Vec<(MailboxId, u32)>> {
        self.with_mail(|m| m.message_locations(id))
    }

    /// See [`MailStore::thread_filings`].
    pub fn mail_thread_filings(
        &self,
        threads: &[ThreadId],
    ) -> Result<Vec<(ThreadId, MailMessageId, MailboxId, u32)>> {
        self.with_mail(|m| m.thread_filings(threads))
    }

    /// Who wrote each of `messages`, all of one `account`'s, in the same
    /// order -- see [`crate::mail::authorship`]. Where each is filed is read in
    /// one go, for every thread among them.
    pub fn authorship(
        &self,
        account: &crate::account::Account,
        messages: &[Message],
    ) -> Result<Vec<crate::mail::Authorship>> {
        use crate::mail::authorship::{classify, own_addresses};
        let own = own_addresses(account);
        let mut sent = std::collections::HashSet::new();
        let mut drafts = std::collections::HashSet::new();
        for mailbox in self.mailboxes(account.id)? {
            match mailbox.role {
                MailboxRole::Sent => sent.insert(mailbox.id),
                MailboxRole::Drafts => drafts.insert(mailbox.id),
                _ => false,
            };
        }
        let threads: Vec<ThreadId> = messages
            .iter()
            .map(|m| m.thread_id)
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect();
        let (mut in_sent, mut in_drafts) =
            (std::collections::HashSet::new(), std::collections::HashSet::new());
        for (_, message, mailbox, _) in self.mail_thread_filings(&threads)? {
            if sent.contains(&mailbox) {
                in_sent.insert(message);
            }
            if drafts.contains(&mailbox) {
                in_drafts.insert(message);
            }
        }
        Ok(messages
            .iter()
            .map(|m| classify(m, &own, in_sent.contains(&m.id), in_drafts.contains(&m.id)))
            .collect())
    }

    pub fn message_by_uid(&self, mailbox: MailboxId, uid: u32) -> Result<Option<Message>> {
        self.with_mail(|m| m.message_by_uid(mailbox, uid))
    }

    pub fn message_by_message_id_header(
        &self,
        account: AccountId,
        message_id_header: &str,
    ) -> Result<Option<Message>> {
        self.with_mail(|m| m.message_by_message_id_header(account, message_id_header))
    }

    /// The thread of the message `account` has stored under this
    /// `Message-ID`, or `None` -- what threading asks of each id a new
    /// message's `References` names. One keyed lookup, nothing decrypted, once
    /// the account's messages are keyed ([`Vault::key_existing_mail`]); the
    /// full scan [`Vault::message_by_message_id_header`] makes before that,
    /// for an id the keys cannot hold, and for a key still naming a message
    /// since deleted, whose namesake may be stored unkeyed.
    ///
    /// That last scan runs once per dead key: what it finds takes the key
    /// over, and when it finds nothing the key is dropped, so the next
    /// lookup is keyed again, or "never stored".
    pub fn mail_thread_by_header(
        &self,
        account: AccountId,
        message_id_header: &str,
    ) -> Result<Option<ThreadId>> {
        let mut dead_key = None;
        if keyable(message_id_header) {
            let key = self.mail_message_key(message_id_header)?;
            let keyed = self.with_mail(|m| {
                if !m.account_keyed(account)? {
                    return Ok(None);
                }
                m.keyed_thread(account, &key).map(Some)
            })?;
            match keyed {
                // Not keyed yet: only a scan can say.
                None => {}
                Some(None) => return Ok(None),
                Some(Some((_, Some(thread)))) => return Ok(Some(thread)),
                // Its holder was deleted. Another row with this
                // `Message-ID`, stored while the holder had the key, may
                // still be here unkeyed.
                Some(Some((_, None))) => dead_key = Some(key),
            }
        }
        let found = self.message_by_message_id_header(account, message_id_header)?;
        if let Some(key) = dead_key
            && self.writable().is_ok()
        {
            // Best effort: on failure the next lookup scans again.
            let _ = match &found {
                Some(message) => {
                    self.with_mail(|m| m.put_message_keys(account, &[(key, message.id)]))
                }
                None => self.with_mail(|m| m.forget_dead_message_key(account, &key)),
            };
        }
        Ok(found.map(|m| m.thread_id))
    }

    pub fn mail_uid_set(&self, mailbox: MailboxId) -> Result<Vec<u32>> {
        self.with_mail(|m| m.uid_set(mailbox))
    }

    /// The uids in `mailbox` of every message not also filed in `other` --
    /// see [`MailStore::uids_filed_without`].
    pub fn mail_uids_filed_without(
        &self,
        mailbox: MailboxId,
        other: MailboxId,
    ) -> Result<Vec<u32>> {
        self.with_mail(|m| m.uids_filed_without(mailbox, other))
    }

    /// Every message in `mailbox` still waiting for its body, with its uid
    /// in that mailbox, newest first, capped at `limit` -- see
    /// [`crate::store::mail::MailStore::pending_bodies`].
    pub fn mail_pending_bodies(
        &self,
        mailbox: MailboxId,
        limit: u32,
    ) -> Result<Vec<(Message, u32)>> {
        self.with_mail(|m| m.pending_bodies(mailbox, limit))
    }

    pub fn reset_mailbox(&self, mailbox: MailboxId) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.reset_mailbox(mailbox))
    }

    // ---- unread counts --------------------------------------------------------

    pub fn mail_unread_counts(&self, account: AccountId) -> Result<Vec<(MailboxId, u64)>> {
        self.with_mail(|m| m.unread_counts(account))
    }

    /// Drop `account`'s keys whose messages are gone once there are more than
    /// `above` of them -- see [`MailStore::prune_dead_message_keys`].
    pub fn prune_dead_mail_keys(&self, account: AccountId, above: u64) -> Result<u64> {
        self.writable()?;
        self.with_mail(|m| m.prune_dead_message_keys(account, above))
    }

    /// The mail sidebar's unread badges, one per target -- see
    /// [`UnreadBadge`] for what each number counts, and
    /// [`crate::store::mail::unread_badges`] for how, from clear columns.
    pub fn mail_unread_badges(&self, targets: &[UnreadTarget]) -> Result<Vec<UnreadBadge>> {
        self.with_mail(|m| crate::store::mail::unread_badges(m, targets))
    }

    /// `mailbox`'s threads counted by category -- see
    /// [`MailStore::category_counts`].
    pub fn mail_category_counts(&self, mailbox: MailboxId) -> Result<Vec<CategoryCount>> {
        self.with_mail(|m| m.category_counts(mailbox))
    }

    /// `mailbox`'s threads counted by sorted category id and kind -- see
    /// [`MailStore::sort_counts`].
    pub fn mail_sort_counts(&self, mailbox: MailboxId) -> Result<Vec<SortCount>> {
        self.with_mail(|m| m.sort_counts(mailbox))
    }

    /// The messages of `threads` filed in `mailbox`, oldest first -- see
    /// [`MailStore::messages_filed_in`].
    pub fn mail_filed_in(&self, mailbox: MailboxId, threads: &[ThreadId]) -> Result<Vec<Message>> {
        self.with_mail(|m| m.messages_filed_in(mailbox, threads))
    }

    /// Whether the one-off backfill named `name` has already run -- see
    /// [`crate::store::mail::MailStore::backfill_done`].
    pub fn mail_backfill_done(&self, name: &str) -> Result<bool> {
        self.with_mail(|m| m.backfill_done(name))
    }

    /// Record that the one-off backfill named `name` has run -- see
    /// [`crate::store::mail::MailStore::mark_backfill_done`].
    pub fn mark_mail_backfill_done(&self, name: &str) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.mark_backfill_done(name))
    }

    /// Bring the clear `thread_sort` index in line with every thread's
    /// sealed sorted category once per vault. Answers whether it ran.
    pub fn mail_backfill_thread_sort(&self) -> Result<bool> {
        const NAME: &str = THREAD_SORT_BACKFILL;
        if self.mail_backfill_done(NAME)? {
            return Ok(false);
        }
        self.writable()?;
        self.with_mail(|m| m.reconcile_thread_sort())?;
        self.mark_mail_backfill_done(NAME)?;
        Ok(true)
    }

    /// Bring the clear `thread_invite` index in line with every thread's
    /// sealed invitation mark once per vault. Answers whether it ran.
    pub fn mail_backfill_thread_invite(&self) -> Result<bool> {
        const NAME: &str = THREAD_INVITE_BACKFILL;
        if self.mail_backfill_done(NAME)? {
            return Ok(false);
        }
        self.writable()?;
        self.with_mail(|m| m.reconcile_thread_invite())?;
        self.mark_mail_backfill_done(NAME)?;
        Ok(true)
    }

    // ---- tidy runs -----------------------------------------------------------

    /// Save one logged tidy run -- see [`crate::mail::TidyRun`].
    pub fn save_tidy_run(&self, run: &TidyRun) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.put_tidy_run(run))
    }

    /// The tidy runs at or after `since`, newest first.
    pub fn tidy_runs(&self, since: Option<Timestamp>) -> Result<Vec<TidyRun>> {
        self.with_mail(|m| m.tidy_runs(since))
    }

    /// One tidy run by id.
    pub fn tidy_run(&self, id: &str) -> Result<Option<TidyRun>> {
        self.with_mail(|m| m.tidy_run(id))
    }

    /// Mark a tidy run undone, read and written inside the vault. Answers
    /// whether it changed (false for a missing or already-undone run).
    pub fn mark_tidy_run_undone(&self, id: &str) -> Result<bool> {
        self.writable()?;
        self.write(|u| {
            let mail = u.mail()?;
            let Some(mut run) = mail.tidy_run(id)? else { return Ok(false) };
            if run.undone {
                return Ok(false);
            }
            run.undone = true;
            mail.put_tidy_run(&run)?;
            Ok(true)
        })
    }

    /// Delete tidy runs older than `before`; returns how many went.
    pub fn delete_tidy_runs_before(&self, before: Timestamp) -> Result<u32> {
        self.writable()?;
        self.with_mail(|m| m.delete_tidy_runs_before(before))
    }

    /// Call `each` with every message `account` has stored, one at a time and
    /// oldest first, Trash and Spam included -- a full, decrypting scan.
    ///
    /// It reads a page at a time and lets go of the vault between pages. Held
    /// throughout, one write queued behind the scan -- a sync, an archive --
    /// kept every other reader waiting until tens of thousands of messages
    /// had been decrypted. A message arriving meanwhile may or may not be
    /// among them.
    pub fn each_mail_message(
        &self,
        account: AccountId,
        each: &mut dyn FnMut(Message),
    ) -> Result<()> {
        let mut after = None;
        loop {
            let page = self.with_mail(|m| m.messages_after(account, after, MESSAGES_AT_ONCE))?;
            let Some(last) = page.last() else { return Ok(()) };
            after = Some((last.date, last.id));
            page.into_iter().for_each(&mut *each);
        }
    }

    /// `account`'s messages dated in `[from, to)`, spam left out -- see
    /// [`crate::store::mail::MailStore::messages_between`].
    pub fn mail_between(
        &self,
        account: AccountId,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<Vec<Message>> {
        self.with_mail(|m| m.messages_between(account, from, to))
    }

    // ---- remote-image permissions --------------------------------------------

    pub fn remote_image_settings(&self) -> Result<RemoteImageSettings> {
        self.with_mail(|m| m.remote_image_settings())
    }

    pub fn save_remote_image_settings(&self, settings: &RemoteImageSettings) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.put_remote_image_settings(settings))
    }

    // ---- what a model said about a name -------------------------------------

    /// The verdicts kept about websites and sender domains -- see
    /// [`crate::vouch`].
    pub fn vouch_book(&self) -> Result<crate::vouch::VouchBook> {
        self.with_mail(|m| m.vouch_book())
    }

    /// Read the book, change it with `change`, and save it, with no other such
    /// change in between -- and answer what `change` answered. Saves only when
    /// the book changed. Verdicts are written from the scheduler, from a
    /// command and from an assistant turn at once, and each reads the whole
    /// book, so without the lock two would write over one another.
    pub fn update_vouch_book<T>(
        &self,
        change: impl FnOnce(&mut crate::vouch::VouchBook) -> T,
    ) -> Result<T> {
        let _writing =
            self.edit_locks.vouch_book.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        self.writable()?;
        let mut book = self.vouch_book()?;
        let before = book.clone();
        let out = change(&mut book);
        if book != before {
            self.with_mail(|m| m.put_vouch_book(&book))?;
        }
        Ok(out)
    }

    // ---- sorting by a decision model ---------------------------------------

    /// The categories mail is sorted into -- see [`crate::mail::sorting`].
    /// Offers any new starting category this vault has never been shown, so
    /// an old list gains Calendar and Sign-in codes once and a deleted one
    /// stays deleted.
    pub fn mail_sorting(&self) -> Result<crate::mail::MailSorting> {
        self.with_mail(|m| {
            let mut sorting = m.mail_sorting()?;
            sorting.offer_starting();
            Ok(sorting)
        })
    }

    /// Replace the categories. Mail already sorted keeps its label until it
    /// is sorted again, because re-sorting is `sort_older_mail`'s, asked
    /// for, not a side effect of fixing a typo -- except a label naming a
    /// category deleted here, which goes, so the thread is its kind's (see
    /// [`MailStore::put_mail_sorting`](crate::store::mail::MailStore::put_mail_sorting)).
    pub fn save_mail_sorting(&self, sorting: &crate::mail::MailSorting) -> Result<()> {
        self.writable()?;
        sorting.validate()?;
        self.with_mail(|m| {
            sorting.keeps_every_kind_of(&m.mail_sorting()?)?;
            m.put_mail_sorting(sorting)
        })
    }

    // ---- the mail home ------------------------------------------------------

    /// The mail home's dismissed suggestions -- see [`crate::mail::HomeState`].
    pub fn mail_home(&self) -> Result<crate::mail::HomeState> {
        self.with_mail(|m| m.mail_home())
    }

    /// Read the mail home's suggestions record, change it and write it back,
    /// with no other edit in between. Saves only when something changed.
    pub fn update_mail_home<T>(
        &self,
        change: impl FnOnce(&mut crate::mail::HomeState) -> T,
    ) -> Result<T> {
        self.writable()?;
        self.write(|u| {
            let mail = u.mail()?;
            let mut state = mail.mail_home()?;
            let before = state.clone();
            let out = change(&mut state);
            if state != before {
                mail.put_mail_home(&state)?;
            }
            Ok(out)
        })
    }

    // ---- what is said about writing ------------------------------------------

    /// What the person has said about how mail is written for them -- see
    /// [`crate::mail::writing`].
    pub fn mail_writing(&self) -> Result<crate::mail::MailWriting> {
        self.with_mail(|m| m.mail_writing())
    }

    pub fn save_mail_writing(&self, writing: &crate::mail::MailWriting) -> Result<()> {
        self.writable()?;
        writing.validate()?;
        self.with_mail(|m| m.put_mail_writing(writing))
    }

    /// What writing help has learned from the replies they sent -- see
    /// [`crate::mail::learning`].
    pub fn voice_learning(&self) -> Result<crate::mail::VoiceLearning> {
        self.with_mail(|m| m.voice_learning())
    }

    /// Replace it. Checked the way their own instructions are, since the
    /// person can type into it too.
    pub fn save_voice_learning(&self, learning: &crate::mail::VoiceLearning) -> Result<()> {
        self.writable()?;
        learning.validate()?;
        self.with_mail(|m| m.put_voice_learning(learning))
    }

    /// A decision model's answer for one message -- see
    /// [`crate::store::mail::MailStore::sort_message`]. Answers whether
    /// anything was written: a person's own mark is never replaced.
    pub fn sort_mail_message(
        &self,
        id: MailMessageId,
        category: Category,
        sorted_as: &str,
    ) -> Result<bool> {
        self.sort_mail_message_by(id, category, sorted_as, SortedBy::Model, None)
    }

    /// [`Vault::sort_mail_message`], naming who settled it and, for a
    /// model, how sure it was.
    pub fn sort_mail_message_by(
        &self,
        id: MailMessageId,
        category: Category,
        sorted_as: &str,
        by: SortedBy,
        probability: Option<f64>,
    ) -> Result<bool> {
        self.writable()?;
        let wrote = self.with_mail(|m| m.sort_message(id, category, sorted_as, by, probability))?;
        if wrote {
            self.wrote(RecordKind::MailMessage, id);
        }
        Ok(wrote)
    }

    /// `account`'s Inbox, if it has one yet -- on Gmail, the `\Inbox`
    /// label's row.
    pub fn mail_inbox(&self, account: AccountId) -> Result<Option<MailboxId>> {
        self.with_mail(|m| inbox_mailbox(m, account))
    }

    /// The sealed contact index -- see
    /// [`crate::store::mail::MailStore::contacts`].
    pub fn mail_contacts(&self) -> Result<ContactBook> {
        self.with_mail(|m| m.contacts())
    }

    pub fn save_mail_contacts(&self, book: &ContactBook) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.put_contacts(book))
    }

    // ---- releasing a snooze -----------------------------------------------

    /// Every thread, across every account, whose snooze has passed `now` --
    /// what the minute scheduler reads once a tick to decide which threads
    /// return to the inbox. See [`Vault::release_snooze`] for the write
    /// half.
    pub fn due_snoozed_threads(&self, now: Timestamp, limit: u32) -> Result<Vec<ThreadId>> {
        self.with_mail(|m| m.due_snoozed_threads(now, limit))
    }

    /// Bring one snoozed thread back to the inbox -- clears
    /// `Thread::snoozed_until`. No outbox op: snooze never told the server
    /// anything to begin with, so there is nothing for the server to be
    /// told is over either.
    pub fn release_snooze(&self, thread: ThreadId) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.set_thread_snoozed_until(thread, None))?;
        self.wrote(RecordKind::Thread, thread);
        Ok(())
    }
}

/// How many messages [`Vault::each_mail_message`] decrypts in one go: a few
/// milliseconds of the vault.
const MESSAGES_AT_ONCE: u32 = 500;

/// How many of a thread's latest ops [`still_leaving`] looks through.
const MOVES_WAITING: u32 = 20;

/// Whether an op yet to finish takes `thread` out of `inbox`, so that nothing
/// else should show it there meanwhile.
pub(super) fn still_leaving(
    mail: &dyn MailStore,
    thread: ThreadId,
    inbox: MailboxId,
) -> Result<bool> {
    Ok(mail.ops_for_thread(thread, MOVES_WAITING)?.iter().any(|op| {
        matches!(op.state, OpState::Pending | OpState::InFlight)
            && match &op.kind {
                OpKind::Archive | OpKind::Trash => true,
                OpKind::Move { to } => *to != inbox,
                _ => false,
            }
    }))
}

/// How many message ids [`Vault::correct_mail_categories`] hands the store
/// at a time, letting other writes in between.
const CATEGORY_SWEEP_CHUNK: usize = 500;

/// The subkey [`Vault::mail_message_key`] hashes under.
const MAIL_MESSAGE_KEY_LABEL: &str = "jatayu.mail.message-id.v1";

/// Is this a real `Message-ID`, rather than the `uid:N` stand-in sync gives a
/// message that has none -- which names nothing outside its own mailbox?
fn keyable(message_id_header: &str) -> bool {
    !message_id_header.is_empty() && !message_id_header.starts_with("uid:")
}

fn message_key(key: &crate::crypto::SecretKey, message_id_header: &str) -> String {
    key.keyed_id(message_id_header)
}

fn inbox_mailbox(mail: &dyn MailStore, account: AccountId) -> Result<Option<MailboxId>> {
    Ok(mail
        .list_mailboxes(account)?
        .into_iter()
        .find(|m| m.role == MailboxRole::Inbox)
        .map(|m| m.id))
}

#[cfg(test)]
mod key_label_tests {
    /// The subkey a message's `Message-ID` is hashed under; changing it would
    /// make every stored message key unfindable.
    #[test]
    fn mail_message_key_label_is_pinned() {
        assert_eq!(super::MAIL_MESSAGE_KEY_LABEL, "jatayu.mail.message-id.v1");
    }
}
