//! Which category and priority a thread has, and who says so.

use super::super::Vault;
use super::*;
use crate::error::{Error, Result};
use crate::id::{AccountId, MailMessageId, ThreadId};
use crate::mail::{
    Category, CategoryMatch, CategoryRules, CategorySource, Message, SortedBy, ThreadInvite,
};
use crate::record::RecordKind;
use crate::store::mail::CategoryCorrection;

impl Vault {
    // ---- categorisation -----------------------------------------------------

    pub fn category_rules(&self, account: AccountId) -> Result<CategoryRules> {
        self.with_mail(|m| m.category_rules(account))
    }

    pub fn save_category_rules(&self, account: AccountId, rules: &CategoryRules) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.put_category_rules(account, rules))
    }

    /// Record a sender-address correction for `account` and sweep only the
    /// messages it names through it — see
    /// [`crate::store::mail::MailStore::correct_category`] for what "sweep"
    /// costs, why it is accepted here, and why it reaches only `sender`'s
    /// own mail rather than the whole account. Returns how many messages
    /// changed, for a caller that wants to say so.
    pub fn correct_mail_category(
        &self,
        account: AccountId,
        sender: &str,
        category: Category,
    ) -> Result<u32> {
        self.correct_mail_categories(account, &[(sender.to_string(), category)])
    }

    /// [`Self::correct_mail_category`] for several senders of `account` at
    /// once: every rule recorded in one save, and the account swept once --
    /// see [`crate::store::mail::MailStore::correct_categories`]. A sender
    /// named twice takes the last category given. An empty list changes
    /// nothing. Returns how many messages changed.
    ///
    /// The sweep goes a few hundred messages at a time, each chunk its own
    /// read of the store, so a write waiting for the vault -- a person's own
    /// action, most often -- goes in between chunks rather than after the
    /// whole account. Mail that arrives meanwhile is categorised by the rules
    /// already saved. The vault locking between two chunks ends the sweep
    /// with [`Error::Locked`], the rules saved and the older part of the mail
    /// not yet swept; the sweep goes newest first, so what is left is the
    /// mail furthest down every list, and asking again sweeps it.
    pub fn correct_mail_categories(
        &self,
        account: AccountId,
        corrections: &[(String, Category)],
    ) -> Result<u32> {
        if corrections.is_empty() {
            return Ok(0);
        }
        let sorting = self.mail_sorting()?;
        let wanted: Vec<(String, Category, Option<String>)> = corrections
            .iter()
            .map(|(sender, category)| {
                let fallback = sorting.fallback_for(*category).map(|c| c.id.clone());
                (sender.clone(), *category, fallback)
            })
            .collect();
        self.file_mail_senders(account, &wanted)
    }

    /// File `sender`'s mail under one of the person's categories and keep
    /// their future mail there: the rule records the sorted category id and
    /// the sweep files every thread whose newest message is from them.
    pub fn file_mail_sender(
        &self,
        account: AccountId,
        sender: &str,
        category: Category,
        sort_category: Option<String>,
    ) -> Result<u32> {
        self.file_mail_senders(account, &[(sender.to_string(), category, sort_category)])
    }

    /// File several senders of one account under their categories in one
    /// sweep, recording each rule with its sorted category id.
    pub fn file_mail_senders(
        &self,
        account: AccountId,
        corrections: &[(String, Category, Option<String>)],
    ) -> Result<u32> {
        self.writable()?;
        if corrections.is_empty() {
            return Ok(0);
        }
        let ids = self.with_mail(|m| {
            let mut rules = m.category_rules(account)?;
            for (sender, category, sort_category) in corrections {
                rules.set_sender_sort(sender, *category, sort_category.clone());
            }
            m.put_category_rules(account, &rules)?;
            m.message_ids(account)
        })?;
        let targets: Vec<CategoryCorrection> = corrections
            .iter()
            .map(|(sender, category, sort_category)| CategoryCorrection {
                target: CategoryMatch::Sender(sender.trim().to_ascii_lowercase()),
                category: *category,
                sort_category: sort_category.clone(),
            })
            .collect();
        let mut changed = 0;
        for chunk in ids.chunks(CATEGORY_SWEEP_CHUNK) {
            changed += self.with_mail(|m| m.correct_categories_in(chunk, &targets))?;
        }
        Ok(changed)
    }

    /// Set what message `id` keeps of its `List-Unsubscribe` header -- see
    /// [`crate::store::mail::MailStore::set_message_unsubscribe`].
    pub fn set_message_unsubscribe(
        &self,
        id: MailMessageId,
        unsubscribe: Option<crate::mail::ListUnsubscribe>,
    ) -> Result<()> {
        self.writable()?;
        self.with_mail(move |m| m.set_message_unsubscribe(id, unsubscribe))?;
        self.wrote(RecordKind::MailMessage, id);
        Ok(())
    }

    /// Re-run categorisation over `account`'s mail from scratch, against its
    /// current corrections — the one-off `recategorize_mail` backfill.
    pub fn recategorize_mail(&self, account: AccountId) -> Result<u32> {
        self.writable()?;
        self.with_mail(|m| {
            let rules = m.category_rules(account)?;
            m.recategorize(account, &rules)
        })
    }

    /// Set one message's category directly, from a model's one-off answer —
    /// see [`crate::store::mail::MailStore::set_message_category`] for why
    /// this is deliberately not [`Vault::correct_mail_category`].
    pub fn set_mail_message_category(&self, id: MailMessageId, category: Category) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.set_message_category(id, category))?;
        self.wrote(RecordKind::MailMessage, id);
        Ok(())
    }

    /// Mark one thread [`Category::Priority`] -- or, with `priority: false`,
    /// back to [`Category::Important`] -- never a sender rule. That is
    /// [`Vault::correct_mail_category`]'s job, through the existing
    /// `set_thread_category` command; this is the other door the plan asks
    /// for, "the person marks one thread... this thread only, no sender
    /// rule."
    ///
    /// Sets the category of [`thread_priority_target`]'s answer --
    /// ordinarily the thread's newest message that is not from one of the
    /// account's own addresses (`account.address` plus every
    /// [`crate::account::Identity::address`] in
    /// [`crate::account::Account::identities`], compared
    /// case-insensitively), falling back to the overall newest message when
    /// every message in the thread is the account's own -- through
    /// [`crate::store::mail::MailStore::set_message_category_with_source`]
    /// naming [`CategorySource::Person`], so neither a rules backfill
    /// ([`Vault::recategorize_mail`]) nor the model-assisted pass (through
    /// [`Vault::set_mail_message_category`], whose underlying
    /// [`crate::store::mail::MailStore::set_message_category`] carries the
    /// guard) ever overwrites a person's own mark. See
    /// `jatayu_store_sql::mail::write::recompute_thread`'s
    /// own docs for exactly how that one message's category becomes what
    /// the thread shows, including the two things that already fall out of
    /// it for free -- a thread whose newest *inbound* message is the one
    /// just marked shows `Priority` the moment this call lands, and a
    /// thread stops showing `Priority` on its own once the person's own
    /// reply becomes the newest message -- and the one case that does not:
    /// marking priority on a thread whose newest message is *already* the
    /// person's own reply cannot make the thread show it, since that
    /// already-sent reply, not the earlier inbound message this call
    /// marks, is what a thread's category always mirrors.
    pub fn set_thread_priority(&self, thread: ThreadId, priority: bool) -> Result<()> {
        self.writable()?;
        let category = if priority { Category::Priority } else { Category::Important };
        let fallback = self.mail_sorting()?.fallback_for(category).map(|c| c.id.clone());
        let target = self.write(|u| {
            let mail = u.mail()?;
            let (thread_row, messages) = mail.thread(thread)?;
            let accounts = u.accounts()?;
            let account = accounts.get_account(thread_row.account_id)?;
            let own: std::collections::HashSet<String> =
                std::iter::once(account.address.trim().to_lowercase())
                    .chain(account.identities.iter().map(|i| i.address.trim().to_lowercase()))
                    .collect();
            let target = thread_priority_target(&messages, &own).ok_or_else(|| {
                Error::Invalid("a thread with no messages has nothing to mark".into())
            })?;
            match &fallback {
                Some(id) => {
                    mail.sort_message(target, category, id, SortedBy::Person, None)?;
                }
                None => {
                    mail.set_message_category_with_source(
                        target,
                        category,
                        CategorySource::Person,
                    )?;
                }
            }
            Ok(target)
        })?;
        self.wrote(RecordKind::MailMessage, target);
        self.wrote(RecordKind::Thread, thread);
        Ok(())
    }

    /// Move one thread to `category` by hand, whoever wrote its newest
    /// message -- the half of `set_thread_category` a sender rule cannot do.
    ///
    /// A thread shows the category of its newest message (see
    /// `jatayu_store_sql::mail::write::recompute_thread`), so a correction
    /// on the sender a person meant -- swept over that sender's mail by
    /// [`Vault::correct_mail_categories`] -- moves a thread only when that
    /// sender also wrote its newest message. When the newest is the person's
    /// own reply, or a draft, or the thread holds nothing but their own mail,
    /// the thread would stay where it was however many rules were recorded.
    /// So this stamps that newest message itself, with
    /// [`CategorySource::Person`] as [`Vault::set_thread_priority`] does,
    /// which neither the model passes nor the rules backfill will undo. No
    /// sender rule is recorded: a person's own address must never become
    /// one.
    ///
    /// Answers whether anything was written: nothing, when the newest
    /// message is already a person's own mark in `category` -- the usual
    /// case right after a sweep reached it -- or the thread is empty.
    pub fn set_thread_category_by_hand(
        &self,
        thread: ThreadId,
        category: Category,
    ) -> Result<bool> {
        self.writable()?;
        let fallback = self.mail_sorting()?.fallback_for(category).map(|c| c.id.clone());
        let stamped = self.with_mail(|m| {
            let (thread_row, messages) = m.thread(thread)?;
            let Some(newest) = messages.last() else { return Ok(None) };
            let already = newest.category == Some(category)
                && newest.category_source == CategorySource::Person
                && fallback.as_deref().is_none_or(|id| {
                    thread_row.sorted_as.as_ref().is_some_and(|s| {
                        s.category == id && s.by == SortedBy::Person && s.message == newest.id
                    })
                });
            if already {
                return Ok(None);
            }
            match &fallback {
                Some(id) => {
                    if m.sort_message(newest.id, category, id, SortedBy::Person, None)? {
                        Ok(Some(newest.id))
                    } else {
                        Ok(None)
                    }
                }
                None => {
                    m.set_message_category_with_source(
                        newest.id,
                        category,
                        CategorySource::Person,
                    )?;
                    Ok(Some(newest.id))
                }
            }
        })?;
        let Some(message) = stamped else { return Ok(false) };
        self.wrote(RecordKind::MailMessage, message);
        self.wrote(RecordKind::Thread, thread);
        Ok(true)
    }

    /// See
    /// [`crate::store::mail::MailStore::set_thread_ai_categorize_asked`].
    pub fn set_thread_ai_categorize_asked(
        &self,
        thread: ThreadId,
        message_count: u32,
    ) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.set_thread_ai_categorize_asked(thread, message_count))
    }

    /// See
    /// [`crate::store::mail::MailStore::set_thread_ai_auto_draft_asked`].
    pub fn set_thread_ai_auto_draft_asked(
        &self,
        thread: ThreadId,
        message_count: u32,
    ) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.set_thread_ai_auto_draft_asked(thread, message_count))
    }

    /// See [`crate::store::mail::MailStore::set_thread_ai_sorted`].
    pub fn set_thread_ai_sorted(
        &self,
        thread: ThreadId,
        mark: crate::mail::SortMark,
    ) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.set_thread_ai_sorted(thread, mark))
    }

    /// See
    /// [`crate::store::mail::MailStore::set_thread_ai_priority_asked`].
    pub fn set_thread_ai_priority_asked(&self, thread: ThreadId, message_count: u32) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.set_thread_ai_priority_asked(thread, message_count))
    }

    /// See [`crate::store::mail::MailStore::set_thread_invite`].
    pub fn set_thread_invite(&self, thread: ThreadId, invite: Option<ThreadInvite>) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.set_thread_invite(thread, invite))?;
        self.wrote(RecordKind::Thread, thread);
        Ok(())
    }

    /// The follow-up pass's answer for one thread -- see
    /// [`crate::store::mail::MailStore::set_thread_follow_up`]. Answers
    /// whether it was written: not, when the thread moved on meanwhile.
    pub fn set_thread_follow_up(
        &self,
        thread: ThreadId,
        mark: crate::mail::FollowUpMark,
        follow_up: Option<crate::mail::FollowUp>,
    ) -> Result<bool> {
        self.writable()?;
        let wrote = self.with_mail(|m| m.set_thread_follow_up(thread, mark, follow_up))?;
        if wrote {
            self.wrote(RecordKind::Thread, thread);
        }
        Ok(wrote)
    }

    /// Only a thread's follow-up mark -- see
    /// [`crate::store::mail::MailStore::set_thread_follow_up_asked`].
    pub fn set_thread_follow_up_asked(
        &self,
        thread: ThreadId,
        mark: crate::mail::FollowUpMark,
    ) -> Result<bool> {
        self.writable()?;
        self.with_mail(|m| m.set_thread_follow_up_asked(thread, mark))
    }

    /// The deadline pass's mark on a thread -- see
    /// [`crate::store::mail::MailStore::set_thread_deadline_asked`].
    pub fn set_thread_deadline_asked(
        &self,
        thread: ThreadId,
        mark: crate::mail::FollowUpMark,
    ) -> Result<bool> {
        self.writable()?;
        self.with_mail(|m| m.set_thread_deadline_asked(thread, mark))
    }

    /// A person dismissed a thread's follow-up -- see
    /// [`crate::store::mail::MailStore::clear_thread_follow_up`].
    pub fn dismiss_follow_up(&self, thread: ThreadId) -> Result<()> {
        self.writable()?;
        self.with_mail(|m| m.clear_thread_follow_up(thread))?;
        self.wrote(RecordKind::Thread, thread);
        Ok(())
    }
}

/// Which message [`Vault::set_thread_priority`] marks: the newest in
/// `messages` whose sender's address (trimmed, lower-cased) is not one of
/// `own` -- the message the person is plausibly still waiting to answer --
/// falling back to the overall newest message when every one in the thread
/// is the account's own. `messages` is assumed oldest-first, the order
/// [`crate::store::mail::MailStore::thread`] already returns it in, so
/// "newest" is simply the last match scanning from the end. `None` only
/// when `messages` itself is empty -- a thread with nothing in it has
/// nothing to mark.
fn thread_priority_target(
    messages: &[Message],
    own: &std::collections::HashSet<String>,
) -> Option<MailMessageId> {
    messages
        .iter()
        .rev()
        .find(|m| !own.contains(&m.from.email.trim().to_lowercase()))
        .or_else(|| messages.last())
        .map(|m| m.id)
}

#[cfg(test)]
mod priority_target_tests {
    //! [`thread_priority_target`] on its own, with no vault or store in
    //! sight -- the message-selection half of [`Vault::set_thread_priority`]
    //! is pure, so it is tested that way; the write itself (that a person's
    //! mark lands as [`CategorySource::Person`] and survives a model write
    //! or a backfill) is the store conformance suite's job, proven there
    //! against every backend alike -- see
    //! `a_persons_own_mark_outranks_the_model_and_the_backfill` in
    //! `crate::store::conformance::mail`.
    use super::*;
    use crate::id::PackId;
    use crate::mail::Address;

    fn message_from(thread: ThreadId, from: &str) -> Message {
        let account = AccountId::new();
        Message {
            id: MailMessageId::new(),
            account_id: account,
            thread_id: thread,
            message_id_header: String::new(),
            date: Timestamp::now(),
            from: Address::bare(from),
            to: Vec::new(),
            cc: Vec::new(),
            bcc: Vec::new(),
            reply_to: Vec::new(),
            subject: String::new(),
            snippet: String::new(),
            flags: MessageFlags::default(),
            labels: Vec::new(),
            has_attachments: false,
            size: 0,
            category: None,
            category_source: CategorySource::Rules,
            pack: PackRef { account: account.to_string(), pack: PackId::new(), offset: 0, len: 0 },
            gmail: None,
            invite: None,
            unsubscribe: None,
            authenticated: None,
        }
    }

    fn own_addresses(addresses: &[&str]) -> std::collections::HashSet<String> {
        addresses.iter().map(|a| a.to_lowercase()).collect()
    }

    #[test]
    fn targets_the_newest_message_not_from_the_account_itself() {
        let thread = ThreadId::new();
        let them = message_from(thread, "them@example.com");
        let my_reply = message_from(thread, "Me@Example.com");
        let own = own_addresses(&["me@example.com"]);

        assert_eq!(thread_priority_target(std::slice::from_ref(&them), &own), Some(them.id));
        assert_eq!(
            thread_priority_target(&[them.clone(), my_reply], &own),
            Some(them.id),
            "the person's own newest reply is skipped in favour of the message it answers"
        );
    }

    #[test]
    fn falls_back_to_the_newest_message_when_every_one_is_the_accounts_own() {
        let thread = ThreadId::new();
        let first = message_from(thread, "me@example.com");
        let second = message_from(thread, "me@example.com");
        let own = own_addresses(&["me@example.com"]);

        assert_eq!(
            thread_priority_target(&[first, second.clone()], &own),
            Some(second.id),
            "nothing inbound to wait on, so the overall newest message is the fallback"
        );
    }

    #[test]
    fn an_empty_thread_has_nothing_to_mark() {
        assert_eq!(thread_priority_target(&[], &own_addresses(&[])), None);
    }
}
