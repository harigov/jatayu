//! An app in a window of its own.
//!
//! The todo list beside the editor you are writing in, the notes next to a
//! call: one app of the window's, opened again by itself in a second window,
//! while the main window goes on showing every app as it always did.
//!
//! A second window is a second webview, with its own copy of the interface
//! and its own stores, talking to the same service over the same commands as
//! the main window does -- the interface finds out which app it is pinned to
//! from its window's label (`app-todo`), see `ui/src/lib/appwindow.ts`. What
//! keeps the two in step is what already kept a phone and a laptop in step:
//! every write is announced, and a window reloads what somebody else
//! changed. That is why a window here calls with [`Ctx::window`] rather than
//! [`Ctx::local`]: the main window drops `local` changes as its own, so a
//! task added here has to be stamped as somebody else's to reach it.
//!
//! The same holds for a vault on another computer. Each call names its window
//! to the server (the shell sends `ctx_for`'s origin as a header, and the
//! server stamps the write `"<device>#<window>"`), the server's stream sends
//! that back to this shell, and `remote::localize_origin` turns it into the
//! window's own name -- so the windows hear one another's writes exactly as
//! they do on a vault in this process. What does not carry over is the
//! windows themselves: whenever this shell starts looking at a different
//! vault -- connecting, disconnecting, opening, creating -- every app window
//! is closed first, after saving (`commands::desktop::close_app_windows`), so
//! none is left drawing the old vault's stores.
//!
//! What stays the main window's alone: the tray, the badge, posting
//! notifications, the palette's hotkey, meeting offers, Settings. Each is one
//! thing per process, and two webviews each pushing a tray menu or posting the
//! same notification is two of it. A window here hands over anything that is
//! not its own app -- see [`show_in_main`] -- and, where it can say which, the
//! thing in it to open: a mail thread, a note (see [`OpenItem`]). It goes to
//! that app's own window if one is open, and to the main window otherwise; a
//! link never opens a window. The panel's cards hand things over the same way
//! ([`open_item`]), as does a click on a notification, and a call rings in one
//! window ([`ring_window`]).
//!
//! Closing one of these closes it, never the application: it saves first,
//! through the same handshake as the main window's, and nothing is locked
//! or hidden. Closing the main window hides it when it can ([`main_hides`]:
//! with the tray up, with one of these open, or with work to do and the hotkey
//! to come back by), and these stay. Closing the last of these quits only when
//! nothing else is left to reach Jatayu by ([`quits_after_last`]). When the
//! application quits -- from the tray, or because closing the main window had
//! to -- these close too, after they have saved; see
//! `commands::desktop::furniture::ready_to_close`.
//!
//! An app that has an icon of its own on this computer is, to the desktop, an
//! application of its own ([`identity`]); the icon starts straight into its
//! window (`launch`).

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use jatayu_service::ctx::Ctx;
use jatayu_service::error::{CommandError, CommandResult};
use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window,
    WindowEvent,
};

use crate::state::AppState;
use crate::tray::Tray;
use crate::{SAVE_AND_CLOSE, appicons};

pub mod front;
pub mod identity;
pub mod keep;
mod places;

/// Every app window's label starts with this, and nothing else's does.
const PREFIX: &str = "app-";

/// The main window's label, from `tauri.conf.json`.
pub(crate) use crate::MAIN_WINDOW as MAIN;

/// Asks a window to show an app, or Settings. Its other half is
/// `onShowInMain` in `ui/src/lib/api.ts`.
pub const SHOW_IN_MAIN_EVENT: &str = "jatayu://show-in-main";

/// The apps a window may be opened on, with the name its title bar gives it.
///
/// The interface's `APP_ORDER` in `ui/src/lib/apps.ts`, copied rather than
/// trusted: a label -- and so a window -- is never made from whatever string
/// arrived.
pub(crate) const APPS: &[(&str, &str)] = &[
    ("overview", "Home"),
    ("notes", "Notes"),
    ("todo", "Tasks"),
    ("calendar", "Calendar"),
    ("library", "Library"),
    ("mail", "Mail"),
    ("feed", "Feed"),
    ("money", "Money"),
    ("screentime", "Screen time"),
    ("files", "Files"),
    ("health", "Health"),
    ("practice", "Practice"),
    ("assistant", "Assistant"),
    ("journal", "Journal"),
];

/// The app called `section`, with its name -- or a refusal, for a name
/// that is not one.
pub(crate) fn app_named(section: &str) -> CommandResult<(&'static str, &'static str)> {
    APPS.iter()
        .find(|(s, _)| *s == section)
        .copied()
        .ok_or_else(|| CommandError::new("invalid", format!("there is no app called {section}")))
}

/// Is this one of the windows opened on a single app?
pub fn is_app_window(label: &str) -> bool {
    label.starts_with(PREFIX)
}

/// Who a call from the window labelled `label` comes from. See the module
/// doc for why it is not always [`Ctx::local`].
pub fn ctx_for(label: &str) -> Ctx {
    if is_app_window(label) { Ctx::window(label) } else { Ctx::local() }
}

/// The app windows that have been asked to save and close and have not gone
/// yet, by label.
///
/// One flag per window rather than `AppState`'s one for the main window: a
/// second close while the first is still saving is somebody who does not
/// want to wait, and is let through -- for that window, not for every other.
#[derive(Default)]
pub struct AppWindows {
    closing: Mutex<HashSet<String>>,
    /// Those of them the person is closing: not the ones asked to by
    /// [`close_all`].
    by_hand: Mutex<HashSet<String>>,
    /// The main page runs, and has asked to start.
    began: AtomicBool,
    /// The main page has said it has started.
    ready: AtomicBool,
}

impl AppWindows {
    fn begin_closing(&self, label: &str) -> bool {
        self.closing.lock().unwrap().insert(label.to_string())
    }

    /// The window has gone. Whether it was closed by hand.
    fn closed(&self, label: &str) -> bool {
        self.closing.lock().unwrap().remove(label);
        self.by_hand.lock().unwrap().remove(label)
    }

    fn is_closing(&self, label: &str) -> bool {
        self.closing.lock().unwrap().contains(label)
    }
}

/// Open `section` in a window of its own, or bring forward the one already
/// showing it.
#[tauri::command]
pub async fn open_app_window(app: AppHandle, section: String) -> CommandResult<()> {
    open(&app, &section, Open { focus: true, token: None }).await
}

/// How [`open`] is to leave the keyboard.
pub(crate) struct Open {
    /// Whether the window takes it. A window opened again at startup does not,
    /// and one already open is then left alone.
    pub focus: bool,
    /// The desktop's proof of a press, where there was one. See `front`.
    pub token: Option<String>,
}

/// [`open_app_window`], for whoever else opens one.
pub(crate) async fn open(app: &AppHandle, section: &str, how: Open) -> CommandResult<()> {
    let (section, name) = app_named(section)?;
    let label = format!("{PREFIX}{section}");
    // One that was closed a moment ago may still be saving, and is going
    // whatever happens next: bringing it forward would show a window about to
    // vanish. Its replacement waits for it, which is never longer than the
    // close's own grace.
    if app.state::<AppWindows>().is_closing(&label) {
        let deadline =
            tokio::time::Instant::now() + crate::CLOSE_GRACE + Duration::from_millis(500);
        while app.get_webview_window(&label).is_some() && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
    if app.get_webview_window(&label).is_some() {
        if how.focus {
            front::bring(app, &label, how.token);
        }
        return Ok(());
    }

    // Where it was last time, if there was one: see `keep`.
    let put = keep::place_for(app, &label).await;
    // The main window's settings, less the ones that are about being the
    // main window: no centring over it, and a size for one app rather than
    // for an app bar, a sidebar and an app. Not a smaller minimum than the
    // main window's, though: every app's layout was made to fit that, and
    // without an app bar beside it there is only a little more room.
    let builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("index.html".into()))
        .title(format!("Jatayu {name}"))
        .inner_size(960.0, 720.0)
        .min_inner_size(720.0, 520.0)
        .resizable(true)
        .focused(how.focus)
        // Shown once the desktop has been told what it is. Where there is
        // nothing to tell it, one that is not to take the keyboard is built
        // showing: on a Mac, showing it afterwards gives it the keyboard.
        .visible(!how.focus && !identity::TOLD)
        // The main window's `dragDropEnabled: false`: a picture dropped on a
        // message is the interface's to take, not the webview's to open.
        .disable_drag_drop_handler()
        .on_navigation(crate::navigation::guard(crate::navigation::dev_url(app)))
        .on_new_window(crate::navigation::new_window(app.clone(), &label));
    // Framed as the main window is. See `frame`.
    let builder = crate::frame::frame(keep::build(builder, put.as_ref(), app));
    let window = crate::webview_locks::window(builder)
        .build()
        .map_err(|e| CommandError::new("window_failed", e.to_string()))?;
    if appicons::has(section) {
        identity::give(&window, section);
    }
    if how.focus {
        front::bring(app, &label, how.token);
    } else if identity::TOLD {
        let _ = window.show();
    }
    keep::built(app, &window, put.as_ref());
    keep::opened(app, section);
    Ok(())
}

/// What [`SHOW_IN_MAIN_EVENT`] carries: an app to switch to, or a tab of
/// Settings to open, and perhaps a thing in that app to open. The interface
/// checks the tab against its own list, and looks the thing up itself.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ShowInMain {
    section: Option<&'static str>,
    settings: Option<String>,
    /// A part of that tab to open at ("access" in Web search), passed through.
    part: Option<String>,
    /// The title of a section there to scroll to, passed through.
    heading: Option<String>,
    /// The thing to open in the app, where there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    open: Option<OpenItem>,
}

/// One thing to open in the main window: a mail thread (`kind: "thread"`), a
/// note, a task, an event, by its id. Passed through to the interface, which
/// opens it if it can find it and otherwise shows its app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenItem {
    pub kind: String,
    pub id: String,
}

/// The app a thing of `kind` is opened in: mail for a thread, and so on. A
/// kind that is not one of those but is an app's own name is that app; any
/// other is no app, and the main window stays on what it shows.
fn section_for(kind: &str) -> Option<&'static str> {
    match kind {
        "thread" => Some("mail"),
        "note" => Some("notes"),
        "task" => Some("todo"),
        "event" => Some("calendar"),
        "entry" => Some("journal"),
        other => app_named(other).ok().map(|(section, _)| section),
    }
}

/// Show `section`, or Settings at the tab named `settings` -- and, with
/// `open`, a thing in it: in that app's own window if it is open, else in the
/// main one. See [`label_for`].
///
/// What a window of one app does with anything that is not that app: a
/// link to an event from a task, "Go to Mail" from the palette, the key for
/// Settings. It cannot show them itself without becoming a second main
/// window, so it hands them over. With `open` and no `section`, the app is
/// the one the thing is opened in. `main` asks for the main window whatever
/// else is open.
#[tauri::command]
pub async fn show_in_main(
    app: AppHandle,
    section: Option<String>,
    settings: Option<String>,
    part: Option<String>,
    heading: Option<String>,
    open: Option<OpenItem>,
    main: Option<bool>,
) -> CommandResult<()> {
    let section = match section {
        Some(asked) => Some(app_named(&asked)?.0),
        None => open.as_ref().and_then(|item| section_for(&item.kind)),
    };
    raise(&app, ShowInMain { section, settings, part, heading, open }, main.unwrap_or(false))
}

/// Bring a window forward with the thing of `kind` (`thread`, `note`, `task`,
/// `event`) called `id` open in its app: what "Open" does on a card on the
/// panel, which has no interface of its own to open anything in.
pub fn open_item(app: &AppHandle, kind: &str, id: &str) -> CommandResult<()> {
    raise(
        app,
        ShowInMain {
            section: section_for(kind),
            settings: None,
            part: None,
            heading: None,
            open: Some(OpenItem { kind: kind.to_string(), id: id.to_string() }),
        },
        false,
    )
}

/// Bring a window forward showing the app called `section`: what
/// [`show_in_main`] does for a window of one app, for the assistant opening
/// "Mail" or "Files" for somebody at this computer (`crate::desk`).
///
/// A refusal for a name that is not one of [`APPS`], so what the model
/// supplies is checked here and not trusted.
pub fn show_section(app: &AppHandle, section: &str) -> CommandResult<()> {
    let (section, _) = app_named(section)?;
    raise(
        app,
        ShowInMain {
            section: Some(section),
            settings: None,
            part: None,
            heading: None,
            open: None,
        },
        false,
    )
}

/// The window that shows something of the app `section`: that app's own if
/// `open` says it has one, else the main one. `main` is when only the main one
/// will do.
fn label_for(section: Option<&str>, main: bool, open: impl Fn(&str) -> bool) -> String {
    match section {
        Some(section) if !main && open(section) => format!("{PREFIX}{section}"),
        _ => MAIN.to_string(),
    }
}

/// [`label_for`] with the windows there are.
pub fn window_for(app: &AppHandle, section: Option<&str>) -> String {
    label_for(section, false, |section| is_open(app, section))
}

/// The two halves of showing something in a window: lift it, and tell its
/// interface what to switch to. Settings is the main window's alone.
fn raise(app: &AppHandle, show: ShowInMain, main: bool) -> CommandResult<()> {
    let settings = show.settings.is_some() || show.part.is_some() || show.heading.is_some();
    let label = label_for(show.section, main || settings, |section| is_open(app, section));
    front::bring(app, &label, None);
    app.emit_to(label.as_str(), SHOW_IN_MAIN_EVENT, show)
        .map_err(|e| CommandError::new("internal", e.to_string()))
}

/// Is one of Jatayu's own windows, the main one or an app's, as `what` asks?
/// The popups over other applications are not Jatayu to look at.
fn any_window(app: &AppHandle, what: impl Fn(&WebviewWindow) -> bool) -> bool {
    app.webview_windows()
        .iter()
        .any(|(label, window)| (label.as_str() == MAIN || is_app_window(label)) && what(window))
}

/// Whether one of Jatayu's windows is in front and has the keyboard.
pub fn any_focused(app: &AppHandle) -> bool {
    any_window(app, |w| w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false))
}

/// Whether one of Jatayu's windows is where it can be seen.
pub fn any_seen(app: &AppHandle) -> bool {
    any_window(app, |w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
}

/// How near the person a window is, the nearest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Near {
    /// It has the keyboard.
    InUse,
    Showing,
    Minimised,
}

/// The window a call rings in, of the main one (`main`, unless it is hidden)
/// and those of the apps: the nearest, the main one of two as near. With none
/// but a hidden main one, that.
fn rings_in<'a>(main: Option<Near>, apps: &[(&'a str, Near)]) -> &'a str {
    let nearest = apps.iter().map(|&(label, near)| (near, label)).min();
    match nearest {
        Some((near, label)) if main.is_none_or(|main| near < main) => label,
        _ => MAIN,
    }
}

/// [`rings_in`] with the windows there are.
pub fn ring_window(app: &AppHandle) -> String {
    let near = |window: &WebviewWindow| {
        if window.is_minimized().unwrap_or(false) || !window.is_visible().unwrap_or(false) {
            Near::Minimised
        } else if window.is_focused().unwrap_or(false) {
            Near::InUse
        } else {
            Near::Showing
        }
    };
    let state = app.state::<AppWindows>();
    let windows = app.webview_windows();
    let main = windows.get(MAIN).filter(|window| crate::desktop::shows(window)).map(near);
    let apps: Vec<(&str, Near)> = windows
        .iter()
        .filter(|(label, _)| is_app_window(label) && !state.is_closing(label))
        .map(|(label, window)| (label.as_str(), near(window)))
        .collect();
    rings_in(main, &apps).to_string()
}

/// Whether one of these is open, and not on its way out.
pub fn any_open(app: &AppHandle) -> bool {
    let windows = app.state::<AppWindows>();
    app.webview_windows().keys().any(|label| is_app_window(label) && !windows.is_closing(label))
}

/// Whether the app called `section` has its window open, and not on its way
/// out.
pub fn is_open(app: &AppHandle, section: &str) -> bool {
    let label = format!("{PREFIX}{section}");
    app.get_webview_window(&label).is_some() && !app.state::<AppWindows>().is_closing(&label)
}

/// A page has asked to start. The main one works, then, however long it goes
/// on to wait for the keychain. See `login::settle`.
pub fn page_began(window: &Window) {
    if window.label() == MAIN {
        window.state::<AppWindows>().began.store(true, Ordering::SeqCst);
    }
}

pub fn page_has_begun(app: &AppHandle) -> bool {
    app.state::<AppWindows>().began.load(Ordering::SeqCst)
}

/// The main page has started, whatever screen it shows.
#[tauri::command]
pub async fn page_ready(window: tauri::Window) -> CommandResult<()> {
    if window.label() == MAIN {
        window.state::<AppWindows>().ready.store(true, Ordering::SeqCst);
        // By now the page has opened the vault, or found it locked.
        let app = window.app_handle().clone();
        tauri::async_runtime::spawn(async move { keep::reopen_after_update(&app).await });
    }
    Ok(())
}

pub fn page_is_ready(app: &AppHandle) -> bool {
    app.state::<AppWindows>().ready.load(Ordering::SeqCst)
}

/// The windows with the interface in them that can answer: the main one once
/// its page has started, and those of the apps.
pub fn with_pages(app: &AppHandle) -> impl Iterator<Item = String> + use<> {
    let main = page_is_ready(app);
    let open = app.webview_windows().into_keys();
    open.filter(move |label| is_app_window(label) || (main && label == MAIN))
}

/// Whether closing the main window hides it, so long as nobody has said to
/// quit: the tray icon is up, where Quit is; one of the app windows is open; or
/// there is work that needs no window and the hotkey is a way back to it.
pub fn main_hides(quitting: bool, tray: bool, app_open: bool, resident: bool) -> bool {
    !quitting && (tray || app_open || resident)
}

/// Whether the person closing an app window leaves nothing to reach Jatayu by,
/// so that it is to quit: no other app window, the main one hidden, no tray
/// icon, and no work to stay for. Not while it is already going.
fn quits_after_last(
    going: bool,
    main_hidden: bool,
    others: bool,
    tray: bool,
    resident: bool,
) -> bool {
    !going && main_hidden && !others && !tray && !resident
}

/// Whether the main window is on screen or minimised, and not hidden.
pub fn main_shows(app: &AppHandle) -> bool {
    app.get_webview_window(MAIN).is_some_and(|window| crate::desktop::shows(&window))
}

/// The app window `label`, closed by hand, has gone: see [`quits_after_last`].
fn gone(app: &AppHandle, label: &str) {
    let main_hidden = app.get_webview_window(MAIN).is_some() && !main_shows(app);
    let others = app.webview_windows().keys().any(|l| is_app_window(l) && l != label);
    let state = app.state::<AppState>();
    let quits = quits_after_last(
        state.is_going(),
        main_hidden,
        others,
        app.state::<Tray>().is_showing(),
        crate::hotkey::is_registered(app) && state.stays_resident(),
    );
    if quits {
        // Said now: `keep::closed_by_hand` would take the quit for one that
        // closed it, and open it again next time.
        keep::closed(app, label);
        crate::tray::quit(app);
    }
}

/// An app window's own events: the save before it closes, and forgetting it
/// once it has.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let Some(windows) = window.try_state::<AppWindows>() else { return };
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            if windows.begin_closing(window.label()) {
                api.prevent_close();
                windows.by_hand.lock().unwrap().insert(window.label().to_string());
                keep::closed_by_hand(window.app_handle(), window.label());
                ask_to_close(window);
            }
        }
        WindowEvent::Destroyed => {
            let by_hand = windows.closed(window.label());
            if by_hand {
                gone(window.app_handle(), window.label());
            }
        }
        _ => {}
    }
}

/// Ask every app window to save and close: the application is quitting, and
/// opens them again next time, or is about to look at a vault on another
/// computer, and does not (`commands::desktop::close_app_windows`).
pub fn close_all(app: &AppHandle) {
    let Some(windows) = app.try_state::<AppWindows>() else { return };
    for (label, window) in app.webview_windows() {
        if is_app_window(&label) && windows.begin_closing(&label) {
            ask_to_close(&window.as_ref().window());
        }
    }
}

/// The main window's half of the handshake, for one of these: ask the
/// interface to write what it holds and close itself, and close it anyway if
/// it has not after `CLOSE_GRACE` -- a wedged interface must not leave a
/// window that will not shut.
fn ask_to_close(window: &Window) {
    // To this window alone. The interface listens on its own window -- see
    // `onSaveAndClose` -- so the main window does not hear it and close too.
    let _ = window.emit_to(window.label(), SAVE_AND_CLOSE, ());
    // This window, not whichever has its label in three seconds: one closed
    // and opened again in that time is a new window, and is not to go.
    let window = window.clone();
    std::thread::spawn(move || {
        std::thread::sleep(crate::CLOSE_GRACE);
        let _ = window.destroy();
    });
}

/// Destroy what is left of the app windows, unasked: the main window has
/// gone, and the application with it.
pub fn destroy_all(app: &AppHandle) {
    for (label, window) in app.webview_windows() {
        if is_app_window(&label) {
            let _ = window.destroy();
        }
    }
}

/// Wait, a little, for the app windows to finish closing.
///
/// What the main window's close does before it locks the vault: each app
/// window is writing out what was typed in it, and dropping the key under
/// those writes would lose them. Bounded, because a wedged window is closed
/// on its own timer anyway and quitting must not wait on it.
pub async fn settle(app: &AppHandle, at_most: Duration) {
    let deadline = tokio::time::Instant::now() + at_most;
    while app.webview_windows().keys().any(|label| is_app_window(label))
        && tokio::time::Instant::now() < deadline
    {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_app_window_calls_as_a_window_of_its_own() {
        assert_eq!(ctx_for("app-todo").caller.origin(), Some("window:app-todo"));
        assert_eq!(ctx_for(MAIN).caller.origin(), Some("local"));
        // Writing help's popup calls as the process, as it always has.
        assert_eq!(ctx_for(crate::writing::LABEL).caller.origin(), Some("local"));
    }

    /// The assistant is told these are the apps it can show
    /// (`jatayu_service::desk::SECTIONS`); every one has to be one this
    /// file can raise, or "open Health" would be a promise the shell breaks.
    #[test]
    fn every_section_the_assistant_may_show_is_an_app() {
        for section in jatayu_service::desk::SECTIONS {
            assert!(app_named(section).is_ok(), "{section}");
        }
        assert!(app_named("settings").is_err());
    }

    #[test]
    fn each_kind_of_thing_opens_in_its_app() {
        assert_eq!(section_for("thread"), Some("mail"));
        assert_eq!(section_for("note"), Some("notes"));
        assert_eq!(section_for("task"), Some("todo"));
        assert_eq!(section_for("event"), Some("calendar"));
        assert_eq!(section_for("entry"), Some("journal"));
        assert_eq!(section_for("files"), Some("files"), "an app's own name is that app");
        assert_eq!(section_for("settings"), None);
        assert_eq!(section_for(""), None);
        for kind in ["thread", "note", "task", "event", "entry"] {
            let section = section_for(kind).unwrap();
            assert!(app_named(section).is_ok(), "{kind} opens in {section}, which is no app");
        }
    }

    #[test]
    fn what_is_shown_goes_to_the_apps_own_window_if_it_is_open() {
        let open = |section: &str| section == "mail";
        assert_eq!(label_for(Some("mail"), false, open), "app-mail");
        assert_eq!(label_for(Some("todo"), false, open), MAIN, "never opens one");
        assert_eq!(label_for(Some("mail"), true, open), MAIN, "asked of the main one");
        assert_eq!(label_for(None, false, open), MAIN);
    }

    #[test]
    fn a_call_rings_in_one_window() {
        use Near::{InUse, Minimised, Showing};
        let apps = [("app-mail", Minimised), ("app-notes", Showing), ("app-todo", InUse)];
        assert_eq!(rings_in(Some(Showing), &apps), "app-todo", "the main one is behind it");
        assert_eq!(rings_in(None, &apps), "app-todo", "the one in use");
        assert_eq!(rings_in(None, &apps[..2]), "app-notes", "not one that is minimised");
        assert_eq!(rings_in(Some(Showing), &apps[..2]), MAIN);
        assert_eq!(rings_in(Some(Minimised), &apps[..2]), "app-notes");
        assert_eq!(rings_in(Some(Minimised), &apps[..1]), MAIN);
        assert_eq!(rings_in(None, &apps[..1]), "app-mail", "it can be had back");
        assert_eq!(rings_in(None, &[]), MAIN);
    }

    #[test]
    fn what_the_main_window_is_told_to_open_uses_the_names_it_reads() {
        let show = ShowInMain {
            section: Some("mail"),
            settings: None,
            part: None,
            heading: None,
            open: Some(OpenItem { kind: "thread".into(), id: "t-1".into() }),
        };
        let json = serde_json::to_value(&show).unwrap();
        assert_eq!(json["section"], "mail");
        assert_eq!(json["open"], serde_json::json!({ "kind": "thread", "id": "t-1" }));
        let nothing = ShowInMain {
            section: Some("todo"),
            settings: None,
            part: None,
            heading: None,
            open: None,
        };
        let json = serde_json::to_value(&nothing).unwrap();
        assert!(json.get("open").is_none(), "absent, not null");
        assert!(json.get("section").is_some(), "the others are as they always were");
        let read: OpenItem =
            serde_json::from_value(serde_json::json!({ "kind": "note", "id": "n" })).unwrap();
        assert_eq!(read, OpenItem { kind: "note".into(), id: "n".into() });
    }

    #[test]
    fn what_keeps_a_closed_main_window_hidden() {
        assert!(main_hides(false, true, false, false));
        assert!(main_hides(false, false, true, false));
        assert!(main_hides(false, false, false, true));
        assert!(!main_hides(false, false, false, false));
        assert!(!main_hides(true, true, true, true), "Quit does not hide");
    }

    #[test]
    fn the_last_app_window_quits_only_with_nothing_left_to_reach_jatayu_by() {
        assert!(quits_after_last(false, true, false, false, false));
        assert!(!quits_after_last(true, true, false, false, false), "already going");
        assert!(!quits_after_last(false, false, false, false, false), "the main one shows");
        assert!(!quits_after_last(false, true, true, false, false), "another is open");
        assert!(!quits_after_last(false, true, false, true, false), "the tray has Quit");
        assert!(!quits_after_last(false, true, false, false, true), "work to stay for");
    }

    #[test]
    fn every_app_makes_an_app_window_label() {
        for (section, _) in APPS {
            assert!(is_app_window(&format!("{PREFIX}{section}")));
        }
        assert!(!is_app_window(MAIN));
        assert!(!is_app_window(crate::writing::LABEL));
    }
}
