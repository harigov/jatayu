//! Putting the windows back: the main one, and every app that was open in a
//! window of its own, where they were when the app last ran.
//!
//! Kept in `windows.json`, on this computer and not in the vault: monitors are
//! this computer's. [`super::places`] is what is in it and where that puts a
//! window; this file watches the windows, writes it, and reads it back.
//!
//! *Written* a moment after a window is moved, resized or loses the focus,
//! and as one closes -- not on the way out, so that a crash forgets nothing.
//! An app's window closed by the person is no longer open, and one that goes
//! because the app is quitting (or updating itself) still is: that is the
//! whole difference between [`closed`] and [`leaving`].
//!
//! *Read* as each window is built, the main one at startup, and the apps' once
//! the vault is open ([`reopen_app_windows`]), so that starting the app is one
//! lock screen and not five. After an update of a Jatayu whose main window was
//! not showing, they do not wait for it to be seen ([`reopen_after_update`]).
//!
//! # Who knows where a window is
//!
//! The window itself, on Windows, a Mac and X11. Under Wayland a program is
//! told its windows' sizes and nothing else, by design, and cannot move them:
//! there GNOME's Shell is asked, through the extension that already reports
//! screen time (`extensions/gnome`). Without it, and on any other Wayland
//! desktop, windows come back at the size they had and the desktop decides
//! where. Which of these it is is `keep/{linux,macos,other}.rs`'s to say.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use jatayu_service::error::CommandResult;
use tauri::{AppHandle, Manager, WebviewWindow, WebviewWindowBuilder, Window, WindowEvent};

use super::places::{Bounds, Kept, Monitors, Put, Seen, Strays};
use super::{MAIN, Open, PREFIX, app_named, is_app_window};
use crate::machine_config;
use crate::state::AppState;
use crate::windowlock::{self, WindowLock};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod other;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
use other as platform;

const FILE: &str = "windows.json";

/// How long after a window stirs it is looked at: long enough for a drag to be
/// a few looks rather than hundreds, and for a window being maximised to say
/// so.
const SETTLE: Duration = Duration::from_millis(600);

/// How far apart the windows of an app that is told to quit are closed.
const TOGETHER: Duration = Duration::from_secs(1);

/// What the desktop said when asked.
struct Look {
    monitors: Monitors,
    /// The frame of each window it could speak for, by label.
    frames: HashMap<String, Bounds>,
}

/// What is known of the windows, for the life of the process.
pub struct Keeper {
    kept: Mutex<Kept>,
    /// The windows whose places are the desktop's doing. Only held with `kept`
    /// held already.
    strays: Mutex<Strays>,
    /// A look has been arranged and not yet taken.
    due: AtomicBool,
    /// The apps' windows have been opened again, which is done once: a lock
    /// and an unlock later is not another start.
    reopened: AtomicBool,
    /// Held from a start that showed nothing until the main window is first
    /// brought up.
    unseen: Mutex<Option<Unseen>>,
}

/// What waits for the main window to be seen.
#[derive(Default)]
struct Unseen {
    /// Where the desktop is to put it: GNOME gives up on a window that does
    /// not appear within seconds of asking.
    put: Option<Put>,
    /// The apps to open in windows of their own.
    apps: Option<Vec<String>>,
}

impl Default for Keeper {
    fn default() -> Self {
        Keeper {
            kept: Mutex::new(machine_config::load(FILE)),
            strays: Mutex::default(),
            due: AtomicBool::new(false),
            reopened: AtomicBool::new(false),
            unseen: Mutex::new(crate::launch::starts_hidden().then(Unseen::default)),
        }
    }
}

impl Keeper {
    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn unseen(&self) -> MutexGuard<'_, Option<Unseen>> {
        self.unseen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Change what is kept, and write it down if `change` says it did. Under
    /// the lock, so that two changes are written in the order they were made.
    fn change(&self, change: impl FnOnce(&mut Kept) -> bool) {
        let mut kept = self.kept();
        if change(&mut kept)
            && let Err(e) = machine_config::save(FILE, &*kept)
        {
            tracing::warn!(error = %e, "where the windows are could not be kept");
        }
    }
}

/// Is this one of the windows whose place is kept?
fn is_kept(label: &str) -> bool {
    label == MAIN || is_app_window(label)
}

/// Where the window `label` goes, if it has been open before.
pub async fn place_for(app: &AppHandle, label: &str) -> Option<Put> {
    // Nothing to ask the desktop about a window never seen.
    if !app.state::<Keeper>().kept().places.contains_key(label) {
        return None;
    }
    let monitors = platform::look(app).await.monitors;
    app.state::<Keeper>().kept().put(label, &monitors)
}

/// The size and, where a program may say, the place to build a window with.
pub fn build<'a, M: Manager<tauri::Wry>>(
    builder: WebviewWindowBuilder<'a, tauri::Wry, M>,
    put: Option<&Put>,
    app: &AppHandle,
) -> WebviewWindowBuilder<'a, tauri::Wry, M> {
    let Some(put) = put else { return builder };
    let builder = builder.inner_size(put.width, put.height);
    match put.at.filter(|_| platform::places_itself(app)) {
        Some((x, y)) => builder.position(f64::from(x) / put.scale, f64::from(y) / put.scale),
        None => builder,
    }
}

/// Whether [`build`] places the window for `put`, so that it is not to be
/// centred as well.
pub fn places(put: Option<&Put>, app: &AppHandle) -> bool {
    put.is_some_and(|put| put.at.is_some()) && platform::places_itself(app)
}

/// The rest of putting a window back, once it is built.
pub fn built(app: &AppHandle, window: &WebviewWindow, put: Option<&Put>) {
    let Some(put) = put.copied() else { return };
    if places(Some(&put), app) {
        // Again, exactly: the builder takes logical pixels, which on Windows
        // say two different places on two monitors of different scales.
        if let Some(at) = put.at {
            platform::set_position(window, at);
        }
        if put.maximized {
            let _ = window.maximize();
        }
        return;
    }
    let (app, window) = (app.clone(), window.clone());
    tauri::async_runtime::spawn(async move {
        let title = window.title().unwrap_or_default();
        if !platform::ask_to_place(&app, &title, &put).await && put.maximized {
            let _ = window.maximize();
        }
    });
}

/// [`built`] for the main window of a start that shows nothing. Where the
/// desktop does the placing it is asked once the window is there to be placed.
pub fn built_hidden(app: &AppHandle, window: &WebviewWindow, put: Option<&Put>) {
    if places(put, app) {
        built(app, window, put);
    } else if let Some(unseen) = app.state::<Keeper>().unseen().as_mut() {
        unseen.put = put.copied();
    }
}

/// The main window has been brought up for the first time since a start that
/// showed nothing: what waited for it is done now.
fn first_seen(app: &AppHandle) {
    let Some(unseen) = app.state::<Keeper>().unseen().take() else { return };
    if let Some(window) = app.get_webview_window(MAIN) {
        built(app, &window, unseen.put.as_ref());
    }
    let Some(apps) = unseen.apps else { return };
    // Locked meanwhile: the page asks again once it is unlocked.
    let locked = app
        .state::<AppState>()
        .local_service()
        .is_some_and(|service| !service.get().is_some_and(|vault| vault.is_unlocked()));
    if !locked {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let _ = reopen_app_windows(app, apps).await;
        });
    }
}

/// A window's events, for what they say about where it is.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if window.label() == MAIN && matches!(event, WindowEvent::Focused(true)) {
        first_seen(window.app_handle());
    }
    if is_kept(window.label())
        && matches!(
            event,
            WindowEvent::Moved(_)
                | WindowEvent::Resized(_)
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::Focused(_)
        )
    {
        look_soon(window.app_handle());
    }
}

/// Look at the windows shortly, however many times this is said meanwhile.
fn look_soon(app: &AppHandle) {
    if app.state::<Keeper>().due.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SETTLE).await;
        app.state::<Keeper>().due.store(false, Ordering::SeqCst);
        look(&app).await;
    });
}

/// Once a minute: where a window is moved without its program being told.
pub fn tick(app: &AppHandle) {
    if !platform::hears_moves(app) {
        look_soon(app);
    }
}

/// See where the windows are now, and write it down.
async fn look(app: &AppHandle) {
    let look = platform::look(app).await;
    let windows = app.webview_windows();
    let mut seen = Vec::new();
    for (label, window) in &windows {
        if is_kept(label)
            && let Some(now) = see(window, look.frames.get(label).copied())
        {
            seen.push((label, now));
        }
    }
    let keeper = app.state::<Keeper>();
    keeper.change(|kept| {
        let mut strays = keeper.strays.lock().unwrap_or_else(PoisonError::into_inner);
        strays.keep_only(|label| windows.contains_key(label));
        let mut news = false;
        for (label, now) in seen {
            if !strays.has(kept, label, &now, &look.monitors) {
                news |= kept.saw(label, now, &look.monitors);
            }
        }
        news
    });
}

/// The window as it is now, unless how it is now is not how it would be put
/// back: hidden, minimised (which Windows does by moving it far off every
/// monitor) or filling the screen.
fn see(window: &WebviewWindow, frame: Option<Bounds>) -> Option<Seen> {
    let showing = window.is_visible().ok()?
        && !window.is_minimized().ok()?
        && !window.is_fullscreen().ok()?;
    if !showing {
        return None;
    }
    let size = window.inner_size().ok().filter(|size| size.width > 0 && size.height > 0)?;
    let size = size.to_logical::<f64>(window.scale_factor().ok()?);
    Some(Seen {
        frame,
        width: size.width,
        height: size.height,
        maximized: window.is_maximized().ok()?,
    })
}

/// An app was opened in a window of its own.
pub fn opened(app: &AppHandle, section: &str) {
    app.state::<Keeper>().change(|kept| kept.set_open(section, true));
}

/// The person is closing the app window `label`, and it is not opened again
/// next time -- unless this is one of several closing at once and the app is
/// going too, as when "Quit" in a dock closes every window in whatever order
/// it likes. So a moment passes first; an app that quits in it forgets nothing.
pub fn closed_by_hand(app: &AppHandle, label: &str) {
    leaving(app);
    let (app, label) = (app.clone(), label.to_string());
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(TOGETHER).await;
        let going = app.state::<AppState>().is_going();
        // Opened again meanwhile, it is open.
        let back = app.webview_windows().contains_key(&label)
            && !app.state::<super::AppWindows>().is_closing(&label);
        if !going && !back {
            closed(&app, &label);
        }
    });
}

/// The app window `label` is not to be opened again: the person closed it, or
/// this shell is about to look at another vault. Where it was is kept, for the
/// next time it is opened.
pub fn closed(app: &AppHandle, label: &str) {
    if let Some(section) = label.strip_prefix(PREFIX) {
        app.state::<Keeper>().change(|kept| kept.set_open(section, false));
    }
}

/// A window is about to go: a last look, while the interface saves.
pub fn leaving(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move { look(&app).await });
}

/// Whether the windows of last time are wanted back now, though no main window
/// shows: an update closed them. Not for a vault on another computer, which
/// only the main window connects to.
fn at_once() -> bool {
    crate::launch::after_update() && !windowlock::last_was_remote()
}

/// Open again what an update closed, without waiting for the main window to be
/// seen, or for its vault to be unlocked: each opens on its lock screen. Asked
/// once the main page has started. Under the windows' lock they wait, as ever.
pub(super) async fn reopen_after_update(app: &AppHandle) {
    if !at_once() {
        return;
    }
    let state = app.state::<AppState>();
    if windowlock::is_locked(&state, &app.state::<WindowLock>()).await {
        return;
    }
    let keeper = app.state::<Keeper>();
    if keeper.reopened.swap(true, Ordering::SeqCst) {
        return;
    }
    let open = keeper.kept().open.clone();
    for section in open {
        if app_named(&section).is_ok()
            && let Err(e) = super::open(app, &section, Open { focus: false, token: None }).await
        {
            tracing::warn!(error = %e.message, section, "an app’s window could not be opened again");
        }
    }
}

/// Open the apps that had a window of their own when the app last ran, and
/// are among `apps`: the ones the interface can show, an app switched off
/// since staying shut. Asked by the main window once the vault is open; every
/// time but the first that goes ahead does nothing. After a start that showed
/// no window, they wait for the main one to be brought up, unless an update
/// is why it shows none.
#[tauri::command]
pub async fn reopen_app_windows(app: AppHandle, apps: Vec<String>) -> CommandResult<()> {
    let keeper = app.state::<Keeper>();
    if !at_once()
        && let Some(unseen) = keeper.unseen().as_mut()
    {
        unseen.apps = Some(apps);
        return Ok(());
    }
    // Under the windows' lock they wait, and the page asks again once it is
    // lifted.
    let state = app.state::<AppState>();
    if windowlock::is_locked(&state, &app.state::<WindowLock>()).await {
        return Ok(());
    }
    // The person has the main window up with a vault open in it, and here is
    // where that is seen for one that opened without a password typed.
    if !state.is_remote() {
        windowlock::looked_at(false);
    }
    if keeper.reopened.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let open = keeper.kept().open.clone();
    for section in open {
        if app_named(&section).is_err() || !apps.contains(&section) {
            keeper.change(|kept| kept.set_open(&section, false));
        } else if let Err(e) = super::open(&app, &section, Open { focus: false, token: None }).await
        {
            tracing::warn!(error = %e.message, section, "an app's window could not be opened again");
        }
    }
    Ok(())
}

/// Every kept window's frame as `frame` reads it, for the platforms where a
/// window knows.
fn frames(
    app: &AppHandle,
    frame: impl Fn(&WebviewWindow) -> tauri::Result<Bounds>,
) -> HashMap<String, Bounds> {
    app.webview_windows()
        .into_iter()
        .filter(|(label, _)| is_kept(label))
        .filter_map(|(label, window)| Some((label, frame(&window).ok()?)))
        .collect()
}

/// The monitors, in the units a window is placed in here. Read on the main
/// thread, where the toolkit has to be asked.
async fn monitors(app: &AppHandle) -> Monitors {
    let asked = app.clone();
    let read = move || crate::panel::window::screens(&asked);
    let (screens, primary) = crate::writing::on_main(app, read).await.unwrap_or_default();
    Monitors { screens, primary }
}

/// A window's frame in physical pixels.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn physical_frame(window: &WebviewWindow) -> tauri::Result<Bounds> {
    let (at, size) = (window.outer_position()?, window.outer_size()?);
    Ok(Bounds { x: at.x, y: at.y, width: size.width as i32, height: size.height as i32 })
}
