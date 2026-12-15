//! A system whose screen cannot be pictured or controlled by an application:
//! a phone.

use jatayu_service::desk::screen::{Control, MouseButton};

use super::{Front, Shot};

const NOT_HERE: &str = "That isn't available on this device.";

pub(super) fn abilities() -> (bool, bool) {
    (false, false)
}

pub(super) struct Hand;

impl Hand {
    pub(super) fn new(_app: &tauri::AppHandle) -> Self {
        Self
    }
    pub(super) async fn shots(&mut self) -> Result<Vec<Shot>, String> {
        Err(NOT_HERE.into())
    }
    pub(super) async fn take(&mut self) -> Result<bool, String> {
        Err(NOT_HERE.into())
    }
    pub(super) async fn let_go(&mut self) {}
    pub(super) async fn move_to(&mut self, _x: f64, _y: f64) -> Result<(), String> {
        Err(NOT_HERE.into())
    }
    pub(super) async fn button(&mut self, _b: MouseButton, _down: bool) -> Result<(), String> {
        Err(NOT_HERE.into())
    }
    pub(super) async fn wheel(&mut self, _down: i32, _right: i32) -> Result<(), String> {
        Err(NOT_HERE.into())
    }
    pub(super) async fn key(&mut self, _name: &str, _down: bool) -> Result<(), String> {
        Err(NOT_HERE.into())
    }
    pub(super) async fn character(&mut self, _c: char) -> Result<(), String> {
        Err(NOT_HERE.into())
    }
}

pub(super) async fn front() -> Front {
    Front::default()
}

pub(super) async fn front_app() -> Option<String> {
    None
}

pub(super) async fn press(_control: Control) -> Result<(), String> {
    Err(NOT_HERE.into())
}

pub(super) fn has_key(_: char) -> bool {
    true
}
