//! What is known of the videos somebody has linked to: each one's name, who
//! made it and its picture, asked of YouTube once and kept.
//!
//! A video in a note, a task or an event is only its address there: the words
//! are the person's, and nothing is added to them. This is what lets the
//! player under the link say what it would play, on any device and with
//! nobody asked again. Losing it loses nothing: a video that is not here is
//! asked about the next time it is drawn.

use serde::{Deserialize, Serialize};

use crate::id::BlobId;

/// The most videos kept. The ones asked about longest ago go first.
pub const MAX_KEPT: usize = 400;

/// One video, as YouTube described it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct KnownVideo {
    pub id: String,
    pub title: String,
    /// Who published it.
    pub by: String,
    /// How long it runs, when a search said.
    pub seconds: Option<u32>,
    /// Whether it may be played outside YouTube.
    pub plays: bool,
    /// Its picture, in the vault's blob store.
    pub picture: Option<BlobId>,
}

/// Every video kept, the one asked about last at the end. A singleton.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VideoBook {
    pub videos: Vec<KnownVideo>,
}

impl VideoBook {
    pub fn find(&self, id: &str) -> Option<&KnownVideo> {
        self.videos.iter().find(|v| v.id == id)
    }

    /// Keep `video` in place of what was known of it. How long it runs and
    /// its picture are held on to when this time nothing said.
    pub fn keep(&mut self, mut video: KnownVideo) {
        if let Some(at) = self.videos.iter().position(|v| v.id == video.id) {
            let before = self.videos.remove(at);
            video.seconds = video.seconds.or(before.seconds);
            video.picture = video.picture.or(before.picture);
        }
        self.videos.push(video);
        let over = self.videos.len().saturating_sub(MAX_KEPT);
        self.videos.drain(..over);
    }

    /// The pictures this holds, for the sweep of blobs nothing refers to.
    pub fn blob_refs(&self) -> impl Iterator<Item = BlobId> + '_ {
        self.videos.iter().filter_map(|v| v.picture)
    }
}

/// The label the book is sealed under. Pinned: changing it would make every
/// vault's book unreadable.
pub fn video_book_aad() -> Vec<u8> {
    b"jatayu.video-book.v1".to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(id: &str) -> KnownVideo {
        KnownVideo { id: id.into(), title: "A knot".into(), plays: true, ..Default::default() }
    }

    #[test]
    fn a_video_asked_about_again_keeps_what_only_the_first_answer_had() {
        let mut book = VideoBook::default();
        let picture = Some(BlobId::of(b"a picture"));
        book.keep(KnownVideo { seconds: Some(78), picture, ..video("a") });
        book.keep(video("b"));
        book.keep(KnownVideo { title: "Renamed".into(), ..video("a") });
        assert_eq!(book.videos.len(), 2);
        let again = book.find("a").unwrap();
        assert_eq!((again.title.as_str(), again.seconds), ("Renamed", Some(78)));
        assert_eq!(book.blob_refs().collect::<Vec<_>>(), [picture.unwrap()]);
        assert_eq!(book.find("c"), None);
    }

    #[test]
    fn the_book_does_not_grow_without_end() {
        let mut book = VideoBook::default();
        for n in 0..MAX_KEPT + 5 {
            book.keep(video(&n.to_string()));
        }
        assert_eq!(book.videos.len(), MAX_KEPT);
        assert!(book.find("4").is_none() && book.find("5").is_some(), "the oldest went");
    }
}
