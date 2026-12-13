//! What a model said about a name, kept so it is asked once.
//!
//! Two kinds of name are put to a model, each to learn whether it belongs to an
//! established, well-known body that nobody would hesitate over: the website a
//! page the assistant wants to open is on, and the domain a message came from
//! (to decide whether its pictures may load without asking). Each answer is a
//! [`Verdict`], kept in the [`VouchBook`], one sealed row per vault.
//!
//! A verdict is about a *name* only, a website or a registered domain, never a
//! message, an address or a page, so the same answer serves every message from
//! a company and nothing about any one of them has to be shown to a model.
//!
//! # How long a verdict lasts
//!
//! A model's "trusted" is kept for a year: a company that is established stays
//! so. A model's doubt is revisited sooner, because it is cheaper to ask again
//! than to go on withholding what was fine: a month for a sender, a week for a
//! page. A person's verdict is theirs and lasts until they change it, and no
//! model's answer replaces it.
//!
//! # What is never kept
//!
//! An error, a timeout or no model at all is not a verdict. Callers save one only
//! when a model answered.

use std::collections::BTreeMap;

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

/// What a name is being judged for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Purpose {
    /// A website the assistant opens a page on.
    Page,
    /// A registered domain a message was sent from.
    Sender,
}

impl Purpose {
    /// How long a model's "trusted" holds.
    const TRUSTED_FOR_DAYS: i64 = 365;

    /// How long a model's doubt holds before the model is asked again.
    pub fn doubted_for(self) -> SignedDuration {
        SignedDuration::from_hours(24 * if self == Purpose::Sender { 30 } else { 7 })
    }

    fn trusted_for() -> SignedDuration {
        SignedDuration::from_hours(24 * Self::TRUSTED_FOR_DAYS)
    }
}

/// Who gave a verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum VerdictBy {
    Model,
    Person,
}

/// One answer about one name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Verdict {
    pub trusted: bool,
    pub at: Timestamp,
    pub by: VerdictBy,
}

impl Verdict {
    /// Whether this verdict still holds at `now` for `purpose`.
    pub fn holds(&self, purpose: Purpose, now: Timestamp) -> bool {
        if self.by == VerdictBy::Person {
            return true;
        }
        let lasts = if self.trusted { Purpose::trusted_for() } else { purpose.doubted_for() };
        // A clock set back is not a reason to trust a verdict for longer.
        now.duration_since(self.at) < lasts && self.at <= now + SignedDuration::from_secs(60)
    }
}

/// The most verdicts kept for each purpose. Past it the oldest of a model's go.
pub const MOST_KEPT: usize = 2_000;

/// Every verdict, by purpose and name. Names are lower-case: a website's host
/// without `www.`, or a sender's registered domain.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct VouchBook {
    #[serde(default)]
    pub pages: BTreeMap<String, Verdict>,
    #[serde(default)]
    pub senders: BTreeMap<String, Verdict>,
}

impl VouchBook {
    fn map(&self, purpose: Purpose) -> &BTreeMap<String, Verdict> {
        match purpose {
            Purpose::Page => &self.pages,
            Purpose::Sender => &self.senders,
        }
    }

    fn map_mut(&mut self, purpose: Purpose) -> &mut BTreeMap<String, Verdict> {
        match purpose {
            Purpose::Page => &mut self.pages,
            Purpose::Sender => &mut self.senders,
        }
    }

    /// What is known about `name` at `now`: `Some(trusted)` while a verdict
    /// holds, `None` when nobody has judged it or the verdict has run out.
    pub fn known(&self, purpose: Purpose, name: &str, now: Timestamp) -> Option<bool> {
        let verdict = self.map(purpose).get(name)?;
        verdict.holds(purpose, now).then_some(verdict.trusted)
    }

    /// The verdict a person gave about `name`, if one stands.
    pub fn person_said(&self, purpose: Purpose, name: &str) -> Option<bool> {
        let verdict = self.map(purpose).get(name)?;
        (verdict.by == VerdictBy::Person).then_some(verdict.trusted)
    }

    /// Keep a model's answer about `name`. A person's verdict is never
    /// replaced by it; answers `false` then, and `true` when it was kept.
    pub fn record_model(
        &mut self,
        purpose: Purpose,
        name: &str,
        trusted: bool,
        now: Timestamp,
    ) -> bool {
        if self.person_said(purpose, name).is_some() {
            return false;
        }
        let map = self.map_mut(purpose);
        map.insert(name.to_string(), Verdict { trusted, at: now, by: VerdictBy::Model });
        trim(map);
        true
    }

    /// Keep what a person said about `name`, in place of anything before it.
    pub fn record_person(&mut self, purpose: Purpose, name: &str, trusted: bool, now: Timestamp) {
        self.map_mut(purpose)
            .insert(name.to_string(), Verdict { trusted, at: now, by: VerdictBy::Person });
        // A person's verdicts are never trimmed, but a model's may have to make room.
        trim(self.map_mut(purpose));
    }

    /// Forget what a person said about `name`, so a model may be asked again.
    /// Answers whether there was one.
    pub fn clear_person(&mut self, purpose: Purpose, name: &str) -> bool {
        let map = self.map_mut(purpose);
        if map.get(name).is_some_and(|v| v.by == VerdictBy::Person) {
            map.remove(name);
            return true;
        }
        false
    }

    /// The names a model or a person trusts at `now`, sorted. A name a person
    /// said no to is not among them.
    pub fn trusted(&self, purpose: Purpose, now: Timestamp) -> Vec<String> {
        self.map(purpose)
            .iter()
            .filter(|(_, v)| v.trusted && v.holds(purpose, now))
            .map(|(name, _)| name.clone())
            .collect()
    }
}

/// Drop the oldest of a model's verdicts until `map` fits. A person's stay, so
/// a map of nothing else may stay over.
fn trim(map: &mut BTreeMap<String, Verdict>) {
    while map.len() > MOST_KEPT {
        let oldest = map
            .iter()
            .filter(|(_, v)| v.by == VerdictBy::Model)
            .min_by_key(|(_, v)| v.at)
            .map(|(name, _)| name.clone());
        match oldest {
            Some(name) => map.remove(&name),
            None => return,
        };
    }
}

/// The registered domain of `address` when it is one a model may be asked
/// about: a real name, and not a mail provider anybody can have an address at.
pub fn sender_domain(address: &str) -> Option<String> {
    let (_, host) = address.trim().rsplit_once('@')?;
    let host = host.trim().trim_end_matches('>').trim_end_matches('.');
    if host.is_empty() || !host.contains('.') {
        return None;
    }
    let well_formed = host
        .split('.')
        .all(|l| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    // A number after the last dot is an address, not a name.
    let named =
        host.rsplit('.').next().is_some_and(|tld| tld.chars().any(|c| c.is_ascii_alphabetic()));
    if !well_formed || !named {
        return None;
    }
    let domain = crate::screentime::domain::registrable(host);
    if crate::meeting::brief::is_public_provider(&domain) || !domain.contains('.') {
        return None;
    }
    Some(domain)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn days(n: i64) -> SignedDuration {
        SignedDuration::from_hours(24 * n)
    }

    #[test]
    fn a_models_verdict_lasts_by_what_it_said_and_what_it_was_about() {
        let then = Timestamp::from_second(1_700_000_000).unwrap();
        let mut book = VouchBook::default();
        book.record_model(Purpose::Sender, "shop.example", true, then);
        book.record_model(Purpose::Sender, "odd.example", false, then);
        book.record_model(Purpose::Page, "odd.example", false, then);
        let at = |n| then + days(n);
        assert_eq!(book.known(Purpose::Sender, "shop.example", at(364)), Some(true));
        assert_eq!(book.known(Purpose::Sender, "shop.example", at(366)), None);
        assert_eq!(book.known(Purpose::Sender, "odd.example", at(29)), Some(false));
        assert_eq!(book.known(Purpose::Sender, "odd.example", at(31)), None);
        assert_eq!(book.known(Purpose::Page, "odd.example", at(6)), Some(false));
        assert_eq!(book.known(Purpose::Page, "odd.example", at(8)), None);
        assert_eq!(
            book.known(Purpose::Page, "shop.example", at(1)),
            None,
            "a page is not a sender"
        );
    }

    #[test]
    fn a_persons_verdict_lasts_and_no_model_replaces_it() {
        let then = Timestamp::from_second(1_700_000_000).unwrap();
        let mut book = VouchBook::default();
        book.record_person(Purpose::Sender, "shop.example", false, then);
        assert_eq!(book.known(Purpose::Sender, "shop.example", then + days(5_000)), Some(false));
        assert!(!book.record_model(Purpose::Sender, "shop.example", true, then + days(1)));
        assert_eq!(book.known(Purpose::Sender, "shop.example", then + days(2)), Some(false));
        assert!(book.trusted(Purpose::Sender, then).is_empty());
        assert!(book.clear_person(Purpose::Sender, "shop.example"));
        assert!(!book.clear_person(Purpose::Sender, "shop.example"));
        assert!(book.record_model(Purpose::Sender, "shop.example", true, then + days(3)));
        assert_eq!(book.trusted(Purpose::Sender, then + days(4)), ["shop.example"]);
    }

    #[test]
    fn the_oldest_of_a_models_verdicts_go_first_and_a_persons_never() {
        let then = Timestamp::from_second(1_700_000_000).unwrap();
        let mut book = VouchBook::default();
        book.record_person(Purpose::Sender, "mine.example", true, then);
        for i in 0..MOST_KEPT + 5 {
            let at = then + SignedDuration::from_secs(i as i64 + 1);
            book.record_model(Purpose::Sender, &format!("d{i:05}.example"), true, at);
        }
        assert_eq!(book.senders.len(), MOST_KEPT);
        assert!(book.senders.contains_key("mine.example"), "a person's stays though oldest");
        assert!(!book.senders.contains_key("d00000.example"), "the oldest model verdict went");
        assert!(book.senders.contains_key(&format!("d{:05}.example", MOST_KEPT + 4)));
    }

    #[test]
    fn a_book_written_by_an_older_build_still_reads() {
        let book: VouchBook = serde_json::from_str("{}").unwrap();
        assert_eq!(book, VouchBook::default());
    }

    #[test]
    fn only_a_real_organisations_domain_is_ever_put_to_a_model() {
        assert_eq!(sender_domain("orders@mail.shop.example").as_deref(), Some("shop.example"));
        assert_eq!(sender_domain("News@Updates.BBC.co.uk").as_deref(), Some("bbc.co.uk"));
        for free in [
            "a@gmail.com",
            "a@googlemail.com",
            "a@outlook.com",
            "a@hotmail.co.uk",
            "a@live.com",
            "a@msn.com",
            "a@yahoo.fr",
            "a@icloud.com",
            "a@me.com",
            "a@mac.com",
            "a@aol.com",
            "a@proton.me",
            "a@pm.me",
            "a@gmx.net",
            "a@web.de",
            "a@mail.ru",
            "a@yandex.ru",
            "a@qq.com",
            "a@163.com",
            "a@zoho.com",
            "a@fastmail.com",
            "a@hey.com",
            "a@tutanota.com",
        ] {
            assert_eq!(sender_domain(free), None, "{free}");
        }
        for odd in ["nobody", "a@localhost", "a@", "a@x y.example", "a@93.184.216.34"] {
            assert_eq!(sender_domain(odd), None, "{odd}");
        }
    }
}
