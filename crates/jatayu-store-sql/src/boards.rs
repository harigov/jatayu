//! Pages of cards -- `jatayu_core::board::Boards`: the Overview, Health's
//! dashboard, the mail home and the Feed's home. One sealed row and nothing
//! in the clear, on `mail_home`'s pattern. And the custom cards those pages
//! may show, a sealed row each.

use jatayu_core::board::custom::{CustomCard, custom_card_aad};
use jatayu_core::board::{Boards, boards_aad};
use jatayu_core::error::Result;
use jatayu_core::id::CustomCardId;

use crate::SqlStore;
use crate::conn::{SqlExt, ToValue, Value};
use crate::record::Record;
use crate::to_us;

impl Record for CustomCard {
    const TABLE: &'static str = "custom_cards";

    fn columns(&self) -> Vec<(&'static str, Value)> {
        vec![("created_us", to_us(self.created_at).to_value())]
    }
}

impl SqlStore {
    pub(crate) fn read_boards(&self) -> Result<Option<Boards>> {
        self.get_singleton("boards", &boards_aad())
    }

    pub(crate) fn write_boards(&self, boards: &Boards) -> Result<()> {
        self.put_singleton("boards", &boards_aad(), boards)
    }

    pub(crate) fn read_custom_cards(&self) -> Result<Vec<CustomCard>> {
        let rows = self
            .read()
            .records("SELECT id, data FROM custom_cards ORDER BY created_us, id", &[])?;
        self.collect(rows, custom_card_aad)
    }

    pub(crate) fn write_custom_card(&self, card: &CustomCard) -> Result<()> {
        self.upsert(card)
    }

    pub(crate) fn remove_custom_card(&self, id: CustomCardId) -> Result<()> {
        self.delete_by_id::<CustomCard>(id)?;
        Ok(())
    }
}
