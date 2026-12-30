//! The voice tags Jatayu defines: what a spoken reply can ask a voice to do
//! besides say its words.
//!
//! Every voice that can act has a way of its own of being asked to -- a tag in
//! angle brackets, another in square ones, a sentence of instructions, a mark
//! of punctuation -- and several cannot at all. The assistant writes one set,
//! `[laugh]` and the rest, and each voice's wrapper in
//! `jatayu_service::speech::synth` writes what its model takes, or nothing. So
//! a reply reads the same whichever voice says it, and no model's own spelling
//! reaches the thread.
//!
//! A cue is only ever in text on its way to a voice. What is shown and kept
//! has none (`jatayu_service::speech::script`), so it is never stored or sent
//! and has no serde.

/// One thing a voice can be asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cue {
    Laugh,
    Sigh,
    Pause,
    Happy,
    Excited,
    Serious,
    Thoughtful,
}

impl Cue {
    pub const ALL: [Cue; 7] = [
        Cue::Laugh,
        Cue::Sigh,
        Cue::Pause,
        Cue::Happy,
        Cue::Excited,
        Cue::Serious,
        Cue::Thoughtful,
    ];

    /// What it is written as, between the brackets.
    pub fn word(self) -> &'static str {
        match self {
            Cue::Laugh => "laugh",
            Cue::Sigh => "sigh",
            Cue::Pause => "pause",
            Cue::Happy => "happy",
            Cue::Excited => "excited",
            Cue::Serious => "serious",
            Cue::Thoughtful => "thoughtful",
        }
    }

    /// The cue [`word`](Self::word) names, spelled exactly.
    pub fn from_word(word: &str) -> Option<Cue> {
        Cue::ALL.into_iter().find(|cue| cue.word() == word)
    }

    /// Whether it colours the sentence it opens, rather than being a thing
    /// done where it stands.
    pub fn is_tone(self) -> bool {
        matches!(self, Cue::Happy | Cue::Excited | Cue::Serious | Cue::Thoughtful)
    }

    /// As a reply writes it: `[laugh]`.
    pub fn written(self) -> String {
        format!("[{}]", self.word())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cue_is_read_back_from_its_word_and_from_no_other_spelling() {
        for cue in Cue::ALL {
            assert_eq!(Cue::from_word(cue.word()), Some(cue));
            assert_eq!(cue.written(), format!("[{}]", cue.word()));
        }
        for word in ["Laugh", "laughs", "[laugh]", " sigh", ""] {
            assert_eq!(Cue::from_word(word), None, "{word:?}");
        }
    }
}
