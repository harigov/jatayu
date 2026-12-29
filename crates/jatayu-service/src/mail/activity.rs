//! What a rule did to mail by itself, as one row of what happened for each
//! batch, never one for each conversation. See `docs/plans/activity.md`.
//!
//! A row says how many and from whom, never a subject or a line of the mail.
//! Mail a notice put away, or an answered invitation, is on that notice's or
//! that reply's own row, not here.

use std::collections::HashSet;

use jatayu_core::Vault;
use jatayu_core::activity::{Activity, ActivityKind};
use jatayu_core::id::{ActivityId, ThreadId};
use jiff::Timestamp;

use crate::mail::screener::SCREENER_RULE;
use crate::mail::tidy::{SKIP_INBOX_RULE, TIDY_RULE};

/// The most senders a row names; the rest are counted.
const SENDERS_NAMED: usize = 5;

/// What was done with a conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Did {
    /// Held from the Inbox, for the person to decide about its sender.
    Held,
    Archived,
    Trashed,
    Spammed,
}

impl Did {
    /// The order a row says them in.
    const ALL: [Did; 4] = [Did::Held, Did::Archived, Did::Trashed, Did::Spammed];
}

/// One rule's batch as it grows. It keeps one row, written again as more is
/// added, so that a long pass which stops half way has said what it did.
#[derive(Debug, Clone)]
pub(crate) struct Batch {
    rule: &'static str,
    id: ActivityId,
    began: Option<Timestamp>,
    moved: HashSet<(Did, ThreadId)>,
    /// Each sender's name, once, in the order first met.
    senders: Vec<String>,
    /// Their addresses, lowercased.
    met: HashSet<String>,
    unwritten: bool,
}

impl Batch {
    pub(crate) fn new(rule: &'static str) -> Self {
        Self {
            rule,
            id: ActivityId::new(),
            began: None,
            moved: HashSet::new(),
            senders: Vec::new(),
            met: HashSet::new(),
            unwritten: false,
        }
    }

    /// Count `thread`, from the sender at `email`.
    pub(crate) fn add(&mut self, did: Did, thread: ThreadId, email: &str, name: &str) {
        self.unwritten |= self.moved.insert((did, thread));
        let email = email.trim().to_lowercase();
        if !email.is_empty() && self.met.insert(email.clone()) {
            let name = name.trim();
            self.senders.push(if name.is_empty() { email } else { name.to_string() });
        }
    }

    /// The row as it stands, or `None` when nothing was moved.
    fn row(&mut self, now: Timestamp) -> Option<Activity> {
        let counts: Vec<(Did, usize)> = Did::ALL
            .into_iter()
            .map(|did| (did, self.moved.iter().filter(|(d, _)| *d == did).count()))
            .filter(|(_, n)| *n > 0)
            .collect();
        if counts.is_empty() {
            return None;
        }
        let at = *self.began.get_or_insert(now);
        let mut row = row(self.rule, &counts, &self.senders, at)?;
        row.id = self.id;
        row.until = (now > at).then_some(now);
        Some(row)
    }

    /// Write the row, if there is more to say than when it was last written.
    pub(crate) fn write(&mut self, vault: &Vault, now: Timestamp) {
        if !self.unwritten {
            return;
        }
        if let Some(row) = self.row(now) {
            vault.record_activity(row);
            self.unwritten = false;
        }
    }
}

/// The row for what `rule` did: how many conversations, and from whom. `None`
/// when that is nothing.
fn row(rule: &str, counts: &[(Did, usize)], senders: &[String], at: Timestamp) -> Option<Activity> {
    let counts: Vec<(Did, usize)> = counts.iter().copied().filter(|(_, n)| *n > 0).collect();
    if counts.is_empty() {
        return None;
    }
    // With more than one thing done, who it was from is left to the detail.
    let from = match senders.len() {
        0 => String::new(),
        _ if counts.len() > 1 => String::new(),
        1 => " from 1 sender".to_string(),
        n => format!(" from {n} senders"),
    };
    let clauses: Vec<String> = counts
        .iter()
        .enumerate()
        .map(|(i, &(did, n))| {
            let what = match (i, n) {
                (0, 1) => format!("1 conversation{from}"),
                (0, n) => format!("{n} conversations{from}"),
                (_, n) => n.to_string(),
            };
            match did {
                Did::Held => format!("kept {what} out of your Inbox"),
                Did::Archived => format!("archived {what}"),
                Did::Trashed => format!("moved {what} to Trash"),
                Did::Spammed => format!("moved {what} to Spam"),
            }
        })
        .collect();
    let said = match clauses.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => clauses.concat(),
    };
    let mut chars = said.chars();
    let text: String = chars.next()?.to_uppercase().chain(chars).collect();

    let mut names = senders.iter().take(SENDERS_NAMED).cloned().collect::<Vec<_>>().join(", ");
    if senders.len() > SENDERS_NAMED {
        names.push_str(&format!(" and {} more", senders.len() - SENDERS_NAMED));
    }
    // The rule as the interface calls it.
    let by = match rule {
        SCREENER_RULE => "Screener",
        SKIP_INBOX_RULE => "Skip the Inbox",
        TIDY_RULE => "Tidying",
        _ => "A mail rule",
    };
    let mut row = Activity::new(ActivityKind::MailRule, at, text).by(by).with_detail(names);
    row.app = "mail".into();
    row.source = format!("mail:{rule}");
    row.opens = Some(jatayu_core::notice::app_address("mail"));
    Some(row)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at() -> Timestamp {
        Timestamp::from_second(1_798_000_000).unwrap()
    }

    fn names(n: usize) -> Vec<String> {
        (1..=n).map(|i| format!("S{i}")).collect()
    }

    #[test]
    fn a_row_says_how_many_and_from_whom() {
        let row = row(SCREENER_RULE, &[(Did::Held, 12)], &names(4), at()).unwrap();
        assert_eq!(row.text, "Kept 12 conversations from 4 senders out of your Inbox");
        assert_eq!(row.detail, "S1, S2, S3, S4");
        assert_eq!((row.by.as_str(), row.source.as_str()), ("Screener", "mail:screener"));
        assert_eq!((row.kind, row.app.as_str()), (ActivityKind::MailRule, "mail"));
        assert!(!row.weighty);
    }

    #[test]
    fn two_things_done_are_one_row_and_many_senders_are_counted() {
        let counts = [(Did::Archived, 30), (Did::Trashed, 5)];
        let row = row(TIDY_RULE, &counts, &names(12), at()).unwrap();
        assert_eq!(row.text, "Archived 30 conversations and moved 5 to Trash");
        assert_eq!(row.detail, "S1, S2, S3, S4, S5 and 7 more");
    }

    #[test]
    fn nothing_moved_is_no_row() {
        assert_eq!(row(TIDY_RULE, &[], &names(1), at()), None);
        assert_eq!(Batch::new(TIDY_RULE).row(at()), None);
    }

    #[test]
    fn a_batch_is_one_row_however_often_it_is_added_to() {
        let mut batch = Batch::new(SKIP_INBOX_RULE);
        let thread = ThreadId::new();
        batch.add(Did::Archived, thread, "News@Example.com", "");
        let first = batch.row(at()).unwrap();
        assert_eq!(first.text, "Archived 1 conversation from 1 sender");
        assert_eq!(first.detail, "news@example.com");
        batch.add(Did::Archived, thread, "news@example.com", "");
        batch.add(Did::Archived, ThreadId::new(), "news@example.com", "");
        let later = batch.row(at() + jiff::SignedDuration::from_secs(60)).unwrap();
        assert_eq!((later.id, later.at), (first.id, first.at));
        assert_eq!(later.text, "Archived 2 conversations from 1 sender");
    }
}
