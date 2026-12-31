//! Typing what is said while it is being said.
//!
//! The session guesses at a sentence before it is over and changes its mind as
//! more is said (`DictationEvent::Heard`), so there are two ways to show the
//! words in somebody else's text field, by what the desktop allows:
//!
//! - **Shown there** ([`Shown`]), as an input method shows a word half typed:
//!   underlined, all of it still free to change, and replaced at the end by
//!   the written-up text. GNOME on Wayland, through our extension.
//! - **Typed** as keys are, on X11, Windows and macOS. What is typed cannot
//!   safely be taken back -- the cursor may have moved -- so only words that
//!   have stopped changing are typed ([`Words`]), the rest follow, and nothing
//!   is written up. Not while the key is held on X11 and Windows: its Ctrl and
//!   Alt would make shortcuts of the letters. On macOS they do not
//!   ([`desktop::TYPES_PAST_HELD_KEYS`]).
//!
//! Elsewhere (KDE and the other Wayland desktops), or when the field takes no
//! input method, nothing is typed until the end, and the card shows the words.
//!
//! Done on a task of its own, a step behind the listening, which never waits
//! for it; when words come faster than they can be shown, only the latest are.

#[cfg(target_os = "linux")]
#[path = "live/linux.rs"]
mod field;
#[cfg(not(target_os = "linux"))]
#[path = "live/other.rs"]
mod field;

use tauri::AppHandle;
use tauri::async_runtime::JoinHandle;
use tokio::sync::watch;

use crate::writing::desktop::{self, NotTyped};

/// What the session has made of what was said, and how it is listening.
#[derive(Clone, Default)]
struct Told {
    text: String,
    /// The end of `text`, which may still change.
    pending: String,
    hands_free: bool,
}

/// Words going into a field as they are said. Dropped, it takes away what is
/// only shown; what was typed stays.
pub struct Live {
    app: AppHandle,
    told: watch::Sender<Told>,
    follower: JoinHandle<Way>,
}

/// What became of the words by the time they were all in.
pub enum Ending {
    /// Nothing is in the field: type it all.
    Nothing,
    /// They are shown there, and wait for [`Shown::commit`].
    Shown(Shown),
    /// They are all typed.
    Typed,
    /// Some were typed, and then no more could be: why.
    Partly(String),
}

enum Way {
    Shown(Shown),
    Keys(Words),
    /// Nobody can.
    Neither,
    Partly,
}

/// Said when typing failed with some of the words in the field.
const STOPPED: &str = "Not all of it could be typed. You can copy the whole of it.";

impl Live {
    pub fn start(app: &AppHandle, hands_free: bool) -> Self {
        let (told, following) = watch::channel(Told { hands_free, ..Told::default() });
        let way = if crate::writing::wayland_session(app) {
            Way::Shown(Shown { showing: false })
        } else {
            Way::Keys(Words::default())
        };
        let follower = tauri::async_runtime::spawn(follow(app.clone(), way, following));
        Self { app: app.clone(), told, follower }
    }

    pub fn heard(&self, text: &str, pending: &str) {
        self.told.send_modify(|told| {
            told.text = text.to_string();
            told.pending = pending.to_string();
        });
    }

    /// The key has been let go of, and is not being held to talk.
    pub fn hands_free(&self) {
        self.told.send_modify(|told| told.hands_free = true);
    }

    /// Everything has been heard, and `text` is what it came to.
    pub async fn finish(self, text: &str) -> Ending {
        let Self { app, told, follower } = self;
        drop(told);
        match follower.await.unwrap_or(Way::Neither) {
            Way::Shown(shown) if shown.showing => Ending::Shown(shown),
            // Too short to have been typed on the way: written up, like any.
            Way::Keys(words) if words.said.is_empty() => Ending::Nothing,
            Way::Keys(mut words) => match type_words(&app, words.next(text, "")).await {
                Ok(()) => Ending::Typed,
                Err(_) => Ending::Partly(STOPPED.into()),
            },
            Way::Partly => Ending::Partly(STOPPED.into()),
            Way::Shown(_) | Way::Neither => Ending::Nothing,
        }
    }
}

async fn follow(app: AppHandle, mut way: Way, mut following: watch::Receiver<Told>) -> Way {
    while following.changed().await.is_ok() {
        let told = following.borrow_and_update().clone();
        way = match way {
            Way::Shown(mut shown) => match shown.show(told.text.trim()).await {
                Some(()) => Way::Shown(shown),
                None => Way::Neither,
            },
            Way::Keys(mut words) if told.hands_free || desktop::TYPES_PAST_HELD_KEYS => {
                let first = words.said.is_empty();
                match type_words(&app, words.next(&told.text, &told.pending)).await {
                    Ok(()) => Way::Keys(words),
                    Err(NotTyped::Nothing(_)) if first => Way::Neither,
                    Err(_) => Way::Partly,
                }
            }
            other => other,
        };
    }
    way
}

/// Type `more`, if it is anything.
async fn type_words(app: &AppHandle, more: String) -> Result<(), NotTyped> {
    if more.is_empty() {
        return Ok(());
    }
    let typed = crate::writing::on_main(app, move || desktop::type_text(&more)).await;
    typed.unwrap_or_else(|e| Err(NotTyped::PartWay(e))).inspect_err(|e| {
        let (NotTyped::Nothing(why) | NotTyped::PartWay(why)) = e;
        tracing::info!(error = %why, "words could not be typed as they were said");
    })
}

/// Words shown in the field that has the keyboard and not yet part of what is
/// written there. Taken away again when this is dropped.
pub struct Shown {
    showing: bool,
}

/// What became of text put in the field in place of the words shown there.
// Only GNOME is asked to put words in a field, so elsewhere it is always `Refused`.
#[cfg_attr(not(target_os = "linux"), expect(dead_code))]
pub enum Put {
    Typed,
    /// It cannot go in that way, and nothing is left there.
    Refused,
    /// The desktop did not answer in time, and may type it yet.
    Unknown,
}

impl Shown {
    /// `None` when there is nobody to show it.
    async fn show(&mut self, text: &str) -> Option<()> {
        if text.is_empty() && !self.showing {
            return Some(());
        }
        // Set first: the answer may not come, and the words be there.
        self.showing = true;
        self.showing = field::compose(text).await?;
        Some(())
    }

    /// Put `text` in the field in place of the words shown.
    pub async fn commit(mut self, text: &str) -> Put {
        let put = field::commit(text).await;
        // Refused, the field has let go of them too: see `CommitAsync`. With
        // no answer they are still to be taken away, after it if it is typed.
        self.showing = matches!(put, Put::Unknown);
        put
    }

    /// Take the words away now.
    pub async fn clear(mut self) {
        self.showing = false;
        field::cancel().await;
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        if self.showing {
            tauri::async_runtime::spawn(field::cancel());
        }
    }
}

/// Which words to type next, when those typed cannot be taken back.
///
/// Of a sentence still being said, a word is typed once two guesses in a row
/// agree on it and on the word after it, since the last word of a guess is the
/// one most often cut short. When the sentence's own words come, whatever of
/// them follows what was typed is typed; where they differ from what was, what
/// was typed stands.
#[derive(Default)]
struct Words {
    /// Everything given out to type so far.
    said: String,
    /// How much of the settled text has been dealt with, in bytes.
    settled: usize,
    /// The words given out of the sentence not yet settled.
    open: Vec<String>,
    /// The last guess at it.
    guess: Vec<String>,
}

impl Words {
    /// What to type now that `text` has been heard, of which `pending`, its
    /// end, may still change: with a space before it when it follows on.
    fn next(&mut self, text: &str, pending: &str) -> String {
        let words = |text: &str| -> Vec<String> {
            text.split(|c: char| c.is_whitespace() || c.is_control())
                .filter(|word| !word.is_empty())
                .map(str::to_string)
                .collect()
        };
        let mut more = Vec::new();
        let settled = text.strip_suffix(pending).unwrap_or(text).trim_end();
        if settled.len() > self.settled {
            let new = words(settled.get(self.settled..).unwrap_or_default());
            more.extend(new[follows(&self.open, &new)..].iter().cloned());
            self.settled = settled.len();
            self.open.clear();
            self.guess.clear();
        }
        let guess = words(pending);
        if guess.is_empty() {
            self.open.clear();
        }
        let agreed = self.guess.iter().zip(&guess).take_while(|(a, b)| same(a, b)).count();
        let from = follows(&self.open, &guess);
        if let Some(sure) = guess.get(from..agreed.saturating_sub(1)) {
            more.extend(sure.iter().cloned());
            self.open.extend(sure.iter().cloned());
        }
        self.guess = guess;
        let mut more = more.join(" ");
        if !more.is_empty() && !self.said.is_empty() {
            more.insert(0, ' ');
        }
        self.said.push_str(&more);
        more
    }
}

/// Whether two words are one, however they are written.
fn same(a: &str, b: &str) -> bool {
    let letters = |word: &str| -> String {
        word.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
    };
    a == b || (letters(a) == letters(b) && !letters(a).is_empty())
}

/// How many words from the start of `heard` say what `typed` does: the number
/// that takes the fewest changes to make one of the other, and of those that
/// take as few, the one nearest its length.
fn follows(typed: &[String], heard: &[String]) -> usize {
    // One row of the edit distance per word typed; the last is the distance
    // from all of `typed` to each beginning of `heard`.
    let mut row: Vec<usize> = (0..=heard.len()).collect();
    for word in typed {
        let mut corner = row[0];
        row[0] += 1;
        for (at, other) in heard.iter().enumerate() {
            let swapped = corner + usize::from(!same(word, other));
            corner = row[at + 1];
            row[at + 1] = swapped.min(row[at] + 1).min(corner + 1);
        }
    }
    (0..row.len()).min_by_key(|&at| (row[at], at.abs_diff(typed.len()))).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is typed at each step of `heard`: the settled words and the guess.
    fn typed(heard: &[(&str, &str)]) -> Vec<String> {
        let mut words = Words::default();
        heard
            .iter()
            .map(|(settled, pending)| {
                let all = [*settled, *pending].join(" ");
                words.next(all.trim(), pending)
            })
            .collect()
    }

    #[test]
    fn a_word_is_typed_once_two_guesses_agree_on_it_and_the_next() {
        let steps = typed(&[
            ("", "I want"),
            ("", "I want two"),
            ("", "I want to go"),
            ("", "I want to go home"),
            ("I want to go home.", ""),
        ]);
        assert_eq!(steps, ["", "I", "", " want to", " go home."]);
        assert_eq!(steps.concat(), "I want to go home.");
    }

    #[test]
    fn sentences_follow_one_another_with_a_space() {
        let steps = typed(&[
            ("Hello there.", ""),
            ("Hello there.", "how are"),
            ("Hello there.", "how are you"),
            ("Hello there. How are you?", ""),
        ]);
        assert_eq!(steps, ["Hello there.", "", " how", " are you?"]);
    }

    #[test]
    fn what_was_typed_stands_when_the_words_turn_out_otherwise() {
        // "their" was typed; the sentence says "there", and one word more.
        let steps = typed(&[
            ("", "over their now please"),
            ("", "over their now please"),
            ("Over there, now, please do.", ""),
        ]);
        assert_eq!(steps.concat(), "over their now please do.");
        // A word the guess missed near the start does not repeat the rest.
        let steps = typed(&[
            ("", "see the big house on"),
            ("", "see the big house on"),
            ("I see the big house on the hill.", ""),
        ]);
        assert_eq!(steps.concat(), "see the big house on the hill.");
    }

    #[test]
    fn a_guess_taken_back_leaves_the_next_sentence_whole() {
        let steps = typed(&[("", "um so"), ("", "um so"), ("", ""), ("Right.", "")]);
        assert_eq!(steps, ["", "um", "", " Right."]);
    }

    #[test]
    fn nothing_typed_can_press_a_key() {
        assert_eq!(typed(&[("one\ntwo\tthree\u{1b}", "")]), ["one two three"]);
    }

    #[test]
    fn words_held_back_while_the_key_was_down_all_come_after() {
        let mut words = Words::default();
        assert_eq!(words.next("One. Two. thr", "thr"), "One. Two.");
    }
}
