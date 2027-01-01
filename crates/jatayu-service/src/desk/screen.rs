//! What is on this computer's screen, and the mouse and keyboard in front of
//! it, as a [`Desk`](super::Desk) that can reach them lends them.
//!
//! Plain data that crosses the desk link as well as a function call, so a
//! picture is base64 and a place on the screen is a fraction of it: the
//! shell knows what its pixels are, and nothing here has to. The tools that
//! use these are [`super::screen_tools`]; `docs/plans/screen.md` is the design.

use serde::{Deserialize, Serialize};

pub use jatayu_core::going::keys::{KEY_NAMES, key_name};

/// The longest side of a picture of the screen, in pixels: what the models
/// that look at screens are best at, and about what they shrink a larger one
/// to themselves.
pub const LONGEST_SIDE: u32 = 1568;

/// A part of the screen, as fractions of the whole of it: `0.0` is the left
/// or the top, `1.0` the right or the bottom.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// What the person is looking at.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sight {
    /// A JPEG, in base64, no longer than [`LONGEST_SIDE`] on either side.
    pub jpeg: String,
    /// The picture's size in pixels.
    pub width: u32,
    pub height: u32,
    /// The application with the keyboard, when the desktop says.
    #[serde(default)]
    pub app: Option<String>,
    /// Its window's title, when the desktop says.
    #[serde(default)]
    pub title: Option<String>,
    /// The window itself, as the desktop tells it from the others.
    #[serde(default)]
    pub window: Option<String>,
    /// The buttons, fields and links of the window in front, by name, when
    /// it tells assistive technology of them. Empty when it does not.
    #[serde(default)]
    pub controls: Vec<Control>,
}

/// Something in a window that can be pressed or typed in, as the application
/// names it to assistive technology.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Control {
    /// "Save", "Search".
    pub name: String,
    /// What it is, in a word: "button", "link", "text field", "menu item".
    pub role: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    #[default]
    Left,
    Right,
    Middle,
}

/// One thing done with the mouse or the keyboard. Places are fractions of
/// the screen, as [`Area`]'s are.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Act {
    /// Press `button` at a place, `times` times (2 is a double click).
    Click { x: f64, y: f64, button: MouseButton, times: u8 },
    /// Press the left button at one place, move to another, and let go.
    Drag { x: f64, y: f64, to_x: f64, to_y: f64 },
    /// Turn the wheel: `down` and `right` in notches, negative for up and
    /// left. At a place, or wherever the pointer is.
    Scroll { at: Option<(f64, f64)>, down: i32, right: i32 },
    /// Type text into whatever has the keyboard, as key presses. A line
    /// break in it is the Enter key.
    Type { text: String },
    /// Press keys together: `["ctrl", "shift", "t"]`. Names are those of
    /// [`key_name`]; a single character is itself.
    Keys { keys: Vec<String> },
    /// Press the control of the window in front that has this name
    /// ([`Sight::controls`]), through assistive technology, without the
    /// pointer.
    Press { control: Control },
}

/// What is known as some [`Act`]s begin.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Start {
    /// They were asked something since the last acts, or began a new turn, so
    /// their own last touch is no reason to stop.
    pub answered: bool,
    /// Where the acts were judged to be done. Once something else is in
    /// front, none of them is.
    pub within: Within,
}

/// The application some acts are meant for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Within {
    /// Whichever is in front: they only move about.
    #[default]
    Anywhere,
    /// The one [`Sight::app`] named, or did not -- and the window
    /// [`Sight::window`] did, where the desktop tells windows apart: another of
    /// the same application is another place.
    App {
        name: Option<String>,
        #[serde(default)]
        window: Option<String>,
    },
}
