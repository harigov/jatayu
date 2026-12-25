//! Pages of cards, as the vault sees them: the Overview, Health's dashboard,
//! the mail home and the Feed's home. See [`crate::board`].
//!
//! Arranging a page here does not call `wrote()`: the pages have no
//! `RecordKind`, and the commands that change them declare their own change,
//! as the notices row's do. A custom card ([`crate::board::custom`]) is a
//! record like any other, and does.

use super::Vault;
use crate::board::Boards;
use crate::board::custom::{self, CustomCard, DRAWN_TYPES, MAX_CUSTOM_CARDS};
use crate::error::{Error, Result};
use crate::files::{FileKind, FileStatus, RefKind, RefOwner};
use crate::id::{CustomCardId, FileId};
use crate::record::RecordKind;

impl Vault {
    /// Every arranged page, or `Boards::default()` until one is saved.
    pub fn boards(&self) -> Result<Boards> {
        Ok(self.read(|u| u.store.boards())?.unwrap_or_default())
    }

    /// Read the pages, change them with `change`, and save them, with no
    /// other such change in between -- and answer with what was stored.
    /// Saves only when `change` changed something.
    pub fn update_boards<T>(
        &self,
        change: impl FnOnce(&mut Boards) -> Result<T>,
    ) -> Result<(Boards, T)> {
        let _writing =
            self.edit_locks.boards.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        self.writable()?;
        let mut boards = self.boards()?;
        let before = boards.clone();
        let out = change(&mut boards)?;
        if boards != before {
            self.read(|u| u.store.put_boards(&boards))?;
        }
        Ok((boards, out))
    }

    /// Every custom card, oldest first, whether or not a page shows it.
    pub fn custom_cards(&self) -> Result<Vec<CustomCard>> {
        self.read(|u| u.store.custom_cards())
    }

    pub fn custom_card(&self, id: CustomCardId) -> Result<CustomCard> {
        self.custom_cards()?
            .into_iter()
            .find(|card| card.id == id)
            .ok_or_else(|| Error::not_found("custom card", id))
    }

    /// Save a custom card, new or changed. Placing it on a page is
    /// [`update_boards`](Self::update_boards)'s.
    pub fn save_custom_card(&self, card: &CustomCard) -> Result<()> {
        self.writable()?;
        card.validate()?;
        let kept = self.custom_cards()?;
        if kept.len() >= MAX_CUSTOM_CARDS && !kept.iter().any(|c| c.id == card.id) {
            return Err(Error::Invalid(format!(
                "there are already {MAX_CUSTOM_CARDS} custom cards. Delete one to make room"
            )));
        }
        self.put_custom_card(card)
    }

    /// Store a card and record which files it shows, without judging it: a
    /// save's, and Recently deleted's when it puts one back.
    pub(in crate::vault) fn put_custom_card(&self, card: &CustomCard) -> Result<()> {
        self.read(|u| u.store.put_custom_card(card))?;
        self.track_file_refs(RefOwner::new(RefKind::CustomCard, card.id), card.files());
        self.wrote(RecordKind::CustomCard, card.id);
        Ok(())
    }

    /// Delete a custom card: into Recently deleted, and off every page it was
    /// on. Its pictures stay in use while it can still be put back.
    pub fn delete_custom_card(&self, id: CustomCardId) -> Result<()> {
        self.writable()?;
        let kept = self.keep_custom_card(id)?;
        // The pages first: one that failed here leaves the card whole, and a
        // page naming a card that is gone is what a person would see.
        self.update_boards(|boards| {
            custom::take_off_pages(boards, id, jiff::Timestamp::now());
            Ok(())
        })?;
        self.read(|u| u.store.delete_custom_card(id))?;
        if kept.is_none() {
            self.drop_file_refs(RefOwner::new(RefKind::CustomCard, id));
        }
        self.wrote(RecordKind::CustomCard, id);
        Ok(())
    }

    /// Whether a custom card can show a file: a picture in Files, there and
    /// not in its trash, of a type a webview draws.
    pub fn shows_in_a_card(&self, id: FileId) -> bool {
        self.file(id).is_ok_and(|file| {
            file.kind == FileKind::Image
                && matches!(file.status, FileStatus::Present)
                && DRAWN_TYPES.contains(&file.mime.to_ascii_lowercase().as_str())
        })
    }
}
