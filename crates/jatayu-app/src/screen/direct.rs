//! The screen and the hand where an application may have both for the asking:
//! macOS and Windows.
//!
//! `xcap` takes the pictures and `enigo` -- which already presses the keys
//! for writing help -- does the pressing. Windows asks nobody. macOS asks for
//! Screen Recording the first time a picture is taken and Accessibility the
//! first time something is pressed; until then a picture has only the
//! wallpaper in it and a press goes nowhere, so both are checked first.

use std::cell::RefCell;

use enigo::{Axis, Button, Coordinate, Direction, Enigo, Key, Keyboard, Mouse, Settings};
use jatayu_service::desk::screen::{Control, MouseButton};
use tauri::AppHandle;

use super::{Front, Place, Shot};
use crate::desk::off_thread;

#[cfg(target_os = "macos")]
const NO_HAND: &str = "Jatayu may not use the mouse and keyboard yet. They can allow it in System \
                       Settings, under Privacy & Security, Accessibility.";
#[cfg(target_os = "windows")]
const NO_HAND: &str = "Windows did not let Jatayu use the mouse and keyboard.";

#[cfg(target_os = "macos")]
const NO_EYES: &str = "Jatayu could not see the screen. They can allow it in System Settings, \
                       under Privacy & Security, Screen Recording.";
#[cfg(target_os = "windows")]
const NO_EYES: &str = "Windows did not let Jatayu see the screen.";

#[cfg(target_os = "macos")]
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

/// Whether the screen may be pictured, asking the first time.
#[cfg(target_os = "macos")]
fn may_see() -> bool {
    // SAFETY: two functions of CoreGraphics (10.15) that take nothing and
    // answer a `bool`, callable from any thread.
    unsafe { CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() }
}

#[cfg(target_os = "windows")]
fn may_see() -> bool {
    true
}

pub(super) fn abilities() -> (bool, bool) {
    (true, true)
}

/// Any character at all can be typed: both systems take text as well as keys.
pub(super) fn has_key(_: char) -> bool {
    true
}

/// The hand. What presses is one `Enigo` for the app's life, on the main
/// thread ([`ENIGO`]): it remembers which of Ctrl, Shift and Cmd are down and
/// counts clicks, and on a Mac stamps every event with both, so a chord or a
/// double click over several of them is neither. A Mac also finds the key for
/// a letter with a call it kills the process for making on another thread.
pub(super) struct Hand(AppHandle);

thread_local! {
    static ENIGO: RefCell<Option<Enigo>> = const { RefCell::new(None) };
}

/// Do `work` with the one `Enigo`, made the first time it can be.
fn with_the_one(work: impl FnOnce(&mut Enigo) -> enigo::InputResult<()>) -> Result<(), String> {
    ENIGO.with_borrow_mut(|held| {
        let enigo = match held {
            Some(enigo) => enigo,
            None => {
                let enigo = Enigo::new(&Settings::default()).map_err(|e| {
                    tracing::warn!(error = %e, "the mouse and keyboard could not be had");
                    NO_HAND.to_string()
                })?;
                held.insert(enigo)
            }
        };
        work(enigo).map_err(|e| {
            tracing::warn!(error = %e, "an input was refused");
            NO_HAND.to_string()
        })
    })
}

impl Hand {
    pub(super) fn new(app: &AppHandle) -> Self {
        Self(app.clone())
    }

    async fn with_enigo(
        &self,
        work: impl FnOnce(&mut Enigo) -> enigo::InputResult<()> + Send + 'static,
    ) -> Result<(), String> {
        crate::writing::on_main(&self.0, move || with_the_one(work)).await?
    }

    pub(super) async fn shots(&mut self) -> Result<Vec<Shot>, String> {
        off_thread(|| {
            if !may_see() {
                return Err(NO_EYES.to_string());
            }
            let failed = |e: xcap::XCapError| {
                tracing::warn!(error = %e, "the screen could not be pictured");
                NO_EYES.to_string()
            };
            let mut shots = Vec::new();
            for monitor in xcap::Monitor::all().map_err(failed)? {
                let image = monitor.capture_image().map_err(failed)?;
                let (width, height) = (image.width(), image.height());
                let pixels = image.into_raw();
                // Through the raw pixels, so that this crate's `image` need
                // not be the very version `xcap` was built with.
                let image = image::RgbaImage::from_raw(width, height, pixels)
                    .ok_or_else(|| NO_EYES.to_string())?;
                shots.push(Shot {
                    place: Place {
                        x: f64::from(monitor.x().map_err(failed)?),
                        y: f64::from(monitor.y().map_err(failed)?),
                        width: f64::from(monitor.width().map_err(failed)?),
                        height: f64::from(monitor.height().map_err(failed)?),
                    },
                    image,
                });
            }
            Ok(shots)
        })
        .await
    }

    pub(super) async fn take(&mut self) -> Result<bool, String> {
        self.with_enigo(|_| Ok(())).await.map(|()| false)
    }

    pub(super) async fn let_go(&mut self) {}

    pub(super) async fn move_to(&mut self, x: f64, y: f64) -> Result<(), String> {
        let (x, y) = (x.round() as i32, y.round() as i32);
        self.with_enigo(move |e| e.move_mouse(x, y, Coordinate::Abs)).await
    }

    pub(super) async fn button(&mut self, button: MouseButton, down: bool) -> Result<(), String> {
        let button = match button {
            MouseButton::Left => Button::Left,
            MouseButton::Right => Button::Right,
            MouseButton::Middle => Button::Middle,
        };
        self.with_enigo(move |e| e.button(button, way(down))).await
    }

    pub(super) async fn wheel(&mut self, down: i32, right: i32) -> Result<(), String> {
        self.with_enigo(move |e| {
            if down != 0 {
                e.scroll(down, Axis::Vertical)?;
            }
            if right != 0 {
                e.scroll(right, Axis::Horizontal)?;
            }
            Ok(())
        })
        .await
    }

    pub(super) async fn key(&mut self, name: &str, down: bool) -> Result<(), String> {
        let key = key_of(name).ok_or_else(|| format!("There is no key called {name:?}."))?;
        self.with_enigo(move |e| e.key(key, way(down))).await
    }

    pub(super) async fn character(&mut self, c: char) -> Result<(), String> {
        self.with_enigo(move |e| e.text(c.encode_utf8(&mut [0; 4]))).await
    }
}

fn way(down: bool) -> Direction {
    if down { Direction::Press } else { Direction::Release }
}

fn key_of(name: &str) -> Option<Key> {
    Some(match name {
        "ctrl" => Key::Control,
        "shift" => Key::Shift,
        "alt" => Key::Alt,
        "cmd" => Key::Meta,
        "enter" => Key::Return,
        "tab" => Key::Tab,
        "escape" => Key::Escape,
        "space" => Key::Space,
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        "up" => Key::UpArrow,
        "down" => Key::DownArrow,
        "left" => Key::LeftArrow,
        "right" => Key::RightArrow,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        // A Mac has no Insert key, and nothing that answers to one.
        #[cfg(target_os = "windows")]
        "insert" => Key::Insert,
        "f1" => Key::F1,
        "f2" => Key::F2,
        "f3" => Key::F3,
        "f4" => Key::F4,
        "f5" => Key::F5,
        "f6" => Key::F6,
        "f7" => Key::F7,
        "f8" => Key::F8,
        "f9" => Key::F9,
        "f10" => Key::F10,
        "f11" => Key::F11,
        "f12" => Key::F12,
        other => {
            let mut chars = other.chars();
            let (Some(c), None) = (chars.next(), chars.next()) else { return None };
            Key::Unicode(c)
        }
    })
}

/// The window in front, by name: what leave to use an application is given
/// for. Its controls are not asked of assistive technology here yet.
pub(super) async fn front() -> Front {
    off_thread(|| {
        let windows = xcap::Window::all().unwrap_or_default();
        let Some(window) = windows.into_iter().find(|w| w.is_focused().unwrap_or(false)) else {
            return Ok(Front::default());
        };
        // Jatayu's own window is nobody's to be allowed in.
        if window.pid().is_ok_and(|pid| pid == std::process::id()) {
            return Ok(Front::default());
        }
        let said = |s: xcap::XCapResult<String>| s.ok().filter(|s| !s.trim().is_empty());
        Ok(Front { app: said(window.app_name()), title: said(window.title()), ..Front::default() })
    })
    .await
    .unwrap_or_default()
}

pub(super) async fn front_app() -> Option<String> {
    front().await.app
}

pub(super) async fn press(_control: Control) -> Result<(), String> {
    Err("Pressing something by name isn't available on this computer yet: click where it is."
        .into())
}
