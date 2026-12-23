//! Which senders in an Inbox are probably spam, and what gives them away.
//!
//! Quick cleanup's "Select likely spam" ticks senders in one press, and the
//! next press bins them, so this errs towards leaving somebody out. It is a
//! handful of named signs with a weight each, not a model: every one is a
//! fact the row can say in words ("Unusual domain", "Never read"), so a
//! person can see why a sender was picked.
//!
//! Two things are decided before any sign is weighed. Somebody the person has
//! written to, keeps in Contacts, or allowed in the Screener is never picked,
//! whatever else is true of them ([`Familiar::knows`]). And nobody is picked
//! until their whole history has been read ([`super::cleanup::SenderHistory`]):
//! an Inbox alone cannot say "never read", because what was read is usually
//! what was archived.
//!
//! # An unusual domain
//!
//! [`COMMON_ENDINGS`] is what most mail people want comes from. A domain
//! ending in anything else is unusual, unless the person writes to people
//! there themselves: somebody with friends in Brazil should not have every
//! `.br` address held against them. One address is not enough for that, since
//! leaving a list can mean writing to it, so it takes two organisations.

use std::collections::{HashMap, HashSet};

use jiff::SignedDuration;
use serde::Serialize;

use super::cleanup::InboxSender;
use super::screener::{mailbox_key, organisation_with};

/// How long after somebody asked to be taken off a list its next message
/// counts as ignoring them. A list may have one already on its way.
pub const UNSUBSCRIBE_GRACE: SignedDuration = SignedDuration::from_hours(24 * 3);

/// The weight at which a sender is likely spam. No single sign reaches it but
/// writing on after being asked to stop.
const LIKELY: u32 = 4;

/// How many organisations under one ending the person must have written to
/// before that ending is ordinary to them.
const FAMILIAR_ORGANISATIONS: usize = 2;

/// Digits in the part before the `@` that make an address look generated.
const GENERATED_DIGITS: usize = 5;

/// The last label of the domains mail people want mostly comes from: the
/// general ones, the ones software companies use, and the countries whose own
/// domains are ordinary to do business with. The cheap endings bulk senders
/// buy by the hundred (`.top`, `.xyz`, `.click`, `.shop`) are left out on
/// purpose, and so are `.info` and `.biz`.
const COMMON_ENDINGS: &[&str] = &[
    // General.
    "com", "org", "net", "edu", "gov", "mil", "int", "coop", "museum",
    // Software and media.
    "ai", "app", "blog", "cloud", "co", "dev", "email", "fm", "gg", "health", "io", "ly", "me",
    "news", "page", "sh", "so", "studio", "tech", "to", "tv", "vc",
    // Countries, and the European Union's.
    "ae", "at", "au", "be", "ca", "ch", "cz", "de", "dk", "ee", "es", "eu", "fi", "fr", "gr", "hk",
    "ie", "il", "in", "is", "it", "jp", "kr", "lt", "lu", "lv", "mx", "nl", "no", "nz", "pl", "pt",
    "se", "sg", "si", "sk", "tw", "uk", "us", "za",
];

/// One thing about a sender that spam has in common.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SpamSign {
    /// They kept writing after the person asked to be taken off their list.
    IgnoredUnsubscribe,
    /// Mail from the same address is in Spam.
    InSpam,
    /// The receiving server said their newest message is not from who it says.
    NotVerified,
    /// Their display name is an address at somebody else's domain.
    BorrowedName,
    /// See the module docs.
    UnusualDomain,
    /// None of their mail, in any folder, was ever read.
    NeverRead,
    /// The address looks generated rather than chosen.
    GeneratedAddress,
}

impl SpamSign {
    fn weight(self) -> u32 {
        match self {
            SpamSign::IgnoredUnsubscribe => 4,
            SpamSign::InSpam
            | SpamSign::NotVerified
            | SpamSign::BorrowedName
            | SpamSign::UnusualDomain => 3,
            SpamSign::NeverRead | SpamSign::GeneratedAddress => 1,
        }
    }
}

/// Who and what the person already deals with, gathered by the service.
/// Addresses are [`mailbox_key`]s and organisations registrable domains.
#[derive(Debug, Clone, Default)]
pub struct Familiar {
    pub own_addresses: HashSet<String>,
    pub own_organisations: HashSet<String>,
    /// Addresses the person has sent mail to.
    pub written_addresses: HashSet<String>,
    /// The organisations those belong to.
    pub written_organisations: HashSet<String>,
    pub contacts: HashSet<String>,
    /// The organisations of the person's Contacts.
    pub contact_organisations: HashSet<String>,
    /// Endings ordinary to this person beyond [`COMMON_ENDINGS`].
    endings: HashSet<String>,
}

impl Familiar {
    /// From the person's own addresses, everyone they have written to, and
    /// their Contacts. An address that exists to leave a list is not somebody
    /// they write to.
    pub fn new<'a>(
        own: impl IntoIterator<Item = &'a str>,
        written: impl IntoIterator<Item = &'a str>,
        contacts: HashSet<String>,
        public_domains_added: &[String],
        public_domains_removed: &[String],
    ) -> Self {
        let organisation =
            |email: &str| organisation_with(email, public_domains_added, public_domains_removed);
        let contact_organisations = contacts.iter().filter_map(|c| organisation(c)).collect();
        let mut familiar = Self { contacts, contact_organisations, ..Self::default() };
        for email in own {
            familiar.own_addresses.insert(mailbox_key(email));
            familiar.own_organisations.extend(organisation(email));
            familiar.endings.extend(ending(email));
        }
        let mut by_ending: HashMap<String, HashSet<String>> = HashMap::new();
        for email in written {
            if leaves_a_list(email) {
                continue;
            }
            familiar.written_addresses.insert(mailbox_key(email));
            if let Some(org) = organisation(email) {
                if let Some(ending) = ending(email) {
                    by_ending.entry(ending).or_default().insert(org.clone());
                }
                familiar.written_organisations.insert(org);
            }
        }
        familiar.endings.extend(
            by_ending
                .into_iter()
                .filter(|(_, orgs)| orgs.len() >= FAMILIAR_ORGANISATIONS)
                .map(|(ending, _)| ending),
        );
        familiar
    }

    /// Whether the person has written to `email` or keeps them in Contacts.
    pub fn answered(&self, email: &str) -> bool {
        let key = mailbox_key(email);
        self.written_addresses.contains(&key) || self.contacts.contains(&key)
    }

    /// Whether the person has written to anybody at `domain`, or keeps
    /// somebody there in Contacts.
    pub fn knows_somebody_at(&self, domain: &str) -> bool {
        self.written_organisations.contains(domain) || self.contact_organisations.contains(domain)
    }

    /// Whether this is somebody never to call spam: [`Self::answered`], or a
    /// colleague of theirs or the person's own, unless the server said the
    /// message only claims to be.
    pub fn knows(&self, email: &str, domain: Option<&str>, authenticated: Option<bool>) -> bool {
        self.answered(email)
            || self.own_addresses.contains(&mailbox_key(email))
            || (authenticated != Some(false)
                && domain.is_some_and(|org| {
                    self.own_organisations.contains(org) || self.written_organisations.contains(org)
                }))
    }

    /// Whether `email` is at a domain the person would not expect mail from.
    /// Something with no domain to read is.
    pub fn unusual_domain(&self, email: &str) -> bool {
        ending(email).is_none_or(|ending| {
            !COMMON_ENDINGS.contains(&ending.as_str()) && !self.endings.contains(&ending)
        })
    }
}

/// The last label of an address's domain, lower-cased, or `None` for an
/// address with no name after the `@` (nothing at all, or an IP address).
fn ending(email: &str) -> Option<String> {
    let (_, host) = email.trim().rsplit_once('@')?;
    let (_, last) = host.trim_end_matches('.').rsplit_once('.')?;
    let named = last.chars().any(|c| c.is_ascii_alphabetic());
    named.then(|| last.to_ascii_lowercase())
}

/// Whether `email` is an address written to only to be taken off a list.
pub fn leaves_a_list(email: &str) -> bool {
    let email = email.to_ascii_lowercase();
    ["unsub", "optout", "opt-out", "leave-", "remove@"].iter().any(|word| email.contains(word))
}

/// Whether a display name is an address at a domain that is not the sender's:
/// `"billing@yourbank.com" <x@promo.top>`.
fn borrows_a_name(name: &str, email: &str) -> bool {
    let shown = name.split_whitespace().find(|word| word.contains('@'));
    let Some(shown) = shown else { return false };
    let shown = shown.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    let registrable = |address: &str| {
        address.rsplit_once('@').map(|(_, host)| crate::screentime::domain::registrable(host))
    };
    match (registrable(shown), registrable(email)) {
        (Some(shown), Some(real)) => shown.contains('.') && shown != real,
        _ => false,
    }
}

/// Whether the part before the `@` looks generated: a long run of digits in
/// it, as a throwaway address has. A `+tag` is the sender's own bookkeeping.
fn looks_generated(email: &str) -> bool {
    let local = email.split(['@', '+']).next().unwrap_or(email);
    local.chars().filter(char::is_ascii_digit).count() >= GENERATED_DIGITS
}

/// What gives `sender` away, heaviest first. Empty for somebody the person
/// knows, at `organisation` or by name, or has `allowed`. The ones a row says
/// are read from [`InboxSender`]'s own fields, which must be filled in first.
pub fn spam_signs(
    sender: &InboxSender,
    familiar: &Familiar,
    organisation: Option<&str>,
    allowed: bool,
) -> Vec<SpamSign> {
    let known = familiar.knows(&sender.email, organisation, sender.authenticated);
    if known || allowed || sender.answered {
        return Vec::new();
    }
    let history = sender.history.as_ref();
    [
        (sender.ignored_unsubscribe, SpamSign::IgnoredUnsubscribe),
        (history.is_some_and(|h| h.in_spam), SpamSign::InSpam),
        (sender.authenticated == Some(false), SpamSign::NotVerified),
        (borrows_a_name(&sender.name, &sender.email), SpamSign::BorrowedName),
        (sender.unusual_domain, SpamSign::UnusualDomain),
        (history.is_some_and(|h| h.read == 0), SpamSign::NeverRead),
        (looks_generated(&sender.email), SpamSign::GeneratedAddress),
    ]
    .into_iter()
    .filter_map(|(holds, sign)| holds.then_some(sign))
    .collect()
}

/// Whether `signs` add up to somebody worth ticking unasked.
pub fn likely_spam(signs: &[SpamSign]) -> bool {
    signs.iter().map(|sign| sign.weight()).sum::<u32>() >= LIKELY
}

#[cfg(test)]
mod tests {
    use super::*;

    fn familiar(own: &[&str], written: &[&str]) -> Familiar {
        Familiar::new(
            own.iter().copied(),
            written.iter().copied(),
            HashSet::from(["contact@friends.top".to_string()]),
            &[],
            &[],
        )
    }

    #[test]
    fn an_ending_is_unusual_until_the_person_writes_to_two_places_there() {
        let nobody = familiar(&["me@example.com"], &[]);
        for ordinary in ["a@shop.com", "a@openai.ai", "a@news.bbc.co.uk", "a@x.ORG", "a@x.io."] {
            assert!(!nobody.unusual_domain(ordinary), "{ordinary}");
        }
        for unusual in ["a@deals.top", "a@x.xyz", "a@win.click", "a@x.info", "a@10.0.0.1", "junk"] {
            assert!(nobody.unusual_domain(unusual), "{unusual}");
        }

        let once = familiar(&["me@example.com"], &["ana@padaria.br"]);
        assert!(once.unusual_domain("x@outra.br"), "one place is not enough");
        let twice = familiar(&["me@example.com"], &["ana@padaria.br", "rui@banco.br"]);
        assert!(!twice.unusual_domain("x@outra.br"));
        assert!(twice.unusual_domain("x@outra.top"));

        let same = familiar(&["me@example.com"], &["ana@padaria.br", "rui@padaria.br"]);
        assert!(same.unusual_domain("x@outra.br"), "two people at one place are one place");
        let mine = familiar(&["me@casa.top"], &[]);
        assert!(!mine.unusual_domain("x@outra.top"), "the person's own ending");
    }

    #[test]
    fn leaving_a_list_is_not_writing_to_somebody() {
        let left = familiar(
            &["me@example.com"],
            &["unsubscribe@a.top", "leave-123@b.top", "list-unsub@c.top"],
        );
        assert!(left.unusual_domain("x@d.top"));
        assert!(!left.knows("news@a.top", Some("a.top"), None));
    }

    #[test]
    fn a_colleague_is_known_unless_the_message_only_claims_to_be_one() {
        let familiar = familiar(&["me@example.com"], &["ana@acme.com"]);
        assert!(familiar.knows("Ana+x@acme.com", Some("acme.com"), Some(false)), "written to");
        assert!(familiar.knows("rui@acme.com", Some("acme.com"), None));
        assert!(!familiar.knows("rui@acme.com", Some("acme.com"), Some(false)));
        assert!(familiar.knows("contact@friends.top", Some("friends.top"), None), "in Contacts");
        assert!(!familiar.knows("rui@gmail.com", None, Some(true)), "a public domain is nobody's");
    }

    #[test]
    fn a_name_that_is_somebody_elses_address_is_borrowed() {
        assert!(borrows_a_name("billing@yourbank.com", "x@promo.top"));
        assert!(borrows_a_name("Support <help@paypal.com>", "x@promo.top"));
        assert!(!borrows_a_name("news@mail.shop.com", "news@shop.com"), "the same organisation");
        assert!(!borrows_a_name("Ana @ Acme", "ana@acme.com"), "an @ with no domain");
        assert!(!borrows_a_name("Ana Lima", "ana@acme.com"));
    }

    #[test]
    fn one_ordinary_sign_is_not_enough_but_ignoring_a_request_is() {
        use SpamSign::*;
        assert!(likely_spam(&[IgnoredUnsubscribe]));
        assert!(likely_spam(&[UnusualDomain, NeverRead]));
        assert!(likely_spam(&[NotVerified, NeverRead]));
        for alone in [InSpam, NotVerified, BorrowedName, UnusualDomain, NeverRead] {
            assert!(!likely_spam(&[alone]), "{alone:?}");
        }
        assert!(!likely_spam(&[NeverRead, GeneratedAddress]), "a shop nobody reads is not spam");
        assert!(!likely_spam(&[]));
    }
}
