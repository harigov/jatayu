//! What somebody calls the places they go to --
//! `jatayu_core::going::named::PlaceNames`. One sealed row and nothing in the
//! clear, on the pages of cards' pattern.

use jatayu_core::error::Result;
use jatayu_core::going::named::{PlaceNames, place_names_aad};

use crate::SqlStore;

impl SqlStore {
    pub(crate) fn read_place_names(&self) -> Result<Option<PlaceNames>> {
        self.get_singleton("place_names", &place_names_aad())
    }

    pub(crate) fn write_place_names(&self, names: &PlaceNames) -> Result<()> {
        self.put_singleton("place_names", &place_names_aad(), names)
    }
}
