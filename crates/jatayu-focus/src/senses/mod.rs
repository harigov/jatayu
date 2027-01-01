//! Which windows are open, bringing one forward, and whether a field has the
//! keyboard: what has to be known to go to a place by name. See
//! `docs/plans/going-places.md`.
//!
//! The window system is asked, and the part of it that helps people type;
//! never an application. "Can't tell" is an answer, and is given rather than
//! a guess: something is typed or not on the strength of this.
//!
//! | desktop | windows | the field with the keyboard |
//! |---------|---------|-----------------------------|
//! | GNOME   | Jatayu's Shell extension, over D-Bus | the same: what the Shell tells input methods |
//! | KDE     | a KWin script, as [`crate::linux`]'s watcher loads | not told |
//! | macOS   | the window list and Accessibility | Accessibility |
//! | Windows | `EnumWindows` | UI Automation |
//! | others  | the one in front, as far as [`crate::detect`] tells | not told |
//!
//! Every call blocks, for a few milliseconds as a rule, and gives up after
//! about a second. A desktop that lacks what is needed answers
//! [`Error::Unavailable`], in words fit for the person.

use crate::Result;

// Each supplies `senses(key) -> Box<dyn Senses>` and `here() -> bool`.
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as platform;
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
mod none;
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
use none as platform;

/// A window somebody can go to: an ordinary one, with a title or an
/// application's name, minimised or not.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Open {
    /// The window system's own name for it, the same for as long as it is
    /// open and nobody else's meanwhile.
    pub id: String,
    /// The application's id, as [`crate::Focused::app_id`] has it.
    pub app_id: String,
    /// What people call it: "Google Chrome", "Slack". Never empty.
    pub name: String,
    /// Empty where the system will not say.
    pub title: String,
    /// Where it is on the desktop, without its shadow: in the units and from
    /// the corner that the pointer is moved in. All zero while it is minimised.
    pub at: Rect,
    /// It has the keyboard.
    pub front: bool,
}

/// A rectangle of the desktop.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Where the keyboard is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Field {
    /// In no field that takes text, as far as the system was told.
    None,
    /// In one, with its text cursor at `cursor` on the desktop and the field
    /// itself at `at`, each when that is known. The field's own rectangle does
    /// for the cursor's, where only that is known and it is one line high.
    Text { cursor: Option<Rect>, at: Option<Rect> },
    /// In one for a password, a PIN or another secret.
    Secret,
    /// The system does not say: of this desktop, or of this application.
    Unknown,
}

pub trait Senses: Send {
    /// Every window, the one used last first. Not this process's own: with one
    /// of those in front, none of these is.
    fn windows(&mut self) -> Result<Vec<Open>>;

    /// Bring the window `id` to the front, out of being minimised if it is, on
    /// whichever workspace it is, and give it the keyboard. Returns once that
    /// was asked for; [`Senses::windows`] says when it is so.
    fn raise(&mut self, id: &str) -> Result<()>;

    /// Where the keyboard is now.
    fn field(&mut self) -> Result<Field>;
}

/// What tells of this desktop. `key` is the word the app and its own Shell
/// extension share, asked for each time since it can change; only GNOME wants
/// it.
///
/// Making one asks nothing and never fails.
pub fn senses(key: impl Fn() -> Option<String> + Send + 'static) -> Box<dyn Senses> {
    platform::senses(Box::new(key))
}

/// Whether windows can be gone to by name on this desktop, as far as can be
/// told without asking it anything.
pub fn here() -> bool {
    platform::here()
}

/// How a platform's file is handed `key`.
type Word = Box<dyn Fn() -> Option<String> + Send>;
