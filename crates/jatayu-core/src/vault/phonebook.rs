//! A phone's contacts: the half that reads and writes the records. What
//! becomes of each one is [`crate::phonebook`]'s.

use std::collections::{BTreeSet, HashMap};

use jiff::Timestamp;

use super::Vault;
use crate::error::{Error, Result};
use crate::id::ItemId;
use crate::library::CONTACT_SLUG;
use crate::phonebook::{
    PhoneBook, PhoneContact, PhoneContactsReport, Remembered, take_in, untouched,
};
use crate::store::library::{ItemQuery, LogQuery};

impl Vault {
    /// Put what a phone sent on the Contacts shelf. `NotFound` when somebody
    /// has deleted the shelf: a phone does not make it again.
    ///
    /// One read of the shelf and one write of the book, however many there are.
    /// Nothing is written when nothing changed.
    pub fn record_phone_contacts(
        &self,
        contacts: &[PhoneContact],
        now: Timestamp,
    ) -> Result<PhoneContactsReport> {
        self.writable()?;
        let _held =
            self.edit_locks.phone_book.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let shelf = self
            .kinds()?
            .into_iter()
            .find(|k| k.slug == CONTACT_SLUG)
            .ok_or_else(|| Error::not_found("Contacts shelf", CONTACT_SLUG))?;
        let cards = self.items(&ItemQuery::on_shelf(shelf.id))?;
        let before = self.with_library(|l| l.phone_book())?;
        let mut book = before.clone();
        let (save, mut report) = take_in(&mut book, shelf.id, cards, contacts, now);
        report.cleared = book.cleared;
        // The cards first: should the book not be written, the next time finds
        // them by what they say.
        if !save.is_empty() {
            self.save_items(&save)?;
        }
        if book != before {
            self.with_library(|l| l.put_phone_book(&book))?;
        }
        Ok(report)
    }

    /// Take away the cards a phone added that nobody has touched, into Recently
    /// deleted, and forget them, so that turning contacts on again adds them
    /// again. Returns how many.
    ///
    /// Every phone's, since the vault does not know whose a card is when two
    /// have the same person. [`PhoneBook::cleared`] is how a phone still
    /// sending its own hears of it, and sends them again.
    ///
    /// What is remembered of a card the person deleted themselves stays.
    pub fn remove_phone_contacts(&self) -> Result<u32> {
        self.writable()?;
        let _held =
            self.edit_locks.phone_book.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut book: PhoneBook = self.with_library(|l| l.phone_book())?;
        let mut sent: HashMap<ItemId, Vec<&Remembered>> = HashMap::new();
        for last in book.contacts.values() {
            sent.entry(last.item).or_default().push(last);
        }
        let logged: BTreeSet<ItemId> =
            self.logs(&LogQuery::default())?.into_iter().map(|l| l.item_id).collect();
        let unwanted: Vec<ItemId> = self
            .contacts()?
            .into_iter()
            .filter(|card| {
                !logged.contains(&card.id)
                    && sent.get(&card.id).is_some_and(|sent| untouched(card, sent))
            })
            .map(|card| card.id)
            .collect();

        let mut removed = BTreeSet::new();
        let mut outcome = Ok(());
        for id in unwanted {
            outcome = self.delete_item(id);
            if outcome.is_err() {
                break;
            }
            removed.insert(id);
        }
        // Even after a failure: a card that has gone and is still remembered
        // would be taken for one the person deleted.
        if !removed.is_empty() {
            book.contacts.retain(|_, last| !removed.contains(&last.item));
            book.cleared = book.cleared.wrapping_add(1);
            self.with_library(|l| l.put_phone_book(&book))?;
        }
        outcome?;
        Ok(removed.len() as u32)
    }
}
