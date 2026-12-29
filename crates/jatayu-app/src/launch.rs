//! How Jatayu was started, and what a second start asks of the one running.
//!
//! The program takes a few flags of its own: `--hidden`, from the login item;
//! `--app <section>`, from an app's own icon; and on Linux `--activation`, the
//! desktop's proof that a person pressed something. An address or an item is
//! never taken from there.

use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::login::HIDDEN_ARG;
use crate::state::AppState;
use crate::{machine_config, windowlock, windows};

/// Start on one app: `jatayu-app --app todo`.
pub const APP_ARG: &str = "--app";

/// The desktop's proof that a person pressed something, carried from the
/// process that was started to the one running. Ours alone.
pub const TOKEN_ARG: &str = "--activation";

/// Where an update says that the main window was not showing.
const AFTER_UPDATE: &str = "after-update.json";

/// How long after that a start is still the update's own, in seconds: an
/// installer may take a while.
const UPDATE_TAKES: u64 = 10 * 60;

/// What a start asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Asked {
    pub hidden: bool,
    pub app: Option<&'static str>,
    pub token: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct AfterUpdate {
    /// When, in seconds since 1970.
    hidden_at: Option<u64>,
}

/// Read a command line, less the program's name. An app that is not one of
/// [`windows`]' is ignored, as is a flag with no value.
pub fn parse<S: AsRef<str>>(args: impl IntoIterator<Item = S>) -> Asked {
    let mut asked = Asked::default();
    let mut args = args.into_iter().peekable();
    while let Some(arg) = args.next() {
        let arg = arg.as_ref();
        if arg == HIDDEN_ARG {
            asked.hidden = true;
            continue;
        }
        let (flag, joined) = match arg.split_once('=') {
            Some((flag, value)) => (flag, Some(value.to_string())),
            None => (arg, None),
        };
        if flag != APP_ARG && flag != TOKEN_ARG {
            continue;
        }
        let value = joined
            .or_else(|| {
                args.next_if(|next| !next.as_ref().starts_with("--"))
                    .map(|next| next.as_ref().to_string())
            })
            .filter(|value| !value.is_empty());
        let Some(value) = value else { continue };
        if flag == APP_ARG {
            asked.app = windows::app_named(&value).ok().map(|(section, _)| section);
        } else {
            asked.token = Some(value);
        }
    }
    asked
}

/// How this process was started.
pub fn asked() -> &'static Asked {
    static ASKED: OnceLock<Asked> = OnceLock::new();
    ASKED.get_or_init(|| {
        let args = std::env::args_os().skip(1).map(|arg| arg.to_string_lossy().into_owned());
        let mut asked = parse(args);
        asked.token = asked.token.or_else(|| {
            ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"]
                .iter()
                .find_map(|name| std::env::var(name).ok().filter(|token| !token.is_empty()))
        });
        asked
    })
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// Whether a note written at `updated_at` is about this start.
fn recent(updated_at: Option<u64>, now: u64) -> bool {
    updated_at.is_some_and(|at| now.saturating_sub(at) < UPDATE_TAKES)
}

/// The rule of [`starts_hidden`]. `remote`: the vault last looked at was
/// another computer's, which only the main window can connect to. `updated`:
/// an update of a Jatayu whose main window was not showing.
fn hidden_start(asked: &Asked, remote: bool, updated: bool) -> bool {
    asked.hidden || if asked.app.is_some() { !remote } else { updated }
}

/// Whether the vault last looked at, when this start began, was another
/// computer's. Settled at the first asking, since the main window coming up
/// on one here changes the note.
fn from_another() -> bool {
    static REMOTE: OnceLock<bool> = OnceLock::new();
    *REMOTE.get_or_init(windowlock::last_was_remote)
}

/// Whether this start follows an update of a Jatayu whose main window was not
/// showing. Settled at the first asking.
pub fn after_update() -> bool {
    static UPDATED: OnceLock<bool> = OnceLock::new();
    *UPDATED
        .get_or_init(|| recent(machine_config::load::<AfterUpdate>(AFTER_UPDATE).hidden_at, now()))
}

/// Whether this start shows no main window. Settled at the first asking.
pub fn starts_hidden() -> bool {
    static HIDDEN: OnceLock<bool> = OnceLock::new();
    *HIDDEN.get_or_init(|| hidden_start(asked(), from_another(), after_update()))
}

/// The app this start opens a window on, if any. None when the vault last
/// looked at was another computer's: then the main window opens instead.
pub fn app_to_open() -> Option<&'static str> {
    asked().app.filter(|_| !from_another())
}

/// The app is about to close so that a new version can start: note whether the
/// main window was showing, since an installer passes on nothing of ours.
pub fn updating(app: &AppHandle) {
    keep_after_update((!windows::main_shows(app)).then(now));
}

/// This start has read what [`updating`] wrote, and the next is not to.
pub fn forget_update() {
    // Read before it goes.
    starts_hidden();
    if machine_config::load::<AfterUpdate>(AFTER_UPDATE).hidden_at.is_some() {
        keep_after_update(None);
    }
}

fn keep_after_update(hidden_at: Option<u64>) {
    if let Err(e) = machine_config::save(AFTER_UPDATE, &AfterUpdate { hidden_at }) {
        tracing::warn!(error = %e, "could not note how to start after the update");
    }
}

/// A second start of Jatayu, which the single-instance plugin passes to this
/// one. Only hands over to a task: Windows runs this inside a synchronous
/// window message, where building a window deadlocks.
pub fn second(app: &AppHandle, argv: Vec<String>) {
    let asked = parse(argv.iter().skip(1));
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if app.state::<AppState>().is_going() {
            return;
        }
        match asked.app {
            Some(section) => {
                let how = windows::Open { focus: true, token: asked.token };
                if let Err(e) = windows::open(&app, section, how).await {
                    tracing::warn!(error = %e.message, section, "an app’s window could not open");
                }
            }
            // A second start at sign-in asks for no window.
            None if asked.hidden => {}
            None => windows::front::bring(&app, windows::MAIN, asked.token),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(section: &'static str) -> Asked {
        Asked { app: Some(section), ..Asked::default() }
    }

    #[test]
    fn a_plain_start_asks_for_nothing() {
        assert_eq!(parse::<&str>([]), Asked::default());
        assert_eq!(parse(["--something", "else"]), Asked::default());
    }

    #[test]
    fn the_flags_are_read_either_way() {
        assert_eq!(parse(["--app", "todo"]), app("todo"));
        assert_eq!(parse(["--app=todo"]), app("todo"));
        let all = parse(["--hidden", "--app", "notes", "--activation", "a=b_TIME1"]);
        assert_eq!(
            all,
            Asked { hidden: true, app: Some("notes"), token: Some("a=b_TIME1".into()) }
        );
        assert_eq!(parse(["--activation=xyz"]).token.as_deref(), Some("xyz"));
    }

    #[test]
    fn a_flag_with_no_value_or_no_such_app_is_ignored() {
        assert_eq!(parse(["--app"]), Asked::default());
        assert_eq!(parse(["--app="]), Asked::default());
        assert_eq!(parse(["--app", "settings"]), Asked::default());
        assert_eq!(parse(["--app", "../todo"]), Asked::default());
        assert_eq!(parse(["--activation"]), Asked::default());
        assert!(parse(["--app", "--hidden"]).hidden, "the next flag is not swallowed");
    }

    #[test]
    fn what_shows_no_main_window() {
        let plain = Asked::default();
        let hidden = Asked { hidden: true, ..Asked::default() };
        assert!(!hidden_start(&plain, false, false));
        assert!(hidden_start(&hidden, true, false));
        assert!(hidden_start(&app("todo"), false, false));
        assert!(!hidden_start(&app("todo"), true, false), "connected to from the main one");
        assert!(!hidden_start(&app("todo"), true, true), "or nothing would show");
        assert!(hidden_start(&plain, false, true));
    }

    #[test]
    fn an_updates_note_is_about_the_start_soon_after() {
        assert!(!recent(None, 100));
        assert!(recent(Some(100), 160));
        assert!(!recent(Some(100), 100 + UPDATE_TAKES));
    }
}
