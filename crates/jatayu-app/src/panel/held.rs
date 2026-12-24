//! The cards an owner holds behind what the panel draws, and the lock that
//! takes them all down.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

use tauri::AppHandle;

use super::{Owner, Panel};

/// Every card of one owner that is up, by card id, each with what its owner
/// keeps to draw it from.
pub(crate) struct Cards<H> {
    owner: Owner,
    cards: Mutex<HashMap<String, H>>,
    /// How many times the vault has locked. Read when a card is offered
    /// ([`Cards::epoch`]) and again, under the cards' lock, just before it
    /// goes up: what comes between waits -- on the window, on the service --
    /// and a lock in the meantime must not be followed by a card naming what
    /// the vault holds. A count, not a look at the vault, because a window on
    /// another computer's vault has no vault here to look at; the lock reaches
    /// [`Cards::on_locked`] all the same. Bumped under the same lock, so
    /// either the card is refused or it is up before [`Cards::on_locked`]
    /// takes everything down.
    locks: AtomicU64,
}

impl<H> Cards<H> {
    pub(crate) fn new(owner: Owner) -> Cards<H> {
        Cards { owner, cards: Mutex::default(), locks: AtomicU64::new(0) }
    }

    /// The lock count now, for [`Cards::put_up`] to compare.
    pub(crate) fn epoch(&self) -> u64 {
        self.locks.load(Ordering::SeqCst)
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, HashMap<String, H>> {
        self.cards.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Put the card `id` up, holding `held`. False, and nothing done, if the
    /// vault has locked since `epoch` was read. With `keep_if_up`, a card
    /// already up is kept as it is, and this is false too.
    pub(crate) fn put_up(
        &self,
        app: &AppHandle,
        id: String,
        held: H,
        epoch: u64,
        keep_if_up: bool,
        draw: impl FnOnce(&H) -> Panel,
    ) -> bool {
        let mut cards = self.lock();
        if self.epoch() != epoch {
            return false;
        }
        if keep_if_up && cards.contains_key(&id) && super::get(app, &id).is_some() {
            return false;
        }
        let drawn = draw(&held);
        cards.insert(id, held);
        super::show(app, drawn);
        true
    }

    /// Change the card `id` as it is held, and draw it again. False if it is
    /// no longer up -- it went by itself, the person took it down, the vault
    /// locked -- and then it is forgotten and `edit` is not run.
    ///
    /// The card is drawn under this lock, so two changes are drawn in the
    /// order they were made; [`super::update`] never waits, and its closure
    /// takes no lock of this one's.
    pub(crate) fn change(
        &self,
        app: &AppHandle,
        id: &str,
        edit: impl FnOnce(&mut H),
        draw: impl FnOnce(&H) -> Panel,
    ) -> bool {
        let mut cards = self.lock();
        let Some(held) = cards.get_mut(id) else { return false };
        if super::get(app, id).is_none() {
            cards.remove(id);
            return false;
        }
        edit(held);
        let drawn = draw(held);
        if !super::update(app, id, move |shown| *shown = drawn) {
            cards.remove(id);
            return false;
        }
        true
    }

    /// Forget the card `id` and take it down. What was held for it, if it
    /// was.
    pub(crate) fn remove(&self, app: &AppHandle, id: &str) -> Option<H> {
        let held = self.lock().remove(id);
        super::dismiss(app, id);
        held
    }

    /// The vault locked: take every card of this owner's down, and any being
    /// put up stays down.
    pub(crate) fn on_locked(&self, app: &AppHandle) {
        let mut cards = self.lock();
        self.locks.fetch_add(1, Ordering::SeqCst);
        cards.clear();
        drop(cards);
        super::dismiss_owner(app, self.owner);
    }
}
