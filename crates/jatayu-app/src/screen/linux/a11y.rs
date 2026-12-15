//! The named controls of the window in front, over AT-SPI.
//!
//! Applications tell assistive technology what is in their windows -- "Save",
//! a button; "Search", a text field -- on a bus of its own whose address the
//! session bus gives out. Reading that is more reliable than guessing at a
//! picture, and pressing through it needs no pointer, so a control that is
//! named can be pressed even where the mouse cannot go. The tree is only
//! exposed when the session says assistive technology is on, so that is
//! asked for (and the screen reader flag, which changes how applications
//! behave, is left alone).
//!
//! Walking a tree is a call per node and some applications have thousands,
//! so the walk is bounded in nodes, depth, time and concurrency, and gives
//! back what it has found when any runs out. Nothing here fails: "no
//! controls" is an answer, and the picture still stands.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use futures_util::stream::{self, StreamExt};
use jatayu_service::desk::screen::Control;
use serde::de::DeserializeOwned;
use zbus::Connection;
use zbus::zvariant::{DynamicType, OwnedObjectPath, OwnedValue, Type, Value};

use crate::screen::Front;

/// The most controls listed, so that a busy window is not a wall of text.
const MAX_CONTROLS: usize = 60;
/// The most nodes looked at in one window, and how deep.
const MAX_NODES: usize = 600;
/// (GTK 4 puts a header bar's buttons about twenty down.)
const MAX_DEPTH: usize = 40;
/// How many nodes are asked about at once.
const WIDTH: usize = 12;
/// How long one question may take, and the whole walk.
const CALL_WITHIN: Duration = Duration::from_millis(300);
const WALK_WITHIN: Duration = Duration::from_millis(1200);
/// The longest name listed, in characters.
const MAX_NAME: usize = 80;

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const ROOT_PATH: &str = "/org/a11y/atspi/accessible/root";

// Roles and states, from `atspi-constants.h`.
const ROLE_CHECK_BOX: u32 = 7;
const ROLE_CHECK_MENU_ITEM: u32 = 8;
const ROLE_COMBO_BOX: u32 = 11;
const ROLE_LIST_ITEM: u32 = 32;
const ROLE_MENU_ITEM: u32 = 35;
const ROLE_PAGE_TAB: u32 = 37;
const ROLE_PASSWORD_TEXT: u32 = 40;
const ROLE_PUSH_BUTTON: u32 = 43;
const ROLE_RADIO_BUTTON: u32 = 44;
const ROLE_RADIO_MENU_ITEM: u32 = 45;
const ROLE_TEXT: u32 = 61;
const ROLE_TOGGLE_BUTTON: u32 = 62;
const ROLE_ENTRY: u32 = 79;
const ROLE_LINK: u32 = 88;
const ROLE_SWITCH: u32 = 130;

const STATE_ACTIVE: u32 = 1;
const STATE_DEFUNCT: u32 = 6;
const STATE_EDITABLE: u32 = 7;
const STATE_ENABLED: u32 = 8;
const STATE_SENSITIVE: u32 = 24;
const STATE_SHOWING: u32 = 25;
const STATE_VISIBLE: u32 = 30;

/// Whether `bit` is set in an AT-SPI state set, which is a bit set sent as
/// 32-bit words, the lowest states in the first.
fn has_state(words: &[u32], bit: u32) -> bool {
    words.get((bit / 32) as usize).is_some_and(|w| w >> (bit % 32) & 1 == 1)
}

/// What a role is called to the model, when it is one worth listing and in
/// the state to be used: shown, visible and not greyed out.
fn control_role(role: u32, states: &[u32]) -> Option<&'static str> {
    if !(has_state(states, STATE_SHOWING) && has_state(states, STATE_VISIBLE))
        || !(has_state(states, STATE_ENABLED) || has_state(states, STATE_SENSITIVE))
    {
        return None;
    }
    Some(match role {
        ROLE_PUSH_BUTTON => "button",
        ROLE_TOGGLE_BUTTON | ROLE_SWITCH => "toggle button",
        ROLE_CHECK_BOX => "check box",
        ROLE_RADIO_BUTTON => "radio button",
        ROLE_LINK => "link",
        ROLE_MENU_ITEM | ROLE_CHECK_MENU_ITEM | ROLE_RADIO_MENU_ITEM => "menu item",
        ROLE_PAGE_TAB => "page tab",
        ROLE_ENTRY => "text field",
        // A plain text object is a label as often as a field.
        ROLE_TEXT if has_state(states, STATE_EDITABLE) => "text field",
        ROLE_COMBO_BOX => "combo box",
        ROLE_LIST_ITEM => "list item",
        // Passwords are never read out or offered.
        ROLE_PASSWORD_TEXT => return None,
        _ => return None,
    })
}

/// A name as one short line.
fn tidy(name: &str) -> String {
    let line = name.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().take(MAX_NAME).collect::<String>().trim_end().to_string()
}

/// Something on the accessibility bus: who has it, and where.
#[derive(Debug, Clone)]
struct Ref {
    bus: String,
    path: OwnedObjectPath,
}

/// A control, and where it is.
struct Found {
    control: Control,
    at: Ref,
}

/// Ask `r` one question, `None` if it could not be asked in time.
async fn ask<R>(
    conn: &Connection,
    r: &Ref,
    interface: &str,
    method: &str,
    body: &(impl serde::Serialize + DynamicType),
    within: Duration,
) -> Option<R>
where
    R: DeserializeOwned + Type,
{
    let call =
        conn.call_method(Some(r.bus.as_str()), r.path.as_str(), Some(interface), method, body);
    let reply = tokio::time::timeout(within, call).await.ok()?.ok()?;
    reply.body().deserialize::<R>().ok()
}

async fn property<R: TryFrom<OwnedValue>>(
    conn: &Connection,
    r: &Ref,
    interface: &str,
    name: &str,
    within: Duration,
) -> Option<R> {
    let value: OwnedValue =
        ask(conn, r, "org.freedesktop.DBus.Properties", "Get", &(interface, name), within).await?;
    R::try_from(value).ok()
}

async fn children(conn: &Connection, r: &Ref, within: Duration) -> Vec<Ref> {
    let list: Option<Vec<(String, OwnedObjectPath)>> =
        ask(conn, r, ACCESSIBLE, "GetChildren", &(), within).await;
    list.unwrap_or_default().into_iter().map(|(bus, path)| Ref { bus, path }).collect()
}

async fn role_of(conn: &Connection, r: &Ref, within: Duration) -> Option<u32> {
    ask(conn, r, ACCESSIBLE, "GetRole", &(), within).await
}

async fn states_of(conn: &Connection, r: &Ref, within: Duration) -> Option<Vec<u32>> {
    ask(conn, r, ACCESSIBLE, "GetState", &(), within).await
}

async fn name_of(conn: &Connection, r: &Ref, within: Duration) -> Option<String> {
    property(conn, r, ACCESSIBLE, "Name", within).await
}

/// The bus the toolkits publish their trees on, with the session told that
/// assistive technology is wanted. `None` when there is no such bus.
async fn connect() -> Option<Connection> {
    let attempt = async {
        let session = Connection::session().await.ok()?;
        let reply = session
            .call_method(
                Some("org.a11y.Bus"),
                "/org/a11y/bus",
                Some("org.a11y.Bus"),
                "GetAddress",
                &(),
            )
            .await
            .ok()?;
        let address: String = reply.body().deserialize().ok()?;
        let enabled = session
            .call_method(
                Some("org.a11y.Bus"),
                "/org/a11y/bus",
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &("org.a11y.Status", "IsEnabled"),
            )
            .await
            .ok()
            .and_then(|m| m.body().deserialize::<OwnedValue>().ok())
            .and_then(|v| bool::try_from(v).ok());
        if enabled == Some(false) {
            let set = session
                .call_method(
                    Some("org.a11y.Bus"),
                    "/org/a11y/bus",
                    Some("org.freedesktop.DBus.Properties"),
                    "Set",
                    &("org.a11y.Status", "IsEnabled", Value::from(true)),
                )
                .await;
            if let Err(e) = set {
                tracing::debug!(error = %e, "could not turn on accessibility");
            }
        }
        zbus::connection::Builder::address(address.as_str()).ok()?.build().await.ok()
    };
    tokio::time::timeout(Duration::from_millis(500), attempt).await.unwrap_or_default()
}

/// The process behind a bus name, so that our own windows can be skipped.
async fn pid_of(conn: &Connection, bus: &str) -> Option<u32> {
    let about = (bus,);
    let call = conn.call_method(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        Some("org.freedesktop.DBus"),
        "GetConnectionUnixProcessID",
        &about,
    );
    let reply = tokio::time::timeout(CALL_WITHIN, call).await.ok()?.ok()?;
    reply.body().deserialize::<u32>().ok()
}

/// Whether a process is this one, or one of this application's others: the
/// panel is a process of its own on Wayland.
fn is_ours(pid: u32) -> bool {
    pid == std::process::id()
        || std::env::current_exe()
            .is_ok_and(|own| std::fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|e| e == own))
}

/// The window with the keyboard, and the application it belongs to: the
/// first of any application but this one whose window says it is active.
async fn active_window(conn: &Connection) -> Option<(Ref, Ref)> {
    let registry = Ref {
        bus: "org.a11y.atspi.Registry".into(),
        path: OwnedObjectPath::try_from(ROOT_PATH).ok()?,
    };
    let apps = children(conn, &registry, CALL_WITHIN).await;
    let mut found = Box::pin(
        stream::iter(apps)
            .map(|app| async move {
                if pid_of(conn, &app.bus).await.is_some_and(is_ours) {
                    return None;
                }
                let windows = children(conn, &app, CALL_WITHIN).await;
                let states = futures_util::future::join_all(
                    windows.iter().take(30).map(|w| states_of(conn, w, CALL_WITHIN)),
                )
                .await;
                let at = states
                    .iter()
                    .position(|s| s.as_deref().is_some_and(|s| has_state(s, STATE_ACTIVE)))?;
                Some((app, windows.into_iter().nth(at)?))
            })
            .buffer_unordered(8)
            .filter_map(|found| async move { found }),
    );
    found.next().await
}

/// What was learned of one node.
struct Looked {
    control: Option<Control>,
    children: Vec<Ref>,
}

async fn look_at(conn: &Connection, node: Ref, deadline: Instant) -> Looked {
    let within = CALL_WITHIN.min(deadline.saturating_duration_since(Instant::now()));
    let (role, states, kids) = tokio::join!(
        role_of(conn, &node, within),
        states_of(conn, &node, within),
        children(conn, &node, within)
    );
    let states = states.unwrap_or_default();
    // A node that is gone, or is not on the screen, has nothing on it that
    // can be used; so neither has anything below it.
    if has_state(&states, STATE_DEFUNCT)
        || (!states.is_empty() && !has_state(&states, STATE_SHOWING))
    {
        return Looked { control: None, children: Vec::new() };
    }
    let mut control = None;
    if let Some(label) = role.and_then(|r| control_role(r, &states)) {
        let within = CALL_WITHIN.min(deadline.saturating_duration_since(Instant::now()));
        let name = name_of(conn, &node, within).await.map(|n| tidy(&n)).unwrap_or_default();
        if !name.is_empty() {
            control = Some(Control { name, role: label.to_string() });
        }
    }
    Looked { control, children: kids }
}

/// Every control of `window` that could be found in time, in reading order
/// as far as a breadth-first walk has one. Duplicates are not removed.
async fn walk(conn: &Connection, window: Ref, deadline: Instant) -> Vec<Found> {
    let mut found = Vec::new();
    let mut level = vec![window];
    let mut seen = 0;
    for _ in 0..=MAX_DEPTH {
        if level.is_empty() || seen >= MAX_NODES || Instant::now() >= deadline {
            break;
        }
        level.truncate(MAX_NODES - seen);
        seen += level.len();
        let looked: Vec<(Ref, Looked)> = stream::iter(level)
            .map(|node| async move {
                let looked = look_at(conn, node.clone(), deadline).await;
                (node, looked)
            })
            .buffered(WIDTH)
            .collect()
            .await;
        level = Vec::new();
        for (node, looked) in looked {
            if let Some(control) = looked.control {
                found.push(Found { control, at: node });
            }
            level.extend(looked.children);
        }
    }
    found
}

/// The application and window with the keyboard, and what can be pressed in
/// it. Empty on any failure.
pub(in crate::screen) async fn front() -> Front {
    let deadline = Instant::now() + WALK_WITHIN;
    let Some(conn) = connect().await else { return Front::default() };
    let Some((app, window)) = active_window(&conn).await else { return Front::default() };
    let within = CALL_WITHIN.min(deadline.saturating_duration_since(Instant::now()));
    let (app_name, title) =
        tokio::join!(name_of(&conn, &app, within), name_of(&conn, &window, within));
    let mut listed = HashSet::new();
    let controls = walk(&conn, window, deadline)
        .await
        .into_iter()
        .map(|f| f.control)
        .filter(|c| listed.insert((c.name.clone(), c.role.clone())))
        .take(MAX_CONTROLS)
        .collect();
    let said = |s: Option<String>| s.map(|s| tidy(&s)).filter(|s| !s.is_empty());
    Front { app: said(app_name), title: said(title), controls }
}

/// The application with the keyboard, named as [`front`] names it, without
/// going through its window. `None` too when it is Jatayu.
pub(in crate::screen) async fn front_app() -> Option<String> {
    let conn = connect().await?;
    let (app, _) = active_window(&conn).await?;
    name_of(&conn, &app, CALL_WITHIN).await.map(|n| tidy(&n)).filter(|n| !n.is_empty())
}

/// Press `control` of the window in front: put the keyboard in a text field,
/// do the default action of anything else.
pub(in crate::screen) async fn press(control: Control) -> Result<(), String> {
    let nothing = || {
        format!("There is nothing called \u{201c}{}\u{201d} in the window in front.", control.name)
    };
    let conn = connect().await.ok_or_else(nothing)?;
    let (_, window) = active_window(&conn).await.ok_or_else(nothing)?;
    let mut matches: Vec<Found> = walk(&conn, window, Instant::now() + WALK_WITHIN)
        .await
        .into_iter()
        .filter(|f| f.control.name == control.name && f.control.role == control.role)
        .collect();
    if matches.len() > 1 {
        return Err(format!(
            "Several controls in the window in front are called \u{201c}{}\u{201d}. Click where \
             the one wanted is instead.",
            control.name
        ));
    }
    let found = matches.pop().ok_or_else(nothing)?;
    let refused = || {
        format!(
            "\u{201c}{}\u{201d} did not respond to being pressed. Click where it is instead.",
            control.name
        )
    };
    let pressed: Option<bool> = if control.role == "text field" {
        ask(
            &conn,
            &found.at,
            "org.a11y.atspi.Component",
            "GrabFocus",
            &(),
            Duration::from_millis(1500),
        )
        .await
    } else {
        ask(
            &conn,
            &found.at,
            "org.a11y.atspi.Action",
            "DoAction",
            &(0i32,),
            Duration::from_millis(1500),
        )
        .await
    };
    match pressed {
        Some(true) => Ok(()),
        Some(false) => Err(refused()),
        None => {
            tracing::debug!(name = %control.name, "the press was not answered");
            Err(refused())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A state set with `bits` set, as two words.
    fn set(bits: &[u32]) -> Vec<u32> {
        let mut words = vec![0u32; 2];
        for b in bits {
            words[(b / 32) as usize] |= 1 << (b % 32);
        }
        words
    }

    const USABLE: &[u32] = &[STATE_SHOWING, STATE_VISIBLE, STATE_ENABLED];

    #[test]
    fn states_are_bits_of_words() {
        let s = set(&[STATE_ACTIVE, STATE_VISIBLE]);
        assert!(has_state(&s, STATE_ACTIVE));
        assert!(has_state(&s, STATE_VISIBLE));
        assert!(!has_state(&s, STATE_SHOWING));
        assert!(!has_state(&[], STATE_ACTIVE));
        assert!(!has_state(&s, 200));
    }

    #[test]
    fn usable_controls_are_named_by_role() {
        let s = set(USABLE);
        assert_eq!(control_role(ROLE_PUSH_BUTTON, &s), Some("button"));
        assert_eq!(control_role(ROLE_RADIO_MENU_ITEM, &s), Some("menu item"));
        assert_eq!(control_role(ROLE_ENTRY, &s), Some("text field"));
        assert_eq!(control_role(ROLE_LINK, &s), Some("link"));
        assert_eq!(control_role(29, &s), None, "labels are not controls");
        assert_eq!(control_role(ROLE_PASSWORD_TEXT, &s), None);
    }

    #[test]
    fn plain_text_is_a_field_only_when_editable() {
        assert_eq!(control_role(ROLE_TEXT, &set(USABLE)), None);
        let editable = set(&[STATE_SHOWING, STATE_VISIBLE, STATE_SENSITIVE, STATE_EDITABLE]);
        assert_eq!(control_role(ROLE_TEXT, &editable), Some("text field"));
    }

    #[test]
    fn hidden_or_greyed_out_controls_are_not_listed() {
        assert_eq!(control_role(ROLE_PUSH_BUTTON, &set(&[STATE_VISIBLE, STATE_ENABLED])), None);
        assert_eq!(control_role(ROLE_PUSH_BUTTON, &set(&[STATE_SHOWING, STATE_VISIBLE])), None);
    }

    #[test]
    fn names_are_one_short_line() {
        assert_eq!(tidy("  Save \n as\t… "), "Save as …");
        assert_eq!(tidy("   "), "");
        assert_eq!(tidy(&"x".repeat(200)).chars().count(), MAX_NAME);
    }
}
