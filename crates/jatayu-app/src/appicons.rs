//! An icon of its own for each app, among the computer's applications or in
//! its Start menu: adding, removing and keeping them up to date.
//!
//! What is on disk is the only record (`jatayu_os::appicon`). The icon starts
//! this program with `--app`, and its window goes by the id the icon is kept
//! under (`windows::identity`), which is how the desktop puts them together.

use std::io;
use std::path::{Path, PathBuf};

use jatayu_os::appicon::{self, AppIcon};
use jatayu_service::error::{CommandError, CommandResult};
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::launch::APP_ARG;
use crate::updates::program_to_start;
use crate::windows::{APPS, identity};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;
#[cfg(not(any(target_os = "linux", windows)))]
mod none;
#[cfg(not(any(target_os = "linux", windows)))]
use none as platform;

/// The apps that can have an icon, each with its `about` line from
/// `ui/src/lib/apps.ts`. Home is Jatayu, and the Assistant's mark is Jatayu's
/// own, so neither is here.
const ABOUT: &[(&str, &str)] = &[
    ("notes", "Ideas, lists and meeting notes, with tags to find them by."),
    ("todo", "What to do next, and the goals and plans behind it."),
    ("calendar", "Your events, with time set aside for what matters."),
    ("library", "Shelves for books, films, recipes, people and anything else you keep track of."),
    ("mail", "Every inbox in one place, sorted so what matters comes first."),
    ("feed", "Sites, newsletters and podcasts you follow."),
    ("money", "Accounts, spending, budgets and subscriptions."),
    ("screentime", "Where your time on screens goes, and limits when you want them."),
    ("files", "Files and photos, in one searchable place."),
    ("health", "Sleep, workouts, meals, medications and lab results."),
    ("practice", "Cards and cases for what you want to get better at."),
    ("journal", "A page for every day."),
];

/// Where this computer puts an app's icon, which the words on the buttons
/// follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
// Each system builds only its own.
#[allow(dead_code)]
pub enum Place {
    Applications,
    StartMenu,
}

/// What the interface draws.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppIcons {
    /// `None` where an app cannot have an icon of its own.
    pub place: Option<Place>,
    pub added: Vec<&'static str>,
    /// Why the last change was not made.
    pub problem: Option<String>,
}

/// Whether the app called `section` may have an icon of its own.
pub fn can_have(section: &str) -> bool {
    ABOUT.iter().any(|(s, _)| *s == section)
}

/// Do `f` with the icon of the app called `section`, started by `program`.
/// `None` for an app that has none, here or anywhere.
fn with_item<T>(section: &str, program: &Path, f: impl FnOnce(&AppIcon) -> T) -> Option<T> {
    let &(section, about) = ABOUT.iter().find(|(s, _)| *s == section)?;
    let &(_, label) = APPS.iter().find(|(s, _)| *s == section)?;
    let icon = platform::icon(section)?;
    let id = identity::id(section);
    let name = format!("Jatayu {label}");
    Some(f(&AppIcon {
        id: &id,
        owner: identity::PREFIX.trim_end_matches('.'),
        section,
        name: &name,
        generic_name: label,
        comment: about,
        keywords: &[label, section, "Jatayu"],
        program,
        args: &[APP_ARG, section],
        icon,
    }))
}

/// Whether there is an icon on disk for `section`.
pub fn has(section: &str) -> bool {
    // What the icon would start makes no difference to whether it is there.
    with_item(section, Path::new(""), appicon::added).unwrap_or(false)
}

fn status(problem: Option<String>) -> AppIcons {
    let added = ABOUT.iter().map(|&(section, _)| section).filter(|section| has(section)).collect();
    AppIcons { place: platform::PLACE, added, problem }
}

#[tauri::command]
pub async fn app_icons() -> CommandResult<AppIcons> {
    Ok(status(None))
}

#[tauri::command]
pub async fn set_app_icon(app: AppHandle, section: String, on: bool) -> CommandResult<AppIcons> {
    if !can_have(&section) {
        return Err(CommandError::new("invalid", format!("{section} can’t have an icon")));
    }
    let program: io::Result<PathBuf> = program_to_start();
    let done = if on {
        program.and_then(|program| {
            with_item(&section, &program, appicon::add)
                .unwrap_or_else(|| Err(io::ErrorKind::Unsupported.into()))
        })
    } else {
        // Removing asks nothing of the program.
        with_item(&section, &program.unwrap_or_default(), appicon::remove).unwrap_or(Ok(()))
    };
    // A window already open becomes the icon's, or Jatayu's again.
    if done.is_ok()
        && let Some(window) = app.get_webview_window(&format!("app-{section}"))
    {
        if on {
            identity::give(&window, &section);
        } else {
            identity::take(&window);
        }
    }
    Ok(status(done.err().map(|e| match e.kind() {
        // Already a sentence saying what to do.
        io::ErrorKind::InvalidInput => e.to_string(),
        _ => format!("This computer didn’t change it: {e}. Try again."),
    })))
}

/// Whether an icon that starts `recorded` is this copy's to write again: its
/// own, or one whose program has gone. Another copy still there keeps its
/// icons, so that a second build does not take over.
fn ours_to_write(recorded: Option<&Path>, program: &Path) -> bool {
    recorded.is_none_or(|recorded| recorded == program || !recorded.exists())
}

/// At start, off the main thread: an icon naming a program that is gone, after
/// a move or a reinstall, or written by an older version with another name or
/// picture, is written again.
pub fn refresh() {
    let Ok(program) = program_to_start() else { return };
    for &(section, _) in ABOUT {
        with_item(section, &program, |item| {
            if appicon::added(item)
                && ours_to_write(appicon::recorded_program(item).as_deref(), &program)
                && !appicon::current(item)
                && let Err(e) = appicon::add(item)
            {
                tracing::warn!(error = %e, section, "an app’s icon could not be brought up to date");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_app_but_home_and_the_assistant_can_have_an_icon() {
        for &(section, _) in APPS {
            let wanted = !matches!(section, "overview" | "assistant");
            assert_eq!(can_have(section), wanted, "{section}");
            if wanted && platform::PLACE.is_some() {
                assert!(platform::icon(section).is_some(), "{section} has no picture");
            }
        }
        assert!(ABOUT.iter().all(|(s, _)| APPS.iter().any(|(app, _)| app == s)));
    }

    #[test]
    fn both_windows_installers_remove_the_shortcut_of_every_app() {
        let msi = include_str!("../windows/app-icons.wxs");
        let nsis = include_str!("../windows/installer-hooks.nsh");
        for (section, _) in ABOUT {
            let (_, label) = APPS.iter().find(|(s, _)| s == section).unwrap();
            assert!(msi.contains(&format!("Name=\"Jatayu {label}.lnk\"")), "MSI: {label}");
            assert!(
                nsis.contains(&format!("JatayuRemoveAppShortcut \"{label}\"")),
                "NSIS: {label}"
            );
        }
    }

    #[test]
    fn another_copy_keeps_its_icons_while_it_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let (ours, other) = (dir.path().join("ours"), dir.path().join("other"));
        std::fs::write(&other, "").unwrap();
        assert!(ours_to_write(Some(&ours), &ours));
        assert!(!ours_to_write(Some(&other), &ours));
        assert!(ours_to_write(Some(&dir.path().join("gone")), &ours));
        assert!(ours_to_write(None, &ours));
    }
}
