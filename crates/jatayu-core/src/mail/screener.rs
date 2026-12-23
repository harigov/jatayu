//! The Screener's pure rules: who a new sender is, and what to do with their
//! mail.
//!
//! The person's record of who is known -- own addresses, addresses they have
//! written to, and Contacts -- is gathered by the service; [`judge`] decides
//! Pass, Hold or Trash from it without a vault or a clock of its own.
//!
//! # Who counts as known
//!
//! An exact address the person has sent mail to is enough, as it is for every
//! other mail rule here. Trusting a whole organisation needs more than the
//! sender's own word: only `Message::authenticated == Some(true)` lets a
//! colleague at an organisation the person writes to pass, because a header
//! can claim any address it likes. Public mail domains are never an
//! organisation; the person may add one to or take one off that list.

use std::collections::{HashMap, HashSet};

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::id::AccountId;

pub use super::engagement::FadedStats;

/// How long a block has to stand before whoever was waiting in the Screener
/// under it is taken off that list: longer than its Undo is offered.
const BLOCK_SETTLES: SignedDuration = SignedDuration::from_mins(1);

/// The Screener's one sealed record, per vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct Screener {
    /// Holding mail from new senders until the person decides.
    pub on: bool,
    /// Let a held stranger's thread through (still asking) when a model says
    /// they are waiting on the person.
    pub let_urgent_through: bool,
    /// Mail domains the person has made public beyond the built-in list.
    pub public_domains_added: Vec<String>,
    /// Built-in public domains the person has said are organisations.
    pub public_domains_removed: Vec<String>,
    /// What the person said about an address or organisation, in the order
    /// they said it. A block is kept over what it was made over, one block
    /// deep -- see [`Self::block`].
    pub decisions: Vec<ScreenDecision>,
    /// Senders held for a decision, newest first by `since`. Read through
    /// [`Self::undecided`]: some may just have been blocked.
    pub waiting: Vec<WaitingSender>,
    /// When the weekly faded-sender look last ran.
    pub faded_checked_at: Option<Timestamp>,
    /// When the Screener was switched on; only mail newer than this is held.
    pub since: Option<Timestamp>,
}

impl Default for Screener {
    fn default() -> Self {
        Self {
            on: false,
            let_urgent_through: true,
            public_domains_added: Vec::new(),
            public_domains_removed: Vec::new(),
            decisions: Vec::new(),
            waiting: Vec::new(),
            faded_checked_at: None,
            since: None,
        }
    }
}

impl Screener {
    /// What the person decided about mail from `email`, for the address or
    /// else for everybody at its organisation; `None` when they have not, or
    /// a Keep has run out.
    pub fn decided(&self, email: &str, now: Timestamp) -> Option<&ScreenDecision> {
        if self.decisions.is_empty() {
            return None;
        }
        decision_for(&self.decisions, &SenderKey::Address(mailbox_key(email)), now).or_else(|| {
            let org = organisation(email, self)?;
            decision_for(&self.decisions, &SenderKey::Organisation(org), now)
        })
    }

    /// When the person blocked `email`, or everybody at its organisation;
    /// `None` when they have not. A block stands whether or not the Screener
    /// is on.
    pub fn blocked_since(&self, email: &str, now: Timestamp) -> Option<Timestamp> {
        self.decided(email, now).filter(|d| d.verdict == Verdict::Block).map(|d| d.at)
    }

    /// Whether mail from `email` is blocked -- see [`Self::blocked_since`].
    pub fn blocks(&self, email: &str, now: Timestamp) -> bool {
        self.blocked_since(email, now).is_some()
    }

    /// Everybody blocked: the block that stands for each address or domain.
    pub fn blocked(&self) -> Vec<&ScreenDecision> {
        let mut standing: HashMap<&SenderKey, &ScreenDecision> = HashMap::new();
        for decision in &self.decisions {
            standing
                .entry(&decision.key)
                .and_modify(|d| {
                    if decision.at >= d.at {
                        *d = decision;
                    }
                })
                .or_insert(decision);
        }
        standing.into_values().filter(|d| d.verdict == Verdict::Block).collect()
    }

    /// Who waits for a decision. Somebody blocked while they waited stays on
    /// [`Self::waiting`] a while, for [`Self::undo_block`], but not here.
    pub fn undecided(&self, now: Timestamp) -> impl Iterator<Item = &WaitingSender> {
        self.waiting.iter().filter(move |w| !self.blocks(&w.email, now))
    }

    /// Block each of `keys`, their mail to go to Spam when `spam` rather than
    /// to Trash. What was decided about one before, an earlier block
    /// included, is kept under this one, which being newer is what stands;
    /// so is their place in the Screener. [`Self::undo_block`] leaves the
    /// sender as they were.
    pub fn block(&mut self, keys: &[SenderKey], spam: bool, at: Timestamp) {
        self.forget_blocked_waiting(at);
        // One block deep: only the one that stood until now is worth keeping.
        let named: HashSet<&SenderKey> = keys.iter().collect();
        let stood: HashMap<SenderKey, Timestamp> = self
            .blocked()
            .into_iter()
            .filter(|d| named.contains(&d.key))
            .map(|d| (d.key.clone(), d.at))
            .collect();
        self.decisions.retain(|d| {
            d.verdict != Verdict::Block
                || !named.contains(&d.key)
                || stood.get(&d.key).is_some_and(|at| *at == d.at)
        });
        let mut seen = HashSet::new();
        self.decisions.extend(
            keys.iter().filter(|key| seen.insert(*key)).map(|key| ScreenDecision {
                key: key.clone(),
                verdict: Verdict::Block,
                at,
                spam,
            }),
        );
    }

    /// Take back the last block of each of `keys` as though it had never been
    /// made: what it was made over stands again, and whoever was waiting in
    /// the Screener waits there again.
    pub fn undo_block(&mut self, keys: &[SenderKey]) {
        let mut left: HashSet<&SenderKey> = keys.iter().collect();
        // Appended as they are made, so the last of a key's is its newest.
        for i in (0..self.decisions.len()).rev() {
            let decision = &self.decisions[i];
            if decision.verdict == Verdict::Block && left.remove(&decision.key) {
                self.decisions.remove(i);
            }
        }
    }

    /// Stop blocking each of `keys`, however often they were blocked.
    pub fn unblock(&mut self, keys: &[SenderKey], now: Timestamp) {
        self.forget_blocked_waiting(now);
        let keys: HashSet<&SenderKey> = keys.iter().collect();
        self.decisions.retain(|d| d.verdict != Verdict::Block || !keys.contains(&d.key));
    }

    /// Take off the waiting list whoever has been blocked for longer than an
    /// Undo is ever offered: a sender unblocked next month is not waiting
    /// since last month.
    pub fn forget_blocked_waiting(&mut self, now: Timestamp) {
        let settled: Vec<bool> = self
            .waiting
            .iter()
            .map(|w| {
                self.blocked_since(&w.email, now)
                    .is_some_and(|since| now.duration_since(since) > BLOCK_SETTLES)
            })
            .collect();
        let mut settled = settled.into_iter();
        self.waiting.retain(|_| !settled.next().unwrap_or(false));
    }

    /// The person said mail from `email` is not spam: take back any block of
    /// the address, and let it through should everybody at its organisation
    /// be blocked. Answers whether that changed anything.
    pub fn not_spam(&mut self, email: &str, at: Timestamp) -> bool {
        let before = self.decisions.len();
        let key = SenderKey::Address(mailbox_key(email));
        self.unblock(std::slice::from_ref(&key), at);
        let unblocked = self.decisions.len() != before;
        if !self.blocks(email, at) {
            return unblocked;
        }
        self.decisions.retain(|d| d.key != key);
        self.decisions.push(ScreenDecision {
            key,
            verdict: Verdict::Allow { category: None },
            at,
            spam: false,
        });
        true
    }
}

/// Who a decision is about: one mailbox, or a registrable domain.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
pub enum SenderKey {
    /// Keyed by mailbox: lower-cased, a `+tag` dropped, Gmail's dots folded.
    Address(String),
    /// A registrable domain (`acme.com`), never a public mail provider.
    Organisation(String),
}

/// What the person decided about a sender.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
pub enum Verdict {
    Allow { category: Option<String> },
    Block,
    Keep { until: Timestamp },
}

/// One standing decision, when it was made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ScreenDecision {
    pub key: SenderKey,
    pub verdict: Verdict,
    pub at: Timestamp,
    /// Of a [`Verdict::Block`]: the person marked them as spam, so their mail
    /// goes to Spam rather than Trash. Beside the verdict rather than in it,
    /// so a copy of the app from before it still reads the block.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub spam: bool,
}

/// Why a sender is waiting in the Screener.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum WaitReason {
    /// First-time sender.
    New,
    /// Somebody whose mail the person stopped reading.
    Faded(FadedStats),
}

/// One sender waiting in the Screener: held until the person decides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct WaitingSender {
    pub account: AccountId,
    pub email: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub reason: WaitReason,
    pub since: Timestamp,
    /// Released as urgent while the decision is still asked.
    #[serde(default)]
    pub let_through: bool,
}

/// One clear row of `screener_held`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenerHeld {
    pub thread: crate::id::ThreadId,
    pub account: AccountId,
    pub held: Timestamp,
}

/// What to do with one message from `sender`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Judgement {
    Pass,
    Hold,
    Trash,
}

/// Everything [`judge`] knows besides the sender and the Screener's public
/// domain lists. Address sets hold [`mailbox_key`]s; organisation sets hold
/// registrable domains.
#[derive(Debug, Clone)]
pub struct JudgeFacts<'a> {
    pub public_domains_added: &'a [String],
    pub public_domains_removed: &'a [String],
    pub decisions: &'a [ScreenDecision],
    pub own_addresses: &'a HashSet<String>,
    pub own_organisations: &'a HashSet<String>,
    pub written_addresses: &'a HashSet<String>,
    pub written_organisations: &'a HashSet<String>,
    /// Addresses on the Contacts (Keep-in-touch) shelf, as mailbox keys.
    pub contacts: &'a HashSet<String>,
    /// Addresses waiting in the Screener because the person stopped reading
    /// them (`WaitReason::Faded`), as mailbox keys. New mail from them stays
    /// held even when they would otherwise pass.
    pub faded_waiting: &'a HashSet<String>,
    pub wrote_in_thread: bool,
    pub authenticated: Option<bool>,
    pub now: Timestamp,
}

/// One address as a mailbox: lower-cased, a `+tag` dropped, and on Gmail the
/// dots and `googlemail.com` folded exactly as `arrivals::mailbox_key` does.
pub fn mailbox_key(email: &str) -> String {
    let email = email.trim().to_lowercase();
    let Some((local, domain)) = email.rsplit_once('@') else { return email };
    let local = local.split('+').next().unwrap_or(local);
    match domain {
        "gmail.com" | "googlemail.com" => format!("{}@gmail.com", local.replace('.', "")),
        _ => format!("{local}@{domain}"),
    }
}

/// The registrable domain of `address` when it counts as an organisation:
/// not a public mail provider, unless the person removed it from that list;
/// `None` for a public domain, a domain the person added as public, and
/// anything that is not an address.
pub fn organisation(address: &str, screener: &Screener) -> Option<String> {
    organisation_with(address, &screener.public_domains_added, &screener.public_domains_removed)
}

/// [`organisation`] against the two public-domain lists directly.
pub fn organisation_with(address: &str, added: &[String], removed: &[String]) -> Option<String> {
    let listed = |list: &[String], domain: &str| {
        list.iter().any(|d| d.trim().trim_end_matches('.').eq_ignore_ascii_case(domain))
    };
    if let Some(domain) = crate::vouch::sender_domain(address) {
        if listed(added, &domain) {
            return None;
        }
        return Some(domain);
    }
    // `sender_domain` says `None` both for a public provider and for a
    // malformed address; only a real registrable domain the person removed
    // from the public list is an organisation here.
    let domain = raw_registrable_domain(address)?;
    if listed(removed, &domain) { Some(domain) } else { None }
}

/// The same validation `vouch::sender_domain` applies, returning the
/// registrable domain even when it is a built-in public provider.
fn raw_registrable_domain(address: &str) -> Option<String> {
    let (_, host) = address.trim().rsplit_once('@')?;
    let host = host.trim().trim_end_matches('>').trim_end_matches('.');
    if host.is_empty() || !host.contains('.') {
        return None;
    }
    let well_formed = host
        .split('.')
        .all(|l| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    let named =
        host.rsplit('.').next().is_some_and(|tld| tld.chars().any(|c| c.is_ascii_alphabetic()));
    if !well_formed || !named {
        return None;
    }
    let domain = crate::screentime::domain::registrable(host);
    domain.contains('.').then_some(domain)
}

/// The latest standing decision for `key` at `now`; an expired Keep is not
/// standing any more.
fn decision_for<'a>(
    decisions: &'a [ScreenDecision],
    key: &SenderKey,
    now: Timestamp,
) -> Option<&'a ScreenDecision> {
    decisions
        .iter()
        .filter(|d| &d.key == key)
        .filter(|d| match &d.verdict {
            Verdict::Keep { until } => *until > now,
            _ => true,
        })
        .max_by_key(|d| d.at)
}

/// What to do with mail from `sender`: follow the Screener's rules in order.
///
/// Own address passes; then any decision for the address; then own
/// organisation passes; then any decision for the organisation; then a thread
/// the person wrote in passes; then a sender waiting in the Screener as faded
/// is held; then anyone the person wrote to or a Contact passes; then a
/// colleague at an organisation the person has written to, only when the
/// message authenticated; otherwise it is held.
pub fn judge(sender: &str, facts: &JudgeFacts<'_>) -> Judgement {
    let key = mailbox_key(sender);
    let org = organisation_with(sender, facts.public_domains_added, facts.public_domains_removed);
    if facts.own_addresses.contains(&key) {
        return Judgement::Pass;
    }
    let by_address = SenderKey::Address(key.clone());
    if let Some(decision) = decision_for(facts.decisions, &by_address, facts.now) {
        return judgement_of(&decision.verdict);
    }
    if org.as_ref().is_some_and(|o| facts.own_organisations.contains(o)) {
        return Judgement::Pass;
    }
    if let Some(org) = &org
        && let Some(decision) =
            decision_for(facts.decisions, &SenderKey::Organisation(org.clone()), facts.now)
    {
        return judgement_of(&decision.verdict);
    }
    // A reply in a conversation the person is part of always reaches them.
    if facts.wrote_in_thread {
        return Judgement::Pass;
    }
    if facts.faded_waiting.contains(&key) {
        return Judgement::Hold;
    }
    if facts.written_addresses.contains(&key) || facts.contacts.contains(&key) {
        return Judgement::Pass;
    }
    if let Some(org) = &org
        && facts.written_organisations.contains(org)
        && facts.authenticated == Some(true)
    {
        return Judgement::Pass;
    }
    Judgement::Hold
}

fn judgement_of(verdict: &Verdict) -> Judgement {
    match verdict {
        Verdict::Allow { .. } | Verdict::Keep { .. } => Judgement::Pass,
        Verdict::Block => Judgement::Trash,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(secs: i64) -> Timestamp {
        Timestamp::from_second(1_700_000_000 + secs).unwrap()
    }

    fn keys(list: &[&str]) -> HashSet<String> {
        list.iter().map(|a| mailbox_key(a)).collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn facts<'a>(
        own: &'a HashSet<String>,
        own_orgs: &'a HashSet<String>,
        written: &'a HashSet<String>,
        written_orgs: &'a HashSet<String>,
        contacts: &'a HashSet<String>,
        faded: &'a HashSet<String>,
        decisions: &'a [ScreenDecision],
    ) -> JudgeFacts<'a> {
        JudgeFacts {
            public_domains_added: &[],
            public_domains_removed: &[],
            decisions,
            own_addresses: own,
            own_organisations: own_orgs,
            written_addresses: written,
            written_organisations: written_orgs,
            contacts,
            faded_waiting: faded,
            wrote_in_thread: false,
            authenticated: None,
            now: at(0),
        }
    }

    #[test]
    fn own_addresses_and_own_organisations_pass() {
        let own = keys(&["me@acme.com"]);
        let own_orgs: HashSet<String> = ["acme.com".to_string()].into_iter().collect();
        let (written, orgs, contacts) = (HashSet::new(), HashSet::new(), HashSet::new());
        let faded = HashSet::new();
        let f = facts(&own, &own_orgs, &written, &orgs, &contacts, &faded, &[]);
        assert_eq!(judge("me@acme.com", &f), Judgement::Pass);
        assert_eq!(judge("Sam+lists@acme.com", &f), Judgement::Pass);
        assert_eq!(judge("colleague@acme.com", &f), Judgement::Pass, "own organisation");
        let plain_own = keys(&["sam@gmail.com"]);
        let empty = HashSet::new();
        let f = facts(&plain_own, &empty, &empty, &empty, &empty, &empty, &[]);
        assert_eq!(judge("s.a.m+tag@googlemail.com", &f), Judgement::Pass);
    }

    #[test]
    fn decisions_are_checked_for_the_address_then_the_organisation() {
        let empty = HashSet::new();
        let decisions = vec![
            ScreenDecision {
                key: SenderKey::Address("bob@acme.com".into()),
                verdict: Verdict::Block,
                at: at(1),
                spam: false,
            },
            ScreenDecision {
                key: SenderKey::Organisation("acme.com".into()),
                verdict: Verdict::Allow { category: None },
                at: at(2),
                spam: false,
            },
        ];
        let f = facts(&empty, &empty, &empty, &empty, &empty, &empty, &decisions);
        assert_eq!(judge("bob@acme.com", &f), Judgement::Trash);
        assert_eq!(judge("alice@acme.com", &f), Judgement::Pass);

        let keep = vec![ScreenDecision {
            key: SenderKey::Address("bob@acme.com".into()),
            verdict: Verdict::Keep { until: at(10) },
            at: at(1),
            spam: false,
        }];
        let mut f = facts(&empty, &empty, &empty, &empty, &empty, &empty, &keep);
        assert_eq!(judge("bob@acme.com", &f), Judgement::Pass);
        f.now = at(11);
        assert_eq!(judge("bob@acme.com", &f), Judgement::Hold);
    }

    #[test]
    fn a_block_of_one_colleague_holds_and_the_address_beats_the_organisation() {
        let own = keys(&["me@acme.com"]);
        let own_orgs: HashSet<String> = ["acme.com".to_string()].into_iter().collect();
        let empty = HashSet::new();
        let decisions = [ScreenDecision {
            key: SenderKey::Address("robot@acme.com".into()),
            verdict: Verdict::Block,
            at: at(0),
            spam: false,
        }];
        let f = facts(&own, &own_orgs, &empty, &empty, &empty, &empty, &decisions);
        assert_eq!(judge("robot@acme.com", &f), Judgement::Trash);
        assert_eq!(judge("colleague@acme.com", &f), Judgement::Pass);

        let mut screener = Screener::default();
        let ana = [SenderKey::Address("ana@deals.top".into())];
        screener.decisions.push(ScreenDecision {
            key: ana[0].clone(),
            verdict: Verdict::Allow { category: None },
            at: at(0),
            spam: false,
        });
        screener.block(&[SenderKey::Organisation("deals.top".into())], true, at(1));
        assert_eq!(screener.blocked_since("win@mail.deals.top", at(2)), Some(at(1)));
        assert!(!screener.blocks("Ana+x@deals.top", at(2)), "allowed by name");
        assert!(!screener.blocks("ana@gmail.com", at(2)));
        for minute in 2..6 {
            screener.block(&ana, false, at(minute));
        }
        assert!(screener.blocks("ana@deals.top", at(6)));
        assert_eq!(screener.decisions.len(), 4, "two blocks at most, over what was allowed");
        assert_eq!(screener.blocked().len(), 2, "and one of them stands, beside the domain's");
        screener.unblock(&ana, at(6));
        assert!(!screener.blocks("ana@deals.top", at(6)), "as they were: allowed");
    }

    #[test]
    fn undoing_a_block_leaves_the_one_before_it_and_the_wait() {
        let waiting = |email: &str| WaitingSender {
            account: AccountId::new(),
            email: email.into(),
            name: None,
            reason: WaitReason::New,
            since: at(0),
            let_through: false,
        };
        let mut screener = Screener {
            waiting: vec![waiting("win@deals.top"), waiting("ana@acme.com")],
            ..Screener::default()
        };
        let win = [SenderKey::Address("win@deals.top".into())];
        let names =
            |s: &Screener, now| s.undecided(now).map(|w| w.email.clone()).collect::<Vec<_>>();
        screener.block(&win, true, at(1));
        assert_eq!(names(&screener, at(1)), ["ana@acme.com"]);
        screener.undo_block(&win);
        assert_eq!(names(&screener, at(1)), ["win@deals.top", "ana@acme.com"], "waiting again");

        // Marked as spam long ago, and blocked now: undone, spam it stays.
        screener.block(&win, true, at(1));
        screener.block(&win, false, at(500));
        assert!(!screener.decided("win@deals.top", at(501)).unwrap().spam);
        screener.undo_block(&win);
        assert!(screener.decided("win@deals.top", at(501)).unwrap().spam);
        screener.unblock(&win, at(501));
        assert_eq!(names(&screener, at(501)), ["ana@acme.com"], "not waiting since last month");
        screener.undo_block(&win);
        assert!(screener.decisions.is_empty(), "nothing left to undo");
    }

    #[test]
    fn not_spam_takes_back_a_block_and_lets_one_address_through_a_blocked_domain() {
        let mut screener = Screener::default();
        screener.block(&[SenderKey::Address("news@paper.example".into())], true, at(1));
        assert!(screener.decided("news@paper.example", at(2)).unwrap().spam);
        assert!(screener.not_spam("News@paper.example", at(2)));
        assert!(screener.decisions.is_empty(), "nothing is left to say about them");
        assert!(!screener.not_spam("news@paper.example", at(2)), "and nothing changes twice");

        screener.block(&[SenderKey::Organisation("deals.top".into())], true, at(3));
        assert!(screener.not_spam("ana@deals.top", at(4)));
        assert!(!screener.blocks("ana@deals.top", at(5)));
        assert!(screener.blocks("bob@deals.top", at(5)), "the rest of them stay blocked");
    }

    #[test]
    fn a_block_written_before_spam_was_told_apart_goes_to_trash() {
        let old = r#"{"key":{"type":"address","value":"a@b.example"},"verdict":{"type":"block"},"at":"2026-12-01T00:00:00Z"}"#;
        let read: ScreenDecision = serde_json::from_str(old).unwrap();
        assert!(!read.spam);
        assert!(!serde_json::to_string(&read).unwrap().contains("spam"), "written as it was");
    }

    #[test]
    fn written_addresses_contacts_and_threads_pass() {
        let empty = HashSet::new();
        let written = keys(&["dana@acme.com"]);
        let contacts = keys(&["kim@example.org"]);
        let f = facts(&empty, &empty, &written, &empty, &contacts, &empty, &[]);
        assert_eq!(judge("dana@acme.com", &f), Judgement::Pass);
        assert_eq!(judge("kim@example.org", &f), Judgement::Pass);
        let none = HashSet::new();
        let mut f = facts(&empty, &empty, &none, &empty, &empty, &empty, &[]);
        f.wrote_in_thread = true;
        assert_eq!(judge("anyone@example.com", &f), Judgement::Pass);
    }

    #[test]
    fn a_colleague_passes_only_when_authenticated_and_never_at_a_public_domain() {
        let empty = HashSet::new();
        let written = keys(&["dana@acme.com"]);
        let orgs: HashSet<String> = ["acme.com".to_string()].into_iter().collect();
        let mut f = facts(&empty, &empty, &written, &orgs, &empty, &empty, &[]);
        assert_eq!(judge("new@acme.com", &f), Judgement::Hold, "spoofed header");
        f.authenticated = Some(false);
        assert_eq!(judge("new@acme.com", &f), Judgement::Hold);
        f.authenticated = Some(true);
        assert_eq!(judge("new@acme.com", &f), Judgement::Pass);

        let gmail_orgs: HashSet<String> = ["gmail.com".to_string()].into_iter().collect();
        let written_gmail = keys(&["friend@gmail.com"]);
        let mut f = facts(&empty, &empty, &written_gmail, &gmail_orgs, &empty, &empty, &[]);
        f.authenticated = Some(true);
        assert_eq!(judge("stranger@gmail.com", &f), Judgement::Hold);
    }

    #[test]
    fn public_domain_lists_change_what_counts_as_an_organisation() {
        let screener = Screener::default();
        assert_eq!(organisation("a@gmail.com", &screener), None);
        assert_eq!(organisation("a@mail.acme.com", &screener).as_deref(), Some("acme.com"));
        assert_eq!(organisation("a@localhost", &screener), None);

        let added =
            Screener { public_domains_added: vec!["acme.com".into()], ..Default::default() };
        assert_eq!(organisation("a@mail.acme.com", &added), None);

        let removed =
            Screener { public_domains_removed: vec!["GMAIL.COM".into()], ..Default::default() };
        assert_eq!(organisation("a@mail.gmail.com", &removed).as_deref(), Some("gmail.com"));

        let yahoo =
            Screener { public_domains_removed: vec!["yahoo.co.uk".into()], ..Default::default() };
        assert_eq!(organisation("a@yahoo.co.uk", &yahoo).as_deref(), Some("yahoo.co.uk"));
    }

    #[test]
    fn a_removed_public_domain_counts_as_an_organisation_for_a_colleague() {
        let empty: HashSet<String> = HashSet::new();
        let orgs: HashSet<String> = ["gmail.com".to_string()].into_iter().collect();
        let none: Vec<String> = Vec::new();
        let removed = vec!["gmail.com".to_string()];
        let f = JudgeFacts {
            public_domains_added: &none,
            public_domains_removed: &removed,
            decisions: &[],
            own_addresses: &empty,
            own_organisations: &empty,
            written_addresses: &empty,
            written_organisations: &orgs,
            contacts: &empty,
            faded_waiting: &empty,
            wrote_in_thread: false,
            authenticated: Some(true),
            now: at(0),
        };
        assert_eq!(judge("new@gmail.com", &f), Judgement::Pass);
        let f = JudgeFacts { public_domains_removed: &none, ..f };
        assert_eq!(judge("new@gmail.com", &f), Judgement::Hold);
    }

    #[test]
    fn everything_else_is_held() {
        let empty = HashSet::new();
        let f = facts(&empty, &empty, &empty, &empty, &empty, &empty, &[]);
        assert_eq!(judge("stranger@example.com", &f), Judgement::Hold);
        assert_eq!(judge("not-an-address", &f), Judgement::Hold);
    }

    #[test]
    fn a_sender_waiting_as_faded_is_held_even_when_known() {
        let empty = HashSet::new();
        let written = keys(&["dana@acme.com"]);
        let faded = keys(&["dana@acme.com"]);
        let f = facts(&empty, &empty, &written, &empty, &empty, &faded, &[]);
        assert_eq!(judge("dana@acme.com", &f), Judgement::Hold, "waiting as faded");

        let mut f = facts(&empty, &empty, &written, &empty, &empty, &faded, &[]);
        f.wrote_in_thread = true;
        assert_eq!(judge("dana@acme.com", &f), Judgement::Pass, "a reply where the person wrote");

        let f = facts(&empty, &empty, &written, &empty, &empty, &empty, &[]);
        assert_eq!(judge("dana@acme.com", &f), Judgement::Pass);

        let allow = vec![ScreenDecision {
            key: SenderKey::Address("dana@acme.com".into()),
            verdict: Verdict::Allow { category: None },
            at: at(1),
            spam: false,
        }];
        let f = facts(&empty, &empty, &written, &empty, &empty, &faded, &allow);
        assert_eq!(judge("dana@acme.com", &f), Judgement::Pass, "a decision still wins");

        let block = vec![ScreenDecision {
            key: SenderKey::Address("dana@acme.com".into()),
            verdict: Verdict::Block,
            at: at(1),
            spam: false,
        }];
        let f = facts(&empty, &empty, &written, &empty, &empty, &faded, &block);
        assert_eq!(judge("dana@acme.com", &f), Judgement::Trash);
    }
}
