//! The three replies, written when the mail comes, so that they are there when the
//! thread is opened.
//!
//! A small model that thinks takes up to a minute over them, and is far less often
//! wrong for it (`docs/plans/evals.md`): longer than anybody waits under an open
//! thread, and nothing at all when nobody is waiting. [`ready_replies_tick`] writes
//! them, for new mail that plainly waits on the person; [`write`] keeps them, whoever
//! asked; and [`still_good`] is what an opened thread reads, once what they say of
//! days and times still holds.
//!
//! They are kept in the vault ([`VoiceLearning::ready`]), so that what was written
//! overnight outlives a restart.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use jatayu_core::Vault;
use jatayu_core::account::Account;
use jatayu_core::id::{MailMessageId, ThreadId};
use jatayu_core::mail::learning::READY_DAYS;
use jatayu_core::mail::{
    Category, MailAiFeature, Message, ReadyReplies, ReadyReply, Thread, VoiceLearning,
    mail_ai_allowed, voice,
};

use crate::error::CommandResult;
use crate::mail::write::{ReplySuggestion, still_say_what_is_so, write_replies};
use crate::service::{Service, blocking};

use super::autodraft::{eligible_last_message, has_existing_draft, looks_like_it_wants_a_reply};
use super::*;

/// How many of a tab's newest threads one pass looks at.
const PAGE: u32 = 50;
/// How often a message whose replies could not be written is tried again unasked.
const TRIES: u32 = 2;
/// Failures in a row that end a pass: the model is away, not the thread odd.
const FAILURES: u32 = 2;

/// Session state of replies written ahead, one on
/// [`MailRuntime`](crate::runtime::mail::MailRuntime).
#[derive(Default)]
pub(crate) struct RepliesAhead {
    /// Held while replies for a thread are being written, so that a thread opened
    /// meanwhile waits for those rather than asking for more.
    writing: Mutex<HashMap<ThreadId, Arc<tokio::sync::Mutex<()>>>>,
    /// Held by the one pass there may be.
    pass: tokio::sync::Mutex<()>,
    /// Counts the times everything written was let go. What was begun before is
    /// written to the old settings, and is not kept.
    forgotten: AtomicU64,
    /// Messages a model did not answer about, and how often.
    failed: Mutex<HashMap<MailMessageId, u32>>,
}

impl RepliesAhead {
    pub(crate) fn being_written(&self, thread: ThreadId) -> Arc<tokio::sync::Mutex<()>> {
        self.writing.lock().unwrap().entry(thread).or_default().clone()
    }

    /// Goes up each time everything written is let go.
    pub(crate) fn forgotten(&self) -> u64 {
        self.forgotten.load(Ordering::SeqCst)
    }

    pub(crate) fn clear(&self) {
        self.writing.lock().unwrap().clear();
        self.failed.lock().unwrap().clear();
    }
}

/// Write three replies to the newest message of `thread` and keep them.
pub(crate) async fn write(
    service: &Arc<Service>,
    vault: &Arc<Vault>,
    account: &Account,
    thread: &Thread,
    messages: &[Message],
) -> CommandResult<Vec<ReplySuggestion>> {
    let begun = service.mail_replies_ahead().forgotten();
    let replies = write_replies(service, vault, account, thread, messages).await?;
    let Some(newest) = messages.last() else { return Ok(replies) };
    let ready = ReadyReplies {
        account: account.id,
        thread: thread.id,
        message: newest.id,
        at: service.now(),
        replies: replies
            .iter()
            .map(|r| ReadyReply { label: r.label.clone(), text: r.body_text.clone() })
            .collect(),
    };
    change(service, vault, move |learning, service| {
        if service.mail_replies_ahead().forgotten() == begun {
            learning.keep_ready(ready, service.now());
        }
    })
    .await;
    Ok(replies)
}

/// What is kept for the newest message of `thread`, if it can still be sent. Replies
/// that have gone out of date or give a time taken since are left out, and with the
/// first of them, the likeliest, gone, it is as though there were none.
pub(crate) async fn still_good(
    service: &Arc<Service>,
    vault: &Arc<Vault>,
    account: &Account,
    thread: &Thread,
    messages: &[Message],
) -> Option<Vec<ReplySuggestion>> {
    let (newest, now) = (messages.last()?.id, service.now());
    let kept = {
        let vault = vault.clone();
        blocking(move || Ok(vault.voice_learning()?.ready_for(newest, now).cloned()))
            .await
            .ok()??
    };
    if kept.replies.is_empty() {
        return None;
    }
    let replies = kept.replies.into_iter().map(|reply| ReplySuggestion {
        label: reply.label,
        body_html: voice::text_to_html(&reply.text),
        body_text: reply.text,
    });
    that_still_hold(service, vault, account, thread, messages, replies.collect(), kept.at).await
}

/// Those of `replies`, written `at` some time ago, that still say what is so. `None`
/// when the first of them, the likeliest, does not. No replies at all is an answer,
/// and stays one.
pub(crate) async fn that_still_hold(
    service: &Arc<Service>,
    vault: &Arc<Vault>,
    account: &Account,
    thread: &Thread,
    messages: &[Message],
    replies: Vec<ReplySuggestion>,
    at: Timestamp,
) -> Option<Vec<ReplySuggestion>> {
    if replies.is_empty() {
        return Some(replies);
    }
    let texts: Vec<&str> = replies.iter().map(|r| r.body_text.as_str()).collect();
    let good =
        still_say_what_is_so(service, vault, account, thread, messages, &texts, at).await.ok()?;
    if !good.first().is_some_and(|good| *good) {
        return None;
    }
    Some(replies.into_iter().zip(good).filter(|(_, good)| *good).map(|(r, _)| r).collect())
}

/// Let go of every suggested reply, in memory and kept: what they were written from
/// has changed, and a person who just changed it reopens a thread to see the
/// difference.
pub(crate) async fn forget_all(service: &Arc<Service>, vault: &Arc<Vault>) {
    service.mail_replies_ahead().forgotten.fetch_add(1, Ordering::SeqCst);
    service.mail_replies_cache_clear();
    change(service, vault, |learning, _| learning.ready.clear()).await;
}

/// Change what is kept, under the lock its other writers take. Never fails the
/// caller: a reply is worth more than its record.
async fn change(
    service: &Arc<Service>,
    vault: &Arc<Vault>,
    change: impl FnOnce(&mut VoiceLearning, &Service) + Send + 'static,
) {
    let (service, vault) = (service.clone(), vault.clone());
    let done = blocking(move || {
        let _held = service.voice_learning_lock();
        let mut learning = vault.voice_learning()?;
        let before = learning.ready.clone();
        change(&mut learning, &service);
        if learning.ready != before {
            vault.save_voice_learning(&learning)?;
        }
        Ok(())
    })
    .await;
    if let Err(e) = done {
        tracing::debug!(error = %e, "could not keep the replies written ahead");
    }
}

/// One pass over new mail: replies for what waits on the person, one thread at a
/// time, until the minute's budget is spent.
///
/// Only on the small model. With none, the medium one writes them for a thread that
/// is opened; it is not paid for mail that may never be.
pub async fn ready_replies_tick(service: &Arc<Service>) {
    let Ok(_only) = service.mail_replies_ahead().pass.try_lock() else { return };
    let Some(vault) = service.get() else { return };
    if !vault.is_unlocked() || !vault.is_writable() {
        return;
    }
    let (Ok(small), Ok(accounts)) = (vault.mail_ai_credentials(ModelTier::Small), vault.accounts())
    else {
        return;
    };
    let mut failures = 0;
    for account in accounts.into_iter().filter(|a| a.services.mail) {
        let allowed = |feature| mail_ai_allowed(&account, &small.acknowledgement, feature).is_ok();
        if !allowed(MailAiFeature::Writing) {
            continue;
        }
        let threads = match new_threads(service, &vault, &account).await {
            Ok(threads) => threads,
            Err(e) => {
                tracing::warn!(error = %e, account = %account.id, "could not look for new mail");
                continue;
            }
        };
        for thread in threads {
            // The automatic drafts come first where they are on: a thread with a
            // draft shows no replies.
            if allowed(MailAiFeature::AutoDraft)
                && thread.ai_auto_draft_asked_at_count != Some(thread.message_count)
            {
                continue;
            }
            match for_thread(service, &vault, &account, thread.id).await {
                Ok(Tried::Free) => {}
                Ok(Tried::Asked) => failures = 0,
                Ok(Tried::NothingLeft) => return,
                Err(e) => {
                    tracing::debug!(error = %e, thread = %thread.id, "no replies written ahead");
                    failures += 1;
                    if failures >= FAILURES {
                        return;
                    }
                }
            }
        }
    }
}

/// What trying one thread came to.
enum Tried {
    /// There is nothing to write, or it is written.
    Free,
    /// A model was asked.
    Asked,
    /// It wants replies, and this minute's budget is spent.
    NothingLeft,
}

/// `account`'s threads that something came to in the last [`READY_DAYS`]: Priority,
/// then Important, newest first.
async fn new_threads(
    service: &Arc<Service>,
    vault: &Arc<Vault>,
    account: &Account,
) -> CommandResult<Vec<Thread>> {
    let days = |_: &jatayu_core::mail::MailSorting| READY_DAYS as u32;
    let mut out = Vec::new();
    for tab in [Category::Priority, Category::Important] {
        if let Some(lane) = Lane::open(vault, account.id, tab, days, service.now()).await? {
            let vault = vault.clone();
            let page = blocking(move || recent_page(&vault, &lane, None, PAGE)).await?;
            out.extend(page.threads);
        }
    }
    Ok(out)
}

async fn for_thread(
    service: &Arc<Service>,
    vault: &Arc<Vault>,
    account: &Account,
    id: ThreadId,
) -> CommandResult<Tried> {
    let ahead = service.mail_replies_ahead();
    let read = {
        let vault = vault.clone();
        async move || {
            let vault = vault.clone();
            blocking(move || Ok((vault.thread(id)?, vault.voice_learning()?))).await
        }
    };
    let ((thread, messages), kept) = read().await?;
    let Some(newest) = eligible_last_message(account, &thread, &messages)
        .filter(|m| messages.last().is_some_and(|last| last.id == m.id))
    else {
        return Ok(Tried::Free);
    };
    let tries = ahead.failed.lock().unwrap().get(&newest.id).copied().unwrap_or_default();
    if kept.ready_for(newest.id, service.now()).is_some()
        || !kept.has_room_for(newest.date, service.now())
        || tries >= TRIES
        || has_existing_draft(vault, account.id, &messages).await?
        || !waits_on_them(service, vault, account, &thread, &messages, newest).await?
    {
        return Ok(Tried::Free);
    }
    // Somebody has it open, and it is being written for them.
    let writing = ahead.being_written(id);
    let Ok(_held) = writing.try_lock() else { return Ok(Tried::Free) };
    if read().await?.1.ready_for(newest.id, service.now()).is_some() {
        return Ok(Tried::Free);
    }
    if service.mail_autodraft_take(1) == 0 {
        return Ok(Tried::NothingLeft);
    }
    if let Err(e) = write(service, vault, account, &thread, &messages).await {
        *ahead.failed.lock().unwrap().entry(newest.id).or_default() += 1;
        return Err(e);
    }
    Ok(Tried::Asked)
}

/// Whether `newest` waits on the person's reply: what the follow-up pass or the
/// decision model says, and with neither, a message that asks for something from
/// somebody they have written to.
async fn waits_on_them(
    service: &Arc<Service>,
    vault: &Arc<Vault>,
    account: &Account,
    thread: &Thread,
    messages: &[Message],
    newest: &Message,
) -> CommandResult<bool> {
    let waits =
        crate::mail::followup::waits_on_reply(service, vault, account, thread, messages).await;
    if let Some(waits) = waits {
        return Ok(waits);
    }
    let (vault, id, from) = (vault.clone(), newest.id, newest.from.email.clone());
    let (subject, snippet) = (newest.subject.clone(), newest.snippet.clone());
    blocking(move || {
        let text = vault.body(id).map(|b| b.model_text()).unwrap_or(snippet);
        Ok(vault.mail_contacts()?.has_sent_to(&from)
            && looks_like_it_wants_a_reply(&subject, &voice::own_words(&text)))
    })
    .await
}
