//! What is known of the videos somebody has linked to -- see
//! `jatayu_core::websearch::video_book`. A singleton with one sealed column
//! and nothing in the clear, on the pattern of `setup_progress`.

use jatayu_core::error::Result;
use jatayu_core::websearch::video_book::{VideoBook, video_book_aad};

use crate::SqlStore;

impl SqlStore {
    pub(crate) fn read_video_book(&self) -> Result<VideoBook> {
        Ok(self.get_singleton("video_book", &video_book_aad())?.unwrap_or_default())
    }

    pub(crate) fn write_video_book(&self, book: &VideoBook) -> Result<()> {
        self.put_singleton("video_book", &video_book_aad(), book)
    }
}
