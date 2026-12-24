//! What writing help has learned from the replies the person actually sent.
//!
//! The measured [`crate::mail::voice::VoiceProfile`] counts things -- how
//! long, which greeting, which sign-off. It cannot see how somebody answers:
//! that they say yes in one line, never apologise for a slow reply, turn a
//! request for a call into a time, or that the suggestions offered to them
//! keep being cut in half before they are sent. Those are what
//! [`VoiceLearning::notes`] are: short rules a model writes now and then from
//! their recent replies -- each beside the message it answered and, when
//! there were any, the replies that were suggested for it -- and every
//! drafting prompt carries, under what the person has said themselves in
//! Settings → Mail writing, which wins.
//!
//! Learning runs in `jatayu_service::mail::voicelearn`, on the medium model,
//! behind the same writing-help switch and acknowledgement as everything else
//! that writes mail for them, and only while [`crate::mail::MailWriting::learn`]
//! is on. The notes are shown in Settings → Mail writing, where they can be
//! edited or forgotten.
//!
//! Its own sealed row rather than a field of [`crate::mail::MailWriting`]:
//! that one is the person's, saved whole from the settings pane, and a save
//! made from a pane opened before a pass finished would put back the notes
//! the pass had just replaced.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::id::{AccountId, MailMessageId, ThreadId};

/// Longest [`VoiceLearning::notes`] may be. They go with every suggested
/// reply, on the fastest model there is.
pub const MAX_NOTES_CHARS: usize = 2_000;
/// How many [`OfferedReplies`] are kept waiting for the person's own reply.
pub const MAX_OFFERED: usize = 40;
/// How long an [`OfferedReplies`] waits for the person's own reply before it
/// is let go: a thread nobody answered in a month tells nothing about how
/// they answer.
pub const OFFERED_KEEP_DAYS: i64 = 30;
/// How many threads' [`ReadyReplies`] are kept.
pub const MAX_READY: usize = 40;
/// How long [`ReadyReplies`] are good for, and how new mail has to be for any to be
/// written ahead: long enough for Friday's mail on Monday morning. What they were
/// written from -- notes, tasks, a calendar -- moves on.
pub const READY_DAYS: i64 = 3;

/// The sealed singleton behind "What it has learned" in Settings → Mail
/// writing.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct VoiceLearning {
    /// What was learned about how they reply, one rule a line. Empty until
    /// the first pass, or after they asked for it to be forgotten.
    #[serde(default)]
    pub notes: String,
    /// When the notes were last written, by a pass or by the person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub learned_at: Option<Timestamp>,
    /// How many of their replies the notes have been learned from, all told.
    #[serde(default)]
    pub replies_read: u32,
    /// The newest reply of theirs already learned from. The next pass reads
    /// only replies sent after it. `None`: nothing yet, so the first pass
    /// reads back a few weeks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub learned_through: Option<Timestamp>,
    /// The person edited the notes by hand since the last pass. The next pass
    /// starts from their edit and keeps it unless their replies plainly say
    /// otherwise.
    #[serde(default)]
    pub edited: bool,
    /// Suggested replies offered recently, waiting for the person's own reply
    /// in the same thread to be read beside them. Never shown anywhere.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offered: Vec<OfferedReplies>,
    /// Suggested replies as they were written, most of them before the thread was
    /// opened: what it shows until something new comes to it. Here rather than in a
    /// record of their own because they are [`Self::offered`] the moment they are
    /// shown.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ready: Vec<ReadyReplies>,
}

/// The replies that were suggested for one message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct OfferedReplies {
    pub account: AccountId,
    pub thread: ThreadId,
    /// The message they were suggested as replies to.
    pub message: MailMessageId,
    pub at: Timestamp,
    /// Each reply's whole text, as offered.
    pub replies: Vec<String>,
}

/// The replies written for a message, with or without anybody waiting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ReadyReplies {
    pub account: AccountId,
    pub thread: ThreadId,
    /// The message they answer. Once it is not the thread's newest, they are of no
    /// use.
    pub message: MailMessageId,
    pub at: Timestamp,
    /// Empty when a model was asked and wrote nothing that could be offered, which
    /// keeps it from being asked again until somebody opens the thread.
    pub replies: Vec<ReadyReply>,
}

/// One of them, as plain text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ReadyReply {
    /// What its button says.
    pub label: String,
    pub text: String,
}

impl VoiceLearning {
    /// Notes the person typed: checked the way their instructions are.
    pub fn validate(&self) -> Result<()> {
        if self.notes.chars().count() > MAX_NOTES_CHARS {
            return Err(Error::Invalid(format!(
                "that is too long to go with every reply; keep it under {MAX_NOTES_CHARS} \
                 characters"
            )));
        }
        Ok(())
    }

    /// Keep `offered` for `message`, replacing an earlier set for the same
    /// message, dropping what is older than [`OFFERED_KEEP_DAYS`] and, past
    /// [`MAX_OFFERED`], the oldest.
    pub fn remember_offered(&mut self, offered: OfferedReplies, now: Timestamp) {
        self.offered.retain(|o| o.message != offered.message);
        self.offered.push(offered);
        self.forget_stale_offers(now);
    }

    /// Drop offers older than [`OFFERED_KEEP_DAYS`], and the oldest past
    /// [`MAX_OFFERED`].
    pub fn forget_stale_offers(&mut self, now: Timestamp) {
        let oldest = now - jiff::SignedDuration::from_hours(24 * OFFERED_KEEP_DAYS);
        self.offered.retain(|o| o.at >= oldest);
        self.offered.sort_by_key(|o| o.at);
        let over = self.offered.len().saturating_sub(MAX_OFFERED);
        self.offered.drain(..over);
    }

    /// Keep `ready` for its thread, in place of any it had, dropping what is older
    /// than [`READY_DAYS`] and, past [`MAX_READY`], the oldest.
    pub fn keep_ready(&mut self, ready: ReadyReplies, now: Timestamp) {
        let oldest = now - jiff::SignedDuration::from_hours(24 * READY_DAYS);
        self.ready.retain(|r| r.thread != ready.thread && r.at >= oldest);
        self.ready.push(ready);
        self.ready.sort_by_key(|r| r.at);
        let over = self.ready.len().saturating_sub(MAX_READY);
        self.ready.drain(..over);
    }

    /// Whether replies to a message that came at `date` are worth writing ahead: past
    /// [`MAX_READY`] only for newer mail than what is kept, or two threads would push
    /// each other out, and be written again, for as long as both waited.
    pub fn has_room_for(&self, date: Timestamp, now: Timestamp) -> bool {
        let oldest = now - jiff::SignedDuration::from_hours(24 * READY_DAYS);
        let kept: Vec<Timestamp> =
            self.ready.iter().map(|r| r.at).filter(|at| *at >= oldest).collect();
        kept.len() < MAX_READY || kept.iter().min().is_some_and(|at| date > *at)
    }

    /// What was written ahead for `message`, if it was and is still good at `now`.
    pub fn ready_for(&self, message: MailMessageId, now: Timestamp) -> Option<&ReadyReplies> {
        let oldest = now - jiff::SignedDuration::from_hours(24 * READY_DAYS);
        self.ready.iter().find(|r| r.message == message && r.at >= oldest)
    }

    /// The replies offered for `message`, if any were.
    pub fn offered_for(&self, message: MailMessageId) -> Option<&OfferedReplies> {
        self.offered.iter().find(|o| o.message == message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(message: MailMessageId, at: Timestamp) -> OfferedReplies {
        OfferedReplies {
            account: AccountId::new(),
            thread: ThreadId::new(),
            message,
            at,
            replies: vec!["Sounds good.".into()],
        }
    }

    #[test]
    fn nothing_learned_reads_as_the_default() {
        let read: VoiceLearning = serde_json::from_str("{}").unwrap();
        assert_eq!(read, VoiceLearning::default());
        assert!(read.notes.is_empty() && read.learned_at.is_none());
    }

    /// Two threads that both wait must not push each other out, and be written again,
    /// every time round.
    #[test]
    fn past_the_most_kept_only_newer_mail_is_worth_writing_ahead_for() {
        let now = Timestamp::now();
        let ago = |hours: i64| now - jiff::SignedDuration::from_hours(hours);
        let ready = |at: Timestamp| ReadyReplies {
            account: AccountId::new(),
            thread: ThreadId::new(),
            message: MailMessageId::new(),
            at,
            replies: Vec::new(),
        };
        let mut l = VoiceLearning::default();
        assert!(l.has_room_for(ago(40), now));
        l.ready = (0..MAX_READY).map(|_| ready(ago(5))).collect();
        assert!(l.has_room_for(ago(1), now), "newer than what is kept");
        assert!(!l.has_room_for(ago(5), now), "as old as the oldest kept");
        assert!(!l.has_room_for(ago(9), now));
        // One too old to be offered takes nobody's place.
        l.ready[0].at = ago(24 * READY_DAYS + 1);
        assert!(l.has_room_for(ago(9), now));
    }

    #[test]
    fn offers_are_kept_once_each_for_a_month_and_forty_at_most() {
        let now = Timestamp::now();
        let mut l = VoiceLearning::default();
        let m = MailMessageId::new();
        l.remember_offered(offer(m, now), now);
        l.remember_offered(offer(m, now), now);
        assert_eq!(l.offered.len(), 1, "a second set for one message replaces the first");

        let old = now - jiff::SignedDuration::from_hours(24 * (OFFERED_KEEP_DAYS + 1));
        l.offered.push(offer(MailMessageId::new(), old));
        l.forget_stale_offers(now);
        assert_eq!(l.offered.len(), 1);

        for _ in 0..MAX_OFFERED + 5 {
            l.remember_offered(offer(MailMessageId::new(), now), now);
        }
        assert_eq!(l.offered.len(), MAX_OFFERED);
        assert!(l.offered_for(m).is_none(), "the oldest went first");
    }

    #[test]
    fn what_is_written_ahead_is_kept_once_a_thread_for_three_days_and_forty_at_most() {
        let now = Timestamp::now();
        let ready = |thread: ThreadId, at: Timestamp| ReadyReplies {
            account: AccountId::new(),
            thread,
            message: MailMessageId::new(),
            at,
            replies: vec![ReadyReply { label: "Yes".into(), text: "Yes.".into() }],
        };
        let mut l = VoiceLearning::default();
        let thread = ThreadId::new();
        let first = ready(thread, now);
        l.keep_ready(first.clone(), now);
        assert_eq!(l.ready_for(first.message, now), Some(&first));
        let second = ready(thread, now);
        l.keep_ready(second.clone(), now);
        assert!(l.ready_for(first.message, now).is_none(), "the thread has moved on");
        let later = now + jiff::SignedDuration::from_hours(24 * READY_DAYS + 1);
        assert!(l.ready_for(second.message, later).is_none());
        for _ in 0..MAX_READY + 5 {
            l.keep_ready(ready(ThreadId::new(), now), now);
        }
        assert_eq!(l.ready.len(), MAX_READY);
        l.keep_ready(ready(ThreadId::new(), later), later);
        assert_eq!(l.ready.len(), 1);
        // A vault from before there were any reads as having none.
        let old: VoiceLearning = serde_json::from_str(r#"{"notes":"Short."}"#).unwrap();
        assert!(old.ready.is_empty());
    }

    #[test]
    fn notes_have_a_limit() {
        let mut l = VoiceLearning { notes: "x".repeat(MAX_NOTES_CHARS), ..Default::default() };
        l.validate().unwrap();
        l.notes.push('x');
        assert!(l.validate().is_err());
    }
}
