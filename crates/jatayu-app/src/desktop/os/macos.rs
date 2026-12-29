//! macOS: the Dock.

use std::sync::{Mutex, PoisonError};

use tauri::{AppHandle, Manager, RunEvent, WebviewWindow, WindowEvent};

use crate::windows;

mod dock;

/// The windows that have had the keyboard, the main one and those of the apps,
/// the latest last.
static USED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Nothing runs before logging on a Mac.
pub(super) fn before_logging() {}

/// The Dock's menu, added once the application has launched; which window was
/// last in use; and a click on the Dock icon, or opening the app again.
///
/// macOS hands the running instance a reopen rather than starting a second
/// one, so the single-instance callback never hears of it, and without this a
/// hidden main window -- which closing it does now, see the close handler in
/// `desktop_window_event` -- would only come back from the menu bar. See
/// [`raise`] for which window it brings.
pub(super) fn on_run_event(app: &AppHandle, event: &RunEvent) {
    match event {
        RunEvent::Ready => dock::install(app),
        RunEvent::WindowEvent { label, event: WindowEvent::Focused(true), .. }
            if label == windows::MAIN || windows::is_app_window(label) =>
        {
            let mut used = USED.lock().unwrap_or_else(PoisonError::into_inner);
            used.retain(|l| l != label);
            used.push(label.clone());
        }
        RunEvent::Reopen { .. } => reopen(app),
        _ => {}
    }
}

fn reopen(app: &AppHandle) {
    // A minimised window is not visible to AppKit, and is still one that is
    // open: the click is to have it back, the main one too if it was the last
    // in use.
    let main_showing =
        app.get_webview_window(windows::MAIN).is_none_or(|w| w.is_visible().unwrap_or(true));
    let open: Vec<String> = app
        .webview_windows()
        .into_iter()
        // One that is saving before it goes is not to be brought forward.
        .filter(|(label, _)| {
            label == windows::MAIN
                || label.strip_prefix("app-").is_some_and(|section| windows::is_open(app, section))
        })
        .filter(|(_, window)| shows(window))
        .map(|(label, _)| label)
        .collect();
    let used = USED.lock().unwrap_or_else(PoisonError::into_inner).clone();
    match raise(main_showing, &open, &used) {
        Raise::Nothing => {}
        Raise::Window(label) => windows::front::bring(app, label, None),
    }
}

/// AppKit calls a minimised window not visible.
pub(super) fn shows(window: &WebviewWindow) -> bool {
    window.is_visible().unwrap_or(true) || window.is_minimized().unwrap_or(false)
}

/// What a click on the Dock icon brings forward.
#[derive(Debug, PartialEq, Eq)]
enum Raise<'a> {
    /// The main window shows already, and macOS sees to it.
    Nothing,
    /// The window with this label.
    Window(&'a str),
}

/// The window last in use of `open`, those showing or minimised, in any order;
/// the main one when there is none. `used` are those that have had the
/// keyboard, the latest last.
fn raise<'a>(main_showing: bool, open: &'a [String], used: &[String]) -> Raise<'a> {
    if main_showing {
        return Raise::Nothing;
    }
    used.iter()
        .rev()
        .find_map(|last| open.iter().find(|label| *label == last))
        // One opened at startup may never have had the keyboard.
        .or_else(|| open.iter().min())
        .map_or(Raise::Window(windows::MAIN), |label| Raise::Window(label))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(of: &[&str]) -> Vec<String> {
        of.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn a_click_on_the_dock_brings_the_window_last_in_use() {
        let open = labels(&["app-todo", "app-mail"]);
        let used = labels(&["app-mail", "app-todo", "app-notes"]);
        assert_eq!(raise(false, &open, &used), Raise::Window("app-todo"), "notes has closed");
        assert_eq!(raise(false, &open, &[]), Raise::Window("app-mail"), "none used yet");
        assert_eq!(raise(false, &[], &used), Raise::Window(windows::MAIN));
        assert_eq!(raise(true, &open, &used), Raise::Nothing);
        // The main one minimised, not hidden, is one of them.
        let open = labels(&["app-todo", windows::MAIN]);
        let used = labels(&["app-todo", windows::MAIN]);
        assert_eq!(raise(false, &open, &used), Raise::Window(windows::MAIN));
    }
}
