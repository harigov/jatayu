//! Tests that keep the places that name the shell's commands in step.
//!
//! Which commands a window may invoke is decided by Tauri's access list, and
//! that list is spread over places that nothing at compile time ties
//! together:
//!
//! * `invoke_handler` in `src/desktop.rs`, which registers the commands -- and
//!   in `src/mobile.rs`, which registers the phone's, a few of them its own;
//!   `build.rs` declares both lists to Tauri, so its access list applies to
//!   the commands at all, reading them as these tests do
//!   (`handler_list.rs`);
//! * the capability files in `capabilities/`, which grant each declared
//!   command to the windows that need it;
//! * and `guard::NARROW_WINDOWS`, which says which *service* commands a narrow
//!   window may run through the one command, `call`, that reaches them.
//!
//! A command registered but not granted is refused for the window that needs
//! it. That shows up as a line in a webview's console and as a button that
//! does nothing, which is a poor way to learn that somebody forgot a line of
//! JSON. A command granted to a window whose page never calls it is the opposite mistake and a
//! quiet one: the narrow windows exist to be narrow.
//!
//! There is no code here, only tests, and the module is compiled for tests
//! alone. The pages are read as text rather than parsed: a command named in
//! quotes in a page is a command that page calls, and the test says which
//! window and which command when that stops being true in either direction.

#[path = "handler_list.rs"]
mod handler_list;

use std::collections::BTreeSet;

use jatayu_service::command;
use serde_json::Value;

use crate::guard::narrow_window_calls;
use crate::overlay::POPUPS;

const DESKTOP_RS: &str = include_str!("desktop.rs");
const MOBILE_RS: &str = include_str!("mobile.rs");

const DEFAULT_CAPABILITY: &str = include_str!("../capabilities/default.json");
const MAIN_CAPABILITY: &str = include_str!("../capabilities/main.json");
const WRITING_CAPABILITY: &str = include_str!("../capabilities/writing.json");
const VOICE_TYPING_CAPABILITY: &str = include_str!("../capabilities/voice-typing.json");
const PANEL_CAPABILITY: &str = include_str!("../capabilities/panel.json");

const WRITING_PAGE: &str = include_str!("../../../ui/src/writing/WritingPopup.svelte");
const VOICE_TYPING_PAGE: &str = include_str!("../../../ui/src/voicetyping/VoiceTypingPill.svelte");
/// The panel's page names its commands in one file, the rest of it being
/// components that call that file.
const PANEL_PAGE: &str = include_str!("../../../ui/src/panel/panel.ts");

/// What the main window alone is granted: whatever sets up, opens, connects to
/// or replaces the vault, and the main page saying it has started.
const MAIN_ALONE: &[&str] = &[
    "create_vault",
    "open_vault",
    "switch_vault",
    "restore_backup",
    "cancel_restore",
    "connect_remote",
    "connect_remote_login",
    "enroll_remote",
    "recover_remote",
    "reconnect_remote",
    "disconnect_remote",
    "forget_remote",
    "page_ready",
];

/// The narrow windows, which are the floating ones: label, capability file,
/// and the page that runs in it.
fn narrow_windows() -> Vec<(&'static str, &'static str, &'static str)> {
    POPUPS
        .iter()
        .map(|popup| {
            let (capability, page) = match popup.label {
                crate::writing::LABEL => (WRITING_CAPABILITY, WRITING_PAGE),
                crate::voicetyping::pill::LABEL => (VOICE_TYPING_CAPABILITY, VOICE_TYPING_PAGE),
                crate::panel::window::LABEL => (PANEL_CAPABILITY, PANEL_PAGE),
                other => panic!("{other} has no capability file and page named here"),
            };
            (popup.label, capability, page)
        })
        .collect()
}

/// The permission Tauri generates for a command.
fn allow(command: &str) -> String {
    format!("allow-{}", command.replace('_', "-"))
}

/// What the desktop's `invoke_handler`, in `desktop.rs`, registers.
fn registered() -> Vec<String> {
    handler_list::handler(DESKTOP_RS, "desktop.rs")
}

/// What the phone's `invoke_handler`, in `mobile.rs`, registers that the
/// desktop's does not.
fn registered_by_the_phone_alone() -> Vec<String> {
    handler_list::phone_alone(DESKTOP_RS, MOBILE_RS)
}

/// A capability file's windows and the application commands it grants, as the
/// command names behind its `allow-*` permissions.
fn capability(json: &str) -> (Vec<String>, BTreeSet<String>) {
    let file: Value = serde_json::from_str(json).expect("a capability file is JSON");
    let windows = file["windows"]
        .as_array()
        .expect("a capability names its windows")
        .iter()
        .map(|w| w.as_str().expect("a window is a label").to_string())
        .collect();
    let granted = file["permissions"]
        .as_array()
        .expect("a capability lists permissions")
        .iter()
        .filter_map(Value::as_str)
        .filter(|p| p.starts_with("allow-"))
        .map(str::to_string)
        .collect();
    (windows, granted)
}

fn set(names: impl IntoIterator<Item = String>) -> BTreeSet<String> {
    names.into_iter().collect()
}

#[test]
fn desktop_rs_registers_each_command_once() {
    let registered = registered();
    assert!(registered.len() > 50, "read only {} commands from desktop.rs", registered.len());
    assert_eq!(set(registered.clone()).len(), registered.len(), "desktop.rs names a command twice");
}

#[test]
fn mobile_rs_registers_each_command_of_the_phones_own_once() {
    let phone = registered_by_the_phone_alone();
    assert!(!phone.is_empty(), "read no command of the phone's own from mobile.rs");
    assert_eq!(set(phone.clone()).len(), phone.len(), "mobile.rs names a command twice");
}

#[test]
fn the_main_window_and_the_app_windows_are_granted_every_command() {
    let (windows, granted) = capability(DEFAULT_CAPABILITY);
    assert_eq!(windows, [crate::windows::MAIN, "app-*"]);
    let (main, main_alone) = capability(MAIN_CAPABILITY);
    assert_eq!(main, [crate::windows::MAIN]);
    // The phone's one window is the main window, so its own commands are
    // granted here too.
    let every: BTreeSet<_> =
        registered().iter().chain(&registered_by_the_phone_alone()).map(|c| allow(c)).collect();
    let twice: Vec<_> = granted.intersection(&main_alone).collect();
    assert!(twice.is_empty(), "default.json and main.json both grant {twice:?}");
    let granted: BTreeSet<_> = granted.union(&main_alone).cloned().collect();
    let missing: Vec<_> = every.difference(&granted).collect();
    let unknown: Vec<_> = granted.difference(&every).collect();
    assert!(
        missing.is_empty() && unknown.is_empty(),
        "default.json and main.json are missing {missing:?}, and grant {unknown:?}, \
         which no command has"
    );
}

#[test]
fn an_app_window_is_granted_nothing_that_sets_up_opens_or_replaces_the_vault() {
    let alone = set(MAIN_ALONE.iter().map(|c| allow(c)));
    assert_eq!(capability(MAIN_CAPABILITY).1, alone);
    // Every other file that reaches an app window, which today is the one.
    let (_, shared) = capability(DEFAULT_CAPABILITY);
    let given: Vec<_> = shared.intersection(&alone).collect();
    assert!(given.is_empty(), "default.json, which app windows have, grants {given:?}");
}

#[test]
fn the_glob_for_app_windows_matches_the_label_they_are_given() {
    assert!(crate::windows::is_app_window("app-todo"));
    assert!(!crate::windows::is_app_window("writing"));
    assert!(DEFAULT_CAPABILITY.contains("\"app-*\""));
}

#[test]
fn no_other_window_is_in_two_capability_files() {
    let mut seen = Vec::new();
    for json in [DEFAULT_CAPABILITY, WRITING_CAPABILITY, VOICE_TYPING_CAPABILITY, PANEL_CAPABILITY]
    {
        seen.extend(capability(json).0);
    }
    // main.json is left out: it adds to what default.json gives the main window.
    assert_eq!(capability(MAIN_CAPABILITY).0, [crate::windows::MAIN]);
    assert_eq!(
        set(seen.clone()).len(),
        seen.len(),
        "a window is in two capability files: {seen:?}"
    );
    for (label, json, _) in narrow_windows() {
        assert_eq!(capability(json).0, [label], "the capability for {label} names other windows");
    }
}

#[test]
fn each_narrow_window_is_granted_the_commands_its_page_names_and_no_others() {
    let registered = registered();
    for (label, json, page) in narrow_windows() {
        let named = set(registered
            .iter()
            .filter(|c| page.contains(&format!("'{c}'")) || page.contains(&format!("\"{c}\"")))
            .map(|c| allow(c)));
        let (_, granted) = capability(json);
        // Voice typing's window is only a paste helper now, whose page draws
        // nothing and calls nothing; every other page names at least one
        // command, and reading none means the wrong file was read.
        if label != crate::voicetyping::pill::LABEL {
            assert!(!named.is_empty(), "read no command from the {label} window's page");
        }
        assert_eq!(
            granted, named,
            "the {label} window's capability and the commands its page names have come apart"
        );
    }
}

#[test]
fn a_narrow_window_is_granted_call_exactly_when_it_may_call_something() {
    for (label, json, _) in narrow_windows() {
        let (_, granted) = capability(json);
        assert_eq!(
            granted.contains("allow-call"),
            !narrow_window_calls(label).is_empty(),
            "{label}: the grant of `call` and the list of what it may call disagree"
        );
    }
}

#[test]
fn each_narrow_window_may_call_the_service_commands_its_page_calls_and_no_others() {
    for (label, _, page) in narrow_windows() {
        // `call` is invoked as `invoke('call', { name: 'rewrite_selection', ... })`.
        let mut called = BTreeSet::new();
        let mut rest = page;
        while let Some(at) = rest.find("name: '") {
            rest = &rest[at + "name: '".len()..];
            called.insert(rest[..rest.find('\'').unwrap()].to_string());
        }
        let allowed: BTreeSet<String> =
            narrow_window_calls(label).iter().map(|n| n.to_string()).collect();
        assert_eq!(allowed, called, "{label}: guard::NARROW_WINDOWS and its page disagree");
        for name in &allowed {
            assert!(
                command::find(name).is_some(),
                "{label} may call {name}, which is not a command"
            );
        }
    }
}
