//! The people already on a phone, taken onto the Contacts shelf.
//!
//! A phone sends its address book; this is what becomes of it. There is no
//! second list of people: a contact is an ordinary card, marked
//! [`PHONE_SOURCE`], that can be edited, given a circle or deleted. What is
//! kept besides is the [`PhoneBook`]: which card each of the phone's contacts
//! went to, and what the phone last said about it, so that the next time can
//! tell what the phone changed from what the person did.
//!
//! All of it is here, with no vault in it, so that it is under test offline.
//! [`crate::vault::Vault`]'s `phonebook` half reads and writes the records.
//!
//! See `docs/plans/phone-contacts.md` for the design.
//!
//! # It adds and fills in; it never takes away or writes over
//!
//! A field still as the phone last sent it takes the phone's new value. One
//! the person changed or cleared is theirs and stays. One the phone no longer
//! has stays too: a number removed from the phone may still be the only one
//! written down.
//!
//! # When is a new contact somebody already on the shelf?
//!
//! Only when it is sure, because two people merged into one card is far harder
//! to notice and undo than one person on two cards. In order:
//!
//! 1. An email or a telephone number that one card holds. A card another of
//!    the phone's contacts already went to takes a second only when the names
//!    share a word, so that two people on a home's one number stay two.
//! 2. A card the phone made that says exactly this, which is one that came
//!    back from Recently deleted.
//! 3. A contact whose card was deleted, under a new id. It stays deleted.
//! 4. The same whole name, when exactly one card has it, unless both have an
//!    email or a number and none of them is the same.
//!
//! # Telephone numbers
//!
//! Only the digits count. Two numbers of nine digits or more are one when
//! their last nine are, which sees past a country code or a leading zero.
//! A shorter one must match digit for digit, since seven digits are a number in
//! every area there is; and one of fewer than six is an extension or a
//! service's, which any two people may have, and says nothing.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::id::{ItemId, KindId};
use crate::keepintouch::{
    FACT_ADDRESS, FACT_ALIASES, FACT_BIRTHDAY, FACT_COMPANY, FACT_EMAIL, FACT_KEY_DATES,
    FACT_PHONE, FACT_URL, fold, list_fact,
};
use crate::library::{Item, ItemStatus};

/// [`Item::source`] for a card made from a contact on a phone.
pub const PHONE_SOURCE: &str = "phone";

/// The longest any one text of a contact is kept, in characters.
const MAX_TEXT: usize = 500;

/// The most values one list of a contact is kept with.
const MAX_VALUES: usize = 20;

/// How many digits two telephone numbers are compared on, and the fewest a
/// number needs for a part of it to be enough.
const PHONE_DIGITS: usize = 9;

/// The fewest digits that are somebody's own number.
const MIN_PHONE_DIGITS: usize = 6;

/// The fewest digits in a number written without its area code, where two are
/// written side by side.
const MIN_LOCAL_DIGITS: usize = 7;

/// What the id of somebody deleted begins with in the book, once the phone has
/// given theirs to another contact.
const GONE_ID: &str = "gone:";

/// One contact as the phone has it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct PhoneContact {
    /// What the phone calls it. It can change, when a phone is restored.
    pub id: String,
    /// The whole name, as the phone shows it.
    pub name: String,
    pub nicknames: Vec<String>,
    pub emails: Vec<String>,
    pub phones: Vec<String>,
    pub company: String,
    /// One address, its lines separated by `\n`.
    pub address: String,
    pub url: String,
    /// `1984-03-09`, or `03-09` with no year.
    pub birthday: Option<String>,
    pub dates: Vec<PhoneDate>,
}

/// A date a contact has besides the birthday, such as an anniversary.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct PhoneDate {
    pub label: String,
    /// The same two forms as a birthday.
    pub date: String,
}

/// What became of the contacts a phone sent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct PhoneContactsReport {
    pub added: u32,
    pub updated: u32,
    pub unchanged: u32,
    /// Deleted in Jatayu before, or with no name to go on a card.
    pub skipped: u32,
    /// [`PhoneBook::cleared`]. When it is not what a phone was last told,
    /// another has taken cards away, and this one's go again.
    pub cleared: u32,
}

/// The one record of which of the phone's contacts went where.
///
/// In the vault and not on the phone, so that a phone paired again, or a second
/// phone with the same address book, adds nobody twice.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", default)]
pub struct PhoneBook {
    /// By the phone's contact id.
    pub contacts: BTreeMap<String, Remembered>,
    /// How many times the cards nobody touched were taken away. There is one
    /// book for every phone, so a phone still sending its contacts has to hear
    /// that its people went with another's.
    pub cleared: u32,
}

/// One of the phone's contacts, as last sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Remembered {
    /// Its card, which may since have been deleted.
    pub item: ItemId,
    pub name: String,
    /// The value last sent for each of the card's fields it has one for.
    #[serde(default)]
    pub facts: BTreeMap<String, String>,
}

/// A contact as it goes on a card.
struct Card {
    name: String,
    facts: BTreeMap<String, String>,
}

/// One line, its spaces single, no longer than is kept.
fn one_line(text: &str) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    joined.chars().take(MAX_TEXT).collect::<String>().trim_end().to_string()
}

/// The values that say something, each once however it is capitalized.
fn distinct(values: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    values
        .into_iter()
        .filter(|v| !v.is_empty() && seen.insert(v.to_lowercase()))
        .take(MAX_VALUES)
        .collect()
}

/// A date as a card writes it: whole, or `MM-DD` with no year.
fn day(text: &str) -> Option<String> {
    let text = text.trim();
    if let Ok(date) = text.parse::<Date>() {
        return Some(date.to_string());
    }
    // A leap year, so that a 29 February is a day.
    (text.len() == 5 && format!("2000-{text}").parse::<Date>().is_ok()).then(|| text.to_string())
}

/// The title and fields a contact would have. None for one with no name, or no
/// id to know it by again.
fn card_of(contact: &PhoneContact) -> Option<Card> {
    let name = one_line(&contact.name);
    if name.is_empty() || contact.id.trim().is_empty() {
        return None;
    }
    // A card's one line holds several, so a value cannot hold the separator.
    let several = |values: &[String]| {
        distinct(values.iter().map(|v| one_line(&v.replace([',', ';'], " ")))).join(", ")
    };
    let nicknames = distinct(
        contact
            .nicknames
            .iter()
            .map(|n| one_line(n))
            .filter(|n| n.to_lowercase() != name.to_lowercase()),
    );
    let address: String = contact
        .address
        .lines()
        .map(one_line)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
        .chars()
        .take(MAX_TEXT)
        .collect();

    let mut birthday = String::new();
    let mut key_dates = Vec::new();
    match contact.birthday.as_deref().and_then(day) {
        Some(born) if born.len() > 5 => birthday = born,
        Some(born) => key_dates.push(format!("Birthday: {born}")),
        None => {}
    }
    for date in &contact.dates {
        let Some(on) = day(&date.date) else { continue };
        let label = one_line(&date.label.replace(':', " "));
        let label = if label.is_empty() { "Date".to_string() } else { label };
        key_dates.push(format!("{label}: {on}"));
    }

    let facts = [
        (FACT_EMAIL, several(&contact.emails)),
        (FACT_PHONE, several(&contact.phones)),
        (FACT_ALIASES, nicknames.join("\n")),
        (FACT_COMPANY, one_line(&contact.company)),
        (FACT_ADDRESS, address.trim_end().to_string()),
        (FACT_URL, one_line(&contact.url)),
        (FACT_BIRTHDAY, birthday),
        (FACT_KEY_DATES, distinct(key_dates).join("\n")),
    ]
    .into_iter()
    .filter(|(_, value)| !value.is_empty())
    .map(|(key, value)| (key.to_string(), value))
    .collect();
    Some(Card { name, facts })
}

/// What a telephone number is compared by. None when it has too few digits to
/// be one person's.
fn phone_key(number: &str) -> Option<String> {
    let digits: String = number.chars().filter(char::is_ascii_digit).collect();
    let from = digits.len().saturating_sub(PHONE_DIGITS);
    (digits.len() >= MIN_PHONE_DIGITS).then(|| digits[from..].to_string())
}

/// The numbers in a card's one line. A `/` after a whole number parts it from
/// the next; one after an area code ("0711/123456", "+49 4101/555555") is part
/// of the number, or that code would be a number half a town has.
fn phone_keys(line: &str) -> Vec<String> {
    let digits = |part: &str| part.chars().filter(char::is_ascii_digit).count();
    // A code is written in front of a number with its 0 or its country, and
    // then only one long enough to have a number after it is whole.
    let coded = |part: &str| part.trim_start().starts_with(['+', '0', '(']);
    let mut keys = Vec::new();
    for part in line.split([',', ';', '\n']) {
        let mut number = String::new();
        for next in part.split('/') {
            let whole = if coded(&number) { PHONE_DIGITS } else { MIN_LOCAL_DIGITS };
            let another = coded(next) && digits(&number) >= MIN_PHONE_DIGITS;
            if digits(&number) >= whole || another {
                keys.extend(phone_key(&number));
                number.clear();
            }
            number.push_str(next);
        }
        keys.extend(phone_key(&number));
    }
    keys
}

/// The emails and telephone numbers among some fields, as they are compared.
#[derive(Default)]
struct Details {
    emails: BTreeSet<String>,
    phones: BTreeSet<String>,
}

impl Details {
    fn of(facts: &BTreeMap<String, String>) -> Self {
        let field = |key: &str| facts.get(key).map_or("", String::as_str);
        Self {
            emails: field(FACT_EMAIL)
                .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
                .filter(|a| !a.is_empty())
                .map(str::to_lowercase)
                .collect(),
            phones: phone_keys(field(FACT_PHONE)).into_iter().collect(),
        }
    }

    fn is_empty(&self) -> bool {
        self.emails.is_empty() && self.phones.is_empty()
    }

    fn shares(&self, other: &Self) -> bool {
        !self.emails.is_disjoint(&other.emails) || !self.phones.is_disjoint(&other.phones)
    }
}

/// A card's title and other names, folded.
fn names_of(item: &Item) -> Vec<String> {
    let mut names = vec![fold(&item.title)];
    names.extend(list_fact(item, FACT_ALIASES).into_iter().map(fold));
    names
}

fn share_a_word(item: &Item, name: &str) -> bool {
    let name = fold(name);
    let words: HashSet<&str> = name.split(' ').filter(|w| !w.is_empty()).collect();
    names_of(item).iter().any(|n| n.split(' ').any(|w| words.contains(w)))
}

/// The fields of a card that say something.
fn said(facts: &BTreeMap<String, String>) -> impl Iterator<Item = (&str, &str)> {
    facts.iter().map(|(k, v)| (k.as_str(), v.trim())).filter(|(_, v)| !v.is_empty())
}

/// The shelf and the book, looked up by what a contact can be known by. Read
/// once: an address book is thousands of people.
struct Shelf {
    cards: Vec<Item>,
    changed: BTreeSet<usize>,
    by_id: HashMap<ItemId, usize>,
    by_name: HashMap<String, BTreeSet<usize>>,
    by_email: HashMap<String, BTreeSet<usize>>,
    by_phone: HashMap<String, BTreeSet<usize>>,
    /// The cards a contact of the phone's already went to.
    claimed: HashSet<ItemId>,
    /// The contact ids in the book, by folded name.
    remembered: HashMap<String, Vec<String>>,
}

impl Shelf {
    fn new(cards: Vec<Item>, book: &PhoneBook) -> Self {
        let mut shelf = Self {
            cards: Vec::new(),
            changed: BTreeSet::new(),
            by_id: HashMap::new(),
            by_name: HashMap::new(),
            by_email: HashMap::new(),
            by_phone: HashMap::new(),
            claimed: HashSet::new(),
            remembered: HashMap::new(),
        };
        for card in cards {
            shelf.add(card);
        }
        for (id, last) in &book.contacts {
            shelf.remember(id, last);
        }
        shelf
    }

    fn add(&mut self, card: Item) -> usize {
        let at = self.cards.len();
        self.by_id.insert(card.id, at);
        self.cards.push(card);
        self.index(at);
        at
    }

    /// Enter a card under everything it now says. What it said before is left
    /// in: every lookup checks the card itself.
    fn index(&mut self, at: usize) {
        let card = &self.cards[at];
        for name in names_of(card) {
            self.by_name.entry(name).or_default().insert(at);
        }
        let details = Details::of(&card.facts);
        for email in details.emails {
            self.by_email.entry(email).or_default().insert(at);
        }
        for phone in details.phones {
            self.by_phone.entry(phone).or_default().insert(at);
        }
    }

    fn remember(&mut self, id: &str, last: &Remembered) {
        self.claimed.insert(last.item);
        self.remembered.entry(fold(&last.name)).or_default().push(id.to_string());
    }

    /// The cards with this whole name, or this among their other names.
    fn named(&self, name: &str) -> Vec<usize> {
        let name = fold(name);
        let found = self.by_name.get(&name).into_iter().flatten().copied();
        found.filter(|&at| names_of(&self.cards[at]).contains(&name)).collect()
    }

    /// The one card holding an email or a number of this contact's.
    fn by_details(&self, contact: &Card, details: &Details) -> Option<usize> {
        let emails = details.emails.iter().filter_map(|e| self.by_email.get(e));
        let phones = details.phones.iter().filter_map(|p| self.by_phone.get(p));
        let holding: BTreeSet<usize> = emails.chain(phones).flatten().copied().collect();
        let fit: Vec<usize> = holding
            .into_iter()
            .filter(|&at| {
                let card = &self.cards[at];
                Details::of(&card.facts).shares(details)
                    && (!self.claimed.contains(&card.id) || share_a_word(card, &contact.name))
            })
            .collect();
        if let [one] = fit.as_slice() {
            return Some(*one);
        }
        let named = self.named(&contact.name);
        match fit.into_iter().filter(|at| named.contains(at)).collect::<Vec<_>>().as_slice() {
            [one] => Some(*one),
            _ => None,
        }
    }

    /// A card the phone made that says just what this contact does.
    fn saying_the_same(&self, contact: &Card) -> Option<usize> {
        self.named(&contact.name).into_iter().find(|&at| {
            let card = &self.cards[at];
            card.source == PHONE_SOURCE
                && card.title == contact.name
                && said(&card.facts).eq(said(&contact.facts))
        })
    }

    /// Somebody this contact surely is whose card has been deleted.
    fn deleted<'a>(
        &self,
        book: &'a PhoneBook,
        contact: &Card,
        details: &Details,
    ) -> Option<&'a Remembered> {
        let ids = self.remembered.get(&fold(&contact.name))?;
        ids.iter().filter_map(|id| book.contacts.get(id)).find(|last| {
            let theirs = Details::of(&last.facts);
            !self.by_id.contains_key(&last.item)
                && (theirs.shares(details) || (theirs.is_empty() && details.is_empty()))
        })
    }

    /// The one card with this name, unless what each can be reached on says
    /// they are two people.
    fn by_whole_name(&self, contact: &Card, details: &Details) -> Option<usize> {
        let [one] = self.named(&contact.name)[..] else { return None };
        let theirs = Details::of(&self.cards[one].facts);
        (theirs.is_empty() || details.is_empty() || theirs.shares(details)).then_some(one)
    }
}

/// Whether an id has come to be another person's: not a word of the name the
/// phone last sent under it is there any more, and they are reached some other
/// way. Android numbers its own contacts, and starts again when its contacts
/// are cleared and read back in. Somebody it cannot tell by is only renamed.
fn somebody_else(last: &Remembered, now: &Card) -> bool {
    let (was, is) = (Details::of(&last.facts), Details::of(&now.facts));
    let name = fold(&last.name);
    let words: HashSet<&str> = name.split(' ').collect();
    !was.is_empty()
        && !is.is_empty()
        && !was.shares(&is)
        && !fold(&now.name).split(' ').any(|word| words.contains(word))
}

/// Bring a card up to what the phone says now, leaving whatever the person has
/// made of it. Whether the card changed.
fn follow(card: &mut Item, last: &mut Remembered, contact: Card) -> bool {
    let mut changed = false;
    if card.title == last.name && card.title != contact.name {
        card.title.clone_from(&contact.name);
        changed = true;
    }
    last.name = contact.name;
    // Only what the phone has: a field it no longer sends keeps both the
    // card's value and the memory of it, so a later one can take its place.
    for (key, now) in contact.facts {
        let held = card.facts.get(&key).map_or("", |v| v.trim());
        let sent = last.facts.get(&key).map_or("", String::as_str);
        if held == sent && held != now {
            card.facts.insert(key.clone(), now.clone());
            changed = true;
        }
        last.facts.insert(key, now);
    }
    changed
}

/// Fill the empty fields of a card from a contact. Whether any was.
fn fill(card: &mut Item, contact: &Card) -> bool {
    let mut changed = false;
    for (key, value) in &contact.facts {
        if card.facts.get(key).is_none_or(|v| v.trim().is_empty()) {
            card.facts.insert(key.clone(), value.clone());
            changed = true;
        }
    }
    changed
}

/// Take in what a phone sent: `cards` is everybody on the Contacts shelf,
/// `shelf`. Returns the cards to save, new and changed, and brings `book` up to
/// date.
pub fn take_in(
    book: &mut PhoneBook,
    shelf: KindId,
    cards: Vec<Item>,
    contacts: &[PhoneContact],
    now: Timestamp,
) -> (Vec<Item>, PhoneContactsReport) {
    let mut known = Shelf::new(cards, book);
    let mut report = PhoneContactsReport::default();
    for contact in contacts {
        let Some(card) = card_of(contact) else {
            report.skipped += 1;
            continue;
        };
        let id = contact.id.trim();
        if book.contacts.get(id).is_some_and(|last| somebody_else(last, &card)) {
            let last = book.contacts.remove(id).expect("just found");
            // Somebody whose card was deleted is remembered under an id no
            // phone gives, or they would be new again under their next one.
            if !known.by_id.contains_key(&last.item) {
                let kept = format!("{GONE_ID}{}", last.item);
                known.remember(&kept, &last);
                book.contacts.insert(kept, last);
            }
        }
        if let Some(last) = book.contacts.get_mut(id) {
            let Some(&at) = known.by_id.get(&last.item) else {
                report.skipped += 1;
                continue;
            };
            if follow(&mut known.cards[at], last, card) {
                known.cards[at].updated_at = now;
                known.changed.insert(at);
                known.index(at);
                report.updated += 1;
            } else {
                report.unchanged += 1;
            }
            continue;
        }

        let details = Details::of(&card.facts);
        let mut found = known.by_details(&card, &details).or_else(|| known.saying_the_same(&card));
        if found.is_none() {
            if let Some(gone) = known.deleted(book, &card, &details).cloned() {
                // Under its new id too, so the next change of id finds it.
                known.remember(id, &gone);
                book.contacts.insert(id.to_string(), gone);
                report.skipped += 1;
                continue;
            }
            found = known.by_whole_name(&card, &details);
        }
        let at = match found {
            Some(at) => {
                if fill(&mut known.cards[at], &card) {
                    known.cards[at].updated_at = now;
                    known.changed.insert(at);
                    known.index(at);
                    report.updated += 1;
                } else {
                    report.unchanged += 1;
                }
                at
            }
            None => {
                let mut item = Item::new(shelf, card.name.clone());
                item.status = ItemStatus::Active;
                item.source = PHONE_SOURCE.to_string();
                item.facts.clone_from(&card.facts);
                item.created_at = now;
                item.updated_at = now;
                let at = known.add(item);
                known.changed.insert(at);
                report.added += 1;
                at
            }
        };
        let last = Remembered { item: known.cards[at].id, name: card.name, facts: card.facts };
        known.remember(id, &last);
        book.contacts.insert(id.to_string(), last);
    }
    let changed = known.changed;
    let save = known
        .cards
        .into_iter()
        .enumerate()
        .filter_map(|(at, card)| changed.contains(&at).then_some(card))
        .collect();
    (save, report)
}

/// Whether a card is one the phone made that nobody has done anything to: what
/// may be taken away again when contacts are turned off. `sent` is every
/// contact that went to it. Its log is the caller's to check.
pub fn untouched(card: &Item, sent: &[&Remembered]) -> bool {
    card.source == PHONE_SOURCE
        && card.status == ItemStatus::Active
        && !card.favourite
        && card.notes.trim().is_empty()
        && card.summary.trim().is_empty()
        && card.subtitle.trim().is_empty()
        && card.creator.trim().is_empty()
        && card.year.is_none()
        && card.rating.is_none()
        && card.tags.is_empty()
        && card.links.is_empty()
        && card.files.is_empty()
        && card.cover.is_none()
        && card.cover_url.is_empty()
        && card.purpose.is_none()
        && card.progress.is_none()
        && card.started_on.is_none()
        && card.finished_on.is_none()
        && sent.iter().any(|s| s.name == card.title)
        // Nothing of the person's, and nothing of the phone's cleared.
        && said(&card.facts).all(|(key, value)| {
            sent.iter().any(|s| s.facts.get(key).is_some_and(|v| v == value))
        })
        && sent.iter().flat_map(|s| s.facts.keys()).all(|key| {
            card.facts.get(key).is_some_and(|v| !v.trim().is_empty())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contact(id: &str, name: &str) -> PhoneContact {
        PhoneContact { id: id.into(), name: name.into(), ..Default::default() }
    }

    fn reached(mut contact: PhoneContact, email: &str, phone: &str) -> PhoneContact {
        contact.emails = vec![email.into()];
        contact.phones = vec![phone.into()];
        contact
    }

    fn take(
        book: &mut PhoneBook,
        cards: &mut Vec<Item>,
        contacts: &[PhoneContact],
    ) -> PhoneContactsReport {
        let (save, report) =
            take_in(book, KindId::new(), cards.clone(), contacts, Timestamp::now());
        for item in save {
            match cards.iter_mut().find(|c| c.id == item.id) {
                Some(card) => *card = item,
                None => cards.push(item),
            }
        }
        report
    }

    #[test]
    fn a_contact_becomes_the_fields_of_a_card() {
        let from = PhoneContact {
            nicknames: vec!["Raf".into(), "raf".into(), "Rafa Kumar".into()],
            emails: vec!["r@example.com".into(), "R@Example.com".into(), " ".into()],
            phones: vec!["+1 415 555 0100".into(), "555,0101".into()],
            address: " 1 Main St \n\n Springfield ".into(),
            birthday: Some("03-09".into()),
            dates: vec![
                PhoneDate { label: "Anniversary".into(), date: "2015-06-21".into() },
                PhoneDate { label: "Nonsense".into(), date: "13-40".into() },
            ],
            ..contact("1", "  Rafa   Kumar ")
        };
        let card = card_of(&from).unwrap();
        assert_eq!(card.name, "Rafa Kumar");
        assert_eq!(card.facts[FACT_EMAIL], "r@example.com");
        assert_eq!(card.facts[FACT_PHONE], "+1 415 555 0100, 555 0101");
        assert_eq!(card.facts[FACT_ALIASES], "Raf");
        assert_eq!(card.facts[FACT_ADDRESS], "1 Main St\nSpringfield");
        assert_eq!(card.facts[FACT_KEY_DATES], "Birthday: 03-09\nAnniversary: 2015-06-21");
        assert!(!card.facts.contains_key(FACT_BIRTHDAY), "a birthday needs its year");
        assert!(card_of(&contact("2", " ")).is_none());
    }

    #[test]
    fn a_long_number_is_known_by_its_last_nine_digits_and_a_short_one_by_all() {
        assert_eq!(phone_key("+44 7911 123456"), phone_key("07911 123456"));
        assert_eq!(phone_key("+351 912 345 678"), phone_key("912345678"));
        assert_ne!(phone_key("+1 415 555 0100"), phone_key("555 0100"));
        assert_eq!(phone_key("555-0100"), phone_key("5550100"));
        assert_eq!(phone_key("ask Sam"), None);
        assert_eq!(phone_key("ext. 4021"), None, "anybody's extension");
    }

    #[test]
    fn a_slash_parts_two_numbers_and_not_an_area_code_from_its_number() {
        let keys = phone_keys;
        assert_eq!(keys("0711/123456"), ["711123456"]);
        assert_eq!(keys("+1 415 555 0100 / 415 555 0101"), ["155550100", "155550101"]);
        assert_eq!(keys("0711/123456, 030 1234567"), ["711123456", "301234567"]);
        assert_eq!(keys("555 0100/555 0101"), ["5550100", "5550101"]);
        assert_eq!(keys("(415) 555 0100 / 555 0101"), ["155550100", "5550101"]);
        assert_eq!(keys("0711/123456/030/1234567"), ["711123456", "301234567"]);
        assert_eq!(keys("01 234567 / 01 234568"), ["01234567", "01234568"]);
        assert_eq!(keys("415 555 0100/22"), ["155550100"]);
        assert_eq!(keys("(415) 555 0100/(415) 555 0101"), ["155550100", "155550101"]);
        // With its country in front, an area code has a number's worth of
        // digits.
        for whole in ["+49 4101/555555", "04101/555555", "(04101) 555555", "+49 4101 555555"] {
            assert_eq!(keys(whole), ["101555555"], "{whole}");
        }
        assert_eq!(keys("+358 40123/4567890"), ["234567890"]);

        let (mut book, mut cards) = (PhoneBook::default(), Vec::new());
        let both = [
            reached(contact("1", "Anna Schmidt"), "a@example.com", "0711/123456"),
            reached(contact("2", "Anna Muller"), "b@example.com", "0711/987654"),
        ];
        assert_eq!(take(&mut book, &mut cards, &both).added, 2);
    }

    #[test]
    fn an_id_that_is_another_person_now_does_not_take_over_a_card() {
        let (mut book, mut cards) = (PhoneBook::default(), Vec::new());
        let ann = reached(contact("p:0r1", "Ann Lee"), "ann@example.com", "+1 415 555 0100");
        let ben = reached(contact("p:0r2", "Ben Roe"), "ben@example.com", "+1 415 555 0199");
        take(&mut book, &mut cards, &[ann.clone(), ben.clone()]);
        let card = |cards: &[Item], name: &str| cards.iter().find(|c| c.title == name).unwrap().id;
        let (anns, bens) = (card(&cards, "Ann Lee"), card(&cards, "Ben Roe"));

        // The phone's contacts cleared, and read back in the other order.
        let swapped = [
            PhoneContact { id: "p:0r2".into(), ..ann.clone() },
            PhoneContact { id: "p:0r1".into(), ..ben },
        ];
        let report = take(&mut book, &mut cards, &swapped);
        assert_eq!((report.added, report.updated, cards.len()), (0, 0, 2));
        assert_eq!((card(&cards, "Ann Lee"), card(&cards, "Ben Roe")), (anns, bens));
        assert_eq!(book.contacts["p:0r2"].item, anns);

        // A new name for somebody reached the same way is still them.
        let renamed = PhoneContact { id: "p:0r2".into(), name: "Dr Bell".into(), ..ann };
        assert_eq!(take(&mut book, &mut cards, &[renamed]).updated, 1);
        assert_eq!(card(&cards, "Dr Bell"), anns);
    }

    #[test]
    fn somebody_deleted_stays_deleted_when_their_id_goes_to_another() {
        let (mut book, mut cards) = (PhoneBook::default(), Vec::new());
        let ann = reached(contact("p:0r1", "Ann Lee"), "ann@example.com", "+1 415 555 0100");
        let ben = reached(contact("p:0r2", "Ben Roe"), "ben@example.com", "+1 415 555 0199");
        take(&mut book, &mut cards, &[ann.clone(), ben.clone()]);
        cards.retain(|card| card.title != "Ann Lee");

        // Ben first, under what was Ann's id. Twice: she is remembered still.
        for (bens, anns) in [("p:0r1", "p:0r2"), ("p:0r2", "p:0r1")] {
            let read = [
                PhoneContact { id: bens.into(), ..ben.clone() },
                PhoneContact { id: anns.into(), ..ann.clone() },
            ];
            let report = take(&mut book, &mut cards, &read);
            assert_eq!((report.added, report.skipped, cards.len()), (0, 1, 1));
        }
    }

    #[test]
    fn two_people_on_one_number_stay_two() {
        let (mut book, mut cards) = (PhoneBook::default(), Vec::new());
        let home = "+1 415 555 0100";
        let both = [
            reached(contact("1", "Mum"), "m@example.com", home),
            reached(contact("2", "Dad"), "d@example.com", home),
        ];
        assert_eq!(take(&mut book, &mut cards, &both).added, 2);
        assert_eq!(cards.len(), 2);
    }

    #[test]
    fn two_people_of_one_name_with_different_numbers_stay_two() {
        let (mut book, mut cards) = (PhoneBook::default(), Vec::new());
        let both = [
            reached(contact("1", "John Smith"), "a@example.com", "+1 415 555 0100"),
            reached(contact("2", "John Smith"), "b@example.com", "+1 212 555 0199"),
        ];
        assert_eq!(take(&mut book, &mut cards, &both).added, 2);
    }

    #[test]
    fn a_number_removed_from_the_phone_stays_and_a_new_one_takes_its_place() {
        let (mut book, mut cards) = (PhoneBook::default(), Vec::new());
        let mut sam = reached(contact("1", "Sam"), "s@example.com", "911111111");
        take(&mut book, &mut cards, std::slice::from_ref(&sam));
        sam.phones.clear();
        assert_eq!(take(&mut book, &mut cards, std::slice::from_ref(&sam)).unchanged, 1);
        assert_eq!(cards[0].facts[FACT_PHONE], "911111111");
        sam.phones = vec!["922222222".into()];
        assert_eq!(take(&mut book, &mut cards, std::slice::from_ref(&sam)).updated, 1);
        assert_eq!(cards[0].facts[FACT_PHONE], "922222222");
    }

    #[test]
    fn a_card_is_untouched_until_anything_is_done_to_it() {
        let (mut book, mut cards) = (PhoneBook::default(), Vec::new());
        take(&mut book, &mut cards, &[reached(contact("1", "Sam"), "s@example.com", "911111111")]);
        let sent: Vec<&Remembered> = book.contacts.values().collect();
        assert!(untouched(&cards[0], &sent));
        let mut circled = cards[0].clone();
        circled.facts.insert("circle".into(), "Close".into());
        assert!(!untouched(&circled, &sent));
        let mut cleared = cards[0].clone();
        cleared.facts.remove(FACT_EMAIL);
        assert!(!untouched(&cleared, &sent));
    }
}
