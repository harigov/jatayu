//! A tray icon on Linux is drawn by whoever owns the StatusNotifier watcher's
//! name on the session bus: the panel, or on GNOME an extension that may be
//! turned on or off at any time. So the name is watched.
//!
//! On X11 there is a second way. With nobody owning that name the tray library
//! falls back to an XEmbed icon, which i3bar, tint2, trayer and the like draw;
//! they say so by owning a selection, which is asked about each time.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use futures_util::StreamExt;
use tauri::{AppHandle, Emitter, Manager};
use x11rb::protocol::xproto::{Atom, ConnectionExt};
use x11rb::rust_connection::RustConnection;
use zbus::names::BusName;

const WATCHER: &str = "org.kde.StatusNotifierWatcher";

/// Told to the main window on every change; its other half is `onTrayHost` in
/// `ui/src/lib/api.ts`.
const EVENT: &str = "jatayu://tray-host";

/// Until the desktop answers, there is taken to be one: a wrong "no" would
/// make closing the window quit the app.
static WATCHED: AtomicBool = AtomicBool::new(true);

/// The X server and the selection an XEmbed tray owns on it. Unset under
/// Wayland, where there is no such tray.
static XEMBED: OnceLock<(RustConnection, Atom)> = OnceLock::new();

pub(crate) fn present() -> bool {
    WATCHED.load(Ordering::Acquire) || xembed()
}

fn xembed() -> bool {
    XEMBED.get().is_some_and(|(x, selection)| {
        x.get_selection_owner(*selection)
            .ok()
            .and_then(|asked| asked.reply().ok())
            .is_some_and(|reply| reply.owner != x11rb::NONE)
    })
}

fn connect_xembed() -> Option<(RustConnection, Atom)> {
    let (x, screen) = x11rb::connect(None).ok()?;
    let name = format!("_NET_SYSTEM_TRAY_S{screen}");
    let selection = x.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom;
    Some((x, selection))
}

pub(crate) fn watch(app: &AppHandle) {
    if !crate::writing::wayland_session(app)
        && let Some(x) = connect_xembed()
    {
        let _ = XEMBED.set(x);
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = follow(&app).await {
            tracing::debug!(error = %e, "the tray’s host could not be watched");
        }
    });
}

async fn follow(app: &AppHandle) -> zbus::Result<()> {
    let connection = match zbus::Connection::session().await {
        Ok(connection) => connection,
        Err(e) => {
            // No session bus, so nothing could draw an icon.
            tell(app, false);
            return Err(e);
        }
    };
    let bus = zbus::fdo::DBusProxy::new(&connection).await?;
    // Listened for before asking, so that no change falls between.
    let mut changes = bus.receive_name_owner_changed_with_args(&[(0, WATCHER)]).await?;
    tell(app, bus.name_has_owner(BusName::try_from(WATCHER)?).await?);
    while let Some(change) = changes.next().await {
        tell(app, change.args()?.new_owner().is_some());
    }
    Ok(())
}

fn tell(app: &AppHandle, there: bool) {
    if WATCHED.swap(there, Ordering::AcqRel) == there {
        return;
    }
    let there = present();
    if let Err(e) = app.emit_to(crate::MAIN_WINDOW, EVENT, there) {
        tracing::debug!(error = %e, "the tray’s host could not be told");
    }
    if there {
        app.state::<crate::tray::Tray>().schedule_refresh(app);
    }
}
