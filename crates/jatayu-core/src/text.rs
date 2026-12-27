//! Plain-text helpers shared across the domain modules: flattening
//! whitespace to one line, cutting text to a length in characters, and the
//! words that say what a text is about.
//!
//! Only the copies that were word for word the same live here. The other
//! truncators in the crate differ (some cut on bytes, some on words, some
//! end in `...` rather than the ellipsis character), and what they produce
//! reaches models and people, so each keeps its own.

use std::collections::HashSet;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// `text` with no marks on its letters: "Bà ngoại" is typed "ba ngoai" as often as not.
pub fn without_accents(text: &str) -> String {
    text.nfkd().filter(|c| !is_combining_mark(*c)).collect()
}

/// Every run of white space made one space, and the ends trimmed: `text` on
/// one line.
pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// At most `max` characters of `words`, flattened onto one line, with an
/// ellipsis (U+2026, no space before it) when anything was cut. Characters,
/// never bytes: a multi-byte character sliced in half is not a shorter
/// string but a corrupt one.
pub fn one_line_ellipsized(words: &str, max: usize) -> String {
    let flat = one_line(words);
    match flat.char_indices().nth(max) {
        Some((end, _)) => format!("{}\u{2026}", &flat[..end]),
        None => flat,
    }
}

/// A time of day as a reminder says it: "3:00 pm", or "15:00" for somebody
/// whose clock runs to twenty-four hours ([`Vault::hour24`](crate::vault::Vault::hour24)).
pub fn time_of_day(time: jiff::civil::Time, hour24: bool) -> String {
    time.strftime(if hour24 { "%H:%M" } else { "%-I:%M %P" }).to_string()
}

/// Words too common to say what anything is about.
const COMMON: &[&str] = &[
    "about",
    "all",
    "and",
    "any",
    "are",
    "ask",
    "back",
    "been",
    "but",
    "call",
    "can",
    "come",
    "could",
    "day",
    "december",
    "did",
    "does",
    "for",
    "friday",
    "from",
    "get",
    "good",
    "got",
    "had",
    "has",
    "have",
    "her",
    "here",
    "him",
    "his",
    "how",
    "into",
    "its",
    "just",
    "know",
    "last",
    "let",
    "like",
    "make",
    "monday",
    "more",
    "need",
    "next",
    "not",
    "november",
    "now",
    "october",
    "one",
    "only",
    "our",
    "out",
    "over",
    "please",
    "saturday",
    "see",
    "she",
    "should",
    "some",
    "still",
    "sunday",
    "take",
    "tell",
    "than",
    "thank",
    "thanks",
    "that",
    "the",
    "their",
    "them",
    "then",
    "there",
    "they",
    "this",
    "thursday",
    "time",
    "too",
    "tuesday",
    "two",
    "very",
    "via",
    "want",
    "was",
    "wednesday",
    "week",
    "were",
    "what",
    "when",
    "which",
    "who",
    "will",
    "with",
    "would",
    "yes",
    "yet",
    "you",
    "your",
];

/// The words of `text` that say what it is about, each once, as they are matched: a
/// word's first six letters, so that "fitting" finds "fittings" and "invoice" finds
/// "invoiced".
pub fn stems(text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3)
        .map(str::to_lowercase)
        .filter(|w| !COMMON.contains(&w.as_str()))
        .map(|w| w.chars().take(6).collect::<String>())
        .filter(|stem| seen.insert(stem.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_lose_their_marks_and_nothing_else() {
        assert_eq!(without_accents("B\u{e0} ngo\u{1ea1}i, 4:30"), "Ba ngoai, 4:30");
    }

    #[test]
    fn white_space_runs_become_one_space_and_the_ends_go() {
        assert_eq!(one_line("  a \t b\n\n c  "), "a b c");
        assert_eq!(one_line(""), "");
    }

    #[test]
    fn a_time_of_day_reads_on_either_clock() {
        let at = |h, m| jiff::civil::time(h, m, 0, 0);
        assert_eq!(time_of_day(at(0, 0), false), "12:00 am");
        assert_eq!(time_of_day(at(0, 0), true), "00:00");
        assert_eq!(time_of_day(at(12, 0), false), "12:00 pm");
        assert_eq!(time_of_day(at(12, 0), true), "12:00");
        assert_eq!(time_of_day(at(15, 5), false), "3:05 pm");
        assert_eq!(time_of_day(at(9, 5), true), "09:05");
    }

    #[test]
    fn a_long_line_is_cut_on_a_character_and_kept_on_one_line() {
        assert_eq!(one_line_ellipsized("caf\u{e9}\n  au lait", 6), "caf\u{e9} a\u{2026}");
        assert_eq!(one_line_ellipsized("short", 10), "short");
        assert_eq!(one_line_ellipsized("exact", 5), "exact", "exactly the cap is whole");
    }
}
