//! Pages of cards -- `jatayu_core::board::Boards`: the Overview, Health's
//! dashboard, the mail home and the Feed's home. One sealed row and nothing
//! in the clear, on `mail_home`'s pattern.

use jatayu_core::board::{Boards, boards_aad};
use jatayu_core::error::Result;

use crate::SqlStore;

impl SqlStore {
    pub(crate) fn read_boards(&self) -> Result<Option<Boards>> {
        self.get_singleton("boards", &boards_aad())
    }

    pub(crate) fn write_boards(&self, boards: &Boards) -> Result<()> {
        self.put_singleton("boards", &boards_aad(), boards)
    }
}
