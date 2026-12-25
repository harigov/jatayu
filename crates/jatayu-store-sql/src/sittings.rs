//! Sessions gone through step by step, and the ones saved to be done again --
//! `jatayu_core::sitting`. When one began and whether it is under way are in
//! the clear, to find the open one without opening the rest.

use jatayu_core::error::Result;
use jatayu_core::id::{SavedSessionId, SittingId};
use jatayu_core::sitting::{SavedSession, Sitting, saved_session_aad, sitting_aad};

use crate::SqlStore;
use crate::conn::{SqlExt, ToValue, Value};
use crate::record::Record;
use crate::to_us;

impl Record for Sitting {
    const TABLE: &'static str = "sittings";

    fn columns(&self) -> Vec<(&'static str, Value)> {
        vec![
            ("started_us", to_us(self.started_at).to_value()),
            ("open", i64::from(self.is_open()).to_value()),
        ]
    }
}

impl Record for SavedSession {
    const TABLE: &'static str = "saved_sessions";

    fn columns(&self) -> Vec<(&'static str, Value)> {
        vec![("created_us", to_us(self.created_at).to_value())]
    }
}

impl SqlStore {
    pub(crate) fn read_sittings(&self, open: bool) -> Result<Vec<Sitting>> {
        let only = if open { "WHERE open = 1" } else { "" };
        let rows = self.read().records(
            &format!("SELECT id, data FROM sittings {only} ORDER BY started_us DESC, id DESC"),
            &[],
        )?;
        self.collect(rows, sitting_aad)
    }

    pub(crate) fn read_sitting(&self, id: SittingId) -> Result<Sitting> {
        self.get::<Sitting>(id)
    }

    pub(crate) fn write_sitting(&self, sitting: &Sitting) -> Result<()> {
        self.upsert(sitting)
    }

    pub(crate) fn remove_sitting(&self, id: SittingId) -> Result<()> {
        self.delete_by_id::<Sitting>(id)?;
        Ok(())
    }

    pub(crate) fn read_saved_sessions(&self) -> Result<Vec<SavedSession>> {
        let rows = self
            .read()
            .records("SELECT id, data FROM saved_sessions ORDER BY created_us, id", &[])?;
        self.collect(rows, saved_session_aad)
    }

    pub(crate) fn write_saved_session(&self, saved: &SavedSession) -> Result<()> {
        self.upsert(saved)
    }

    pub(crate) fn remove_saved_session(&self, id: SavedSessionId) -> Result<()> {
        self.delete_by_id::<SavedSession>(id)?;
        Ok(())
    }
}
