//! Going to a place on the computer by name: a window, a chat or a workspace
//! in one, a field people write in. See `docs/plans/going-places.md`.
//!
//! What is here is what has to be right whatever the system is, and it knows
//! the name of no application:
//!
//! ```text
//!   named   what they call the places they go to, kept in the vault
//!   names   when what is read on a screen is the name that was said
//!   keys    what a shortcut is, and which are never pressed
//!   map     what is known of one application: where to click, which keys
//!   guide   check, take one step, check
//!   heard   "find Nick on Slack", read without a model
//! ```
//!
//! The screen, the mouse and the keyboard are a [`guide::World`], which the
//! desktop app is (`crates/jatayu-app/src/going`) and a test can be.

pub mod guide;
pub mod heard;
pub mod keys;
pub mod map;
pub mod named;
pub mod names;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

pub use guide::{Guide, World, bring};
pub use map::{AppMap, By, Claim, Does, Key, List, Looked, Part, Spot, Strip};
pub use named::{PlaceName, PlaceNames};

/// Where somebody wants to go.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Going {
    /// To a window: an application's, or one by its title.
    Window { app: String },
    /// To a name in a list: a chat, a workspace, a tab. In the window in front
    /// when no application was said.
    Pick {
        app: Option<String>,
        name: String,
        /// What kind of thing it is, when that was said: "tab".
        #[serde(default)]
        list: Option<String>,
        /// Which of several that read the same, from 1.
        #[serde(default)]
        nth: Option<u8>,
    },
    /// To a part of the window: "the message box".
    Land { app: Option<String>, part: String },
    /// To the next of a list, or the one before.
    Step { app: Option<String>, list: Option<String>, back: bool },
    /// To the place before this one.
    Back,
}

/// What came of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Went {
    There {
        at: Arrived,
    },
    /// It could be any of these, or is this one only nearly. Nothing was
    /// clicked.
    Which {
        app: String,
        names: Vec<String>,
        /// Each is called just what was said, and it is the number that tells
        /// them apart: [`Going::Pick::nth`].
        #[serde(default)]
        same: bool,
    },
    /// No window of that is open. What is, by name.
    NotOpen {
        open: Vec<String>,
    },
    /// It has not been let go places in this application yet.
    FirstTime {
        app: String,
    },
    /// There is a shortcut for it, which they have not said may be used.
    NotAllowed {
        app: String,
        key: String,
        from: String,
    },
}

/// A place that was arrived at.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Arrived {
    pub app: String,
    /// What was picked there.
    #[serde(default)]
    pub name: Option<String>,
    /// The part of the window the keyboard was put in.
    #[serde(default)]
    pub part: Option<String>,
    /// The window says so: its title, or the name at the top of it.
    pub sure: bool,
    /// A field people type in has the keyboard.
    pub typing: bool,
}

impl Arrived {
    /// "Nick Alvarez on Slack", "the message box in Slack", "Slack".
    pub fn said(&self) -> String {
        match (&self.name, &self.part) {
            (Some(name), _) => format!("{name} in {}", self.app),
            (None, Some(part)) => format!("the {part} in {}", self.app),
            (None, None) => self.app.clone(),
        }
    }
}

/// Whether the last place arrived at is still the one in front.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Standing {
    /// What is in front now, by name. `None` when it is a window of Jatayu's
    /// own.
    pub front: Option<String>,
    /// The window itself, as the system tells it from the others.
    #[serde(default)]
    pub window: Option<String>,
    /// The application it is, and what is open in it, where its window says.
    #[serde(default)]
    pub app: Option<String>,
    #[serde(default)]
    pub open: Option<String>,
    /// The last place arrived at, if there is one.
    #[serde(default)]
    pub at: Option<Arrived>,
    /// The same window, the same name at the top, and the keyboard where it
    /// was put.
    pub still: bool,
    /// They have used the mouse or the keyboard themselves since.
    pub touched: bool,
}

/// A window, as the system tells of it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Window {
    /// The system's own name for it, for as long as it is open.
    pub id: String,
    /// The application: an id that lasts, and the name people use.
    pub app_id: String,
    pub app: String,
    pub title: String,
    /// Where it is on the desktop, in the desktop's own units.
    pub place: Rect,
    /// It has the keyboard. One of Jatayu's own can, and then none of these
    /// does.
    pub front: bool,
}

/// A rectangle, in the desktop's own units. Inside a window they are counted
/// from its top left corner.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub fn middle(&self) -> (f32, f32) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }
}

/// A line of writing read in a window, and where in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub text: String,
    #[serde(flatten)]
    pub at: Rect,
}

/// Where the keyboard is, as the system tells of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Field {
    /// In no field: a key goes to the application.
    None,
    /// In a field that takes text, with its cursor here in the window, where
    /// the system says, and the field itself at `at`, where it says that. A
    /// terminal inside an application is one of these.
    Text { cursor: Option<Rect>, at: Option<Rect> },
    /// In one for a secret.
    Secret,
    /// The system does not say.
    Unknown,
}
