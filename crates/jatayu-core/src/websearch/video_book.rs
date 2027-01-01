//! What is known of the videos somebody has linked to: each one's name, who
//! made it and its picture, asked of YouTube once and kept.
//!
//! A video in a note, a task or an event is only its address there: the words
//! are the person's, and nothing is added to them. This is what lets the
//! player under the link say what it would play, on any device and with
//! nobody asked again. Losing it loses nothing: a video that is not here is
//! asked about the next time it is drawn.
//!
//! Beside them, which video shows how a thing is done ([`Shows`]), and what was
//! written of how ([`StepHelp`]): looked for once, when a session is saved or
//! started or somebody asks, and there from then on.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::id::BlobId;

/// The most videos kept. The ones asked about longest ago go first.
pub const MAX_KEPT: usize = 400;
/// The most passed over that are remembered for one thing.
const MAX_PASSED: usize = 40;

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

/// The video that shows how something is done.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Shows {
    /// What is done: an exercise's id, or a step's words (see [`how_key`]).
    pub what: String,
    pub video: String,
    /// The ones somebody asked for another instead of.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub passed: Vec<String>,
}

/// How a step is done, where the exercise library doesn't say: written once by
/// the Fast model. One with nothing in it was looked at and needs no help.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StepHelp {
    /// What is done, as in [`Shows::what`].
    pub what: String,
    /// A few short lines, in the order they are done.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
    /// What a video of it is looked for by, in general words. Empty for a step
    /// that wants none, or that is nobody else's business.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub search: String,
    /// When YouTube was asked and had nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub none_found: Option<Timestamp>,
}

/// What a video of how something is done is kept under: the exercise it is
/// where it is one, so that "Squat" and "Back squat" have the one video.
pub fn how_key(exercise: &str, words: &str) -> String {
    if exercise.is_empty() {
        words.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
    } else {
        exercise.to_string()
    }
}

/// Every video kept, the one asked about last at the end. A singleton.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VideoBook {
    pub videos: Vec<KnownVideo>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub shows: Vec<Shows>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub help: Vec<StepHelp>,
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

    /// The video that shows `what`, and those passed over for it.
    pub fn shows(&self, what: &str) -> Option<&Shows> {
        self.shows.iter().find(|s| s.what == what)
    }

    /// Have `video` show `what` from now on. The one it takes the place of is
    /// not come back to.
    pub fn show(&mut self, what: &str, video: &str) {
        let mut shows = match self.shows.iter().position(|s| s.what == what) {
            Some(at) => self.shows.remove(at),
            None => Shows { what: what.to_string(), ..Shows::default() },
        };
        if !shows.video.is_empty() && shows.video != video {
            shows.passed.push(std::mem::take(&mut shows.video));
            let over = shows.passed.len().saturating_sub(MAX_PASSED);
            shows.passed.drain(..over);
        }
        shows.video = video.to_string();
        self.shows.push(shows);
        let over = self.shows.len().saturating_sub(MAX_KEPT);
        self.shows.drain(..over);
    }

    /// The video kept for `what`, where it is still known.
    pub fn video_of(&self, what: &str) -> Option<&KnownVideo> {
        self.shows(what).and_then(|s| self.find(&s.video))
    }

    /// What was written of how `what` is done.
    pub fn help(&self, what: &str) -> Option<&StepHelp> {
        self.help.iter().find(|h| h.what == what)
    }

    /// Keep `help` in place of what was written before.
    pub fn write_help(&mut self, help: StepHelp) {
        self.help.retain(|h| h.what != help.what);
        self.help.push(help);
        let over = self.help.len().saturating_sub(MAX_KEPT);
        self.help.drain(..over);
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
        let picture = BlobId::of(b"a picture");
        book.keep(KnownVideo { seconds: Some(78), picture: Some(picture), ..video("a") });
        book.keep(video("b"));
        book.keep(KnownVideo { title: "Renamed".into(), ..video("a") });
        assert_eq!(book.videos.len(), 2);
        let again = book.find("a").unwrap();
        assert_eq!((again.title.as_str(), again.seconds), ("Renamed", Some(78)));
        assert_eq!(book.blob_refs().collect::<Vec<_>>(), [picture]);
        assert_eq!(book.find("c"), None);
    }

    #[test]
    fn another_video_takes_the_place_of_the_one_that_was_no_good() {
        let mut book = VideoBook::default();
        book.show("Barbell_Squat", "a");
        book.show("Barbell_Squat", "a");
        assert!(book.shows("Barbell_Squat").unwrap().passed.is_empty());
        book.show("Barbell_Squat", "b");
        let shows = book.shows("Barbell_Squat").unwrap();
        assert_eq!((shows.video.as_str(), shows.passed.as_slice()), ("b", &["a".to_string()][..]));
        assert_eq!(book.shows("Plank"), None);
        assert_eq!(how_key("", "  Descale the  Machine "), "descale the machine");
        assert_eq!(how_key("Plank", "My plank"), "Plank");
    }

    #[test]
    fn what_is_written_of_a_step_is_kept_once() {
        let mut book = VideoBook::default();
        let help = |line: &str| StepHelp {
            what: "plank".into(),
            lines: vec![line.into()],
            ..StepHelp::default()
        };
        book.write_help(help("Elbows under shoulders"));
        book.write_help(help("Hips level"));
        assert_eq!(book.help("plank"), Some(&help("Hips level")));
        assert_eq!(book.help.len(), 1);
        book.show("plank", "a");
        assert_eq!(book.video_of("plank"), None, "nothing is known of that one");
        book.keep(video("a"));
        assert_eq!(book.video_of("plank").unwrap().id, "a");
    }

    #[test]
    fn the_book_does_not_grow_without_end() {
        let mut book = VideoBook::default();
        for n in 0..MAX_KEPT + 5 {
            book.keep(video(&n.to_string()));
            book.write_help(StepHelp { what: n.to_string(), ..StepHelp::default() });
        }
        assert_eq!(book.help.len(), MAX_KEPT);
        assert_eq!(book.videos.len(), MAX_KEPT);
        assert!(book.find("4").is_none() && book.find("5").is_some(), "the oldest went");
    }
}
