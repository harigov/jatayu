//! What is known of the videos somebody has linked to. See
//! [`crate::websearch::video_book`].

use super::Vault;
use crate::error::Result;
use crate::websearch::video_book::{KnownVideo, StepHelp, VideoBook};
use jiff::Timestamp;

impl Vault {
    pub fn video_book(&self) -> Result<VideoBook> {
        self.read(|u| u.store.video_book())
    }

    /// Keep what YouTube said of one video. Read and written under one lock,
    /// so that two asked about at once are both kept.
    pub fn remember_video(&self, video: KnownVideo) -> Result<()> {
        self.writable()?;
        self.write(|u| {
            let mut book = u.store.video_book()?;
            book.keep(video);
            u.store.put_video_book(&book)
        })
    }

    /// Have `video` show how `what` is done from now on: see
    /// [`crate::websearch::video_book::how_key`].
    pub fn show_how(&self, what: &str, video: &str) -> Result<()> {
        self.writable()?;
        self.write(|u| {
            let mut book = u.store.video_book()?;
            book.show(what, video);
            u.store.put_video_book(&book)
        })
    }

    /// Keep what was written of how some steps are done.
    pub fn write_step_help(&self, written: Vec<StepHelp>) -> Result<()> {
        self.writable()?;
        self.write(|u| {
            let mut book = u.store.video_book()?;
            written.into_iter().for_each(|help| book.write_help(help));
            u.store.put_video_book(&book)
        })
    }

    /// YouTube was asked for a video of `what` and had none, `at` this time.
    pub fn no_video_found(&self, what: &str, at: Timestamp) -> Result<()> {
        self.writable()?;
        self.write(|u| {
            let mut book = u.store.video_book()?;
            let mut help = book.help(what).cloned().unwrap_or_default();
            help.what = what.to_string();
            help.none_found = Some(at);
            book.write_help(help);
            u.store.put_video_book(&book)
        })
    }
}
