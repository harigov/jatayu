//! This process's own furniture on a desktop: the close handshake, the OS-wide
//! key, the tray and the badge on the application's icon.

use jatayu_service::error::{CommandError, CommandResult};
use jatayu_service::service::blocking;
use jatayu_service::shellview::BadgeSources;
use tauri::{Manager, State};

use crate::badge::Badge;
use crate::hotkey::{Binding, KeyStatus};
use crate::state::AppState;
use crate::tray::{Tray, TrayItem};

/// The interface reporting that its pending writes have landed.
///
/// Second half of the close handshake begun in `run`'s `CloseRequested`
/// handler: that one cancelled the close and asked for a flush, this one
/// completes it. Locking here rather than in the window handler is what makes
/// the ordering right -- the key is dropped after the last write, not before it.
///
/// From a window of one app, only that window goes: the vault is still the
/// main window's, open or hidden. From the main window, the windows of one
/// app it asked to close as well are given a moment to land their own
/// writes first -- see `windows::settle`.
#[tauri::command]
pub async fn ready_to_close(
    window: tauri::Window,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    if crate::windows::is_app_window(window.label()) {
        return window.destroy().map_err(|e| CommandError::new("close_failed", e.to_string()));
    }
    crate::windows::settle(window.app_handle(), crate::CLOSE_GRACE / 2).await;
    // Copies of another computer's files made to open here go with the app.
    crate::remote::copies::wipe_all();
    // Only a vault in this process is this window's to lock: the one on
    // another computer keeps its own lock policy, and quitting here is no
    // reason to lock it for everybody else using it.
    if state.is_remote() {
        return window.destroy().map_err(|e| CommandError::new("close_failed", e.to_string()));
    }
    let service = state.service();
    if let Some(vault) = service.get() {
        jatayu_service::activity::keep_before_lock(&service, &vault).await;
        blocking(move || {
            // Best-effort: a checkpoint failing is not a reason to refuse to
            // quit, and the data is committed either way.
            let _ = vault.flush();
            vault.lock();
            Ok(())
        })
        .await?;
    }
    window.destroy().map_err(|e| CommandError::new("close_failed", e.to_string()))
}

// ---- the OS-wide hotkey -------------------------------------------------

/// Whether the desktop granted the key that raises the palette.
///
/// Answers false on a Wayland session with no portal, which is a fact about
/// the desktop rather than a failure -- the settings pane says so and offers
/// the tray instead.
#[tauri::command]
pub async fn hotkey_status(app: tauri::AppHandle) -> CommandResult<KeyStatus> {
    Ok(app.state::<crate::hotkey::Hotkeys>().status(&app, Binding::Palette))
}

/// Claim the palette's key, or give it back.
#[tauri::command]
pub async fn set_hotkey(app: tauri::AppHandle, on: bool) -> CommandResult<KeyStatus> {
    let hotkeys = app.state::<crate::hotkey::Hotkeys>();
    let answer = hotkeys.answer();
    hotkeys.set_palette(&app, on)?;
    answer.await;
    hotkey_status(app).await
}

/// Ask the desktop that keeps the OS-wide keys for a different one, where
/// [`KeyStatus::asks_desktop`] says it can be. Answers once the person has
/// confirmed it, or not, in the desktop's dialog. Where this process claims
/// the keys itself, it changes the palette's, which has no other settings.
#[tauri::command]
pub async fn choose_shortcut(
    app: tauri::AppHandle,
    binding: Binding,
    shortcut: String,
) -> CommandResult<KeyStatus> {
    crate::hotkey::choose(&app, binding, &shortcut).await
}

/// Settings is recording a shortcut (`on`), or has finished: meanwhile the keys
/// claimed here say what they are, as `jatayu://shortcut-pressed`, and do
/// nothing else.
#[tauri::command]
pub async fn record_shortcut(app: tauri::AppHandle, on: bool) {
    crate::hotkey::record(&app, on);
}

// ---- the tray -----------------------------------------------------------

/// Put `items` in the tray menu, showing the icon if it is not up yet.
///
/// The whole menu is sent every time rather than patched. A quick action's
/// label, its enabled state and whether it is offered at all are derived from
/// vault state that moves, so a change is as likely to be "this item is gone" as
/// "this item's label differs" -- and there is no patch protocol for that which
/// is simpler than resending six items. The interface only calls this when the
/// description has actually changed, so "every time" is a handful of calls per
/// session.
///
/// False means the desktop has no tray to put an icon in.
#[tauri::command]
pub async fn set_tray_menu(app: tauri::AppHandle, items: Vec<TrayItem>) -> CommandResult<bool> {
    // Off the async runtime like everything else here, though for a different
    // reason: building a menu is a series of hops to the main thread, each of
    // which blocks the caller until the event loop answers.
    blocking(move || app.state::<Tray>().show(&app, &items)).await
}

#[tauri::command]
pub async fn hide_tray(app: tauri::AppHandle) -> CommandResult<()> {
    blocking(move || {
        app.state::<Tray>().hide();
        Ok(())
    })
    .await
}

/// Turn the tray's "show the next meeting" line on or off, and show the
/// effect immediately rather than waiting for the next minute's tick.
///
/// A machine preference, not a vault one, the same way the tray switch
/// above it is: it says nothing a vault needs sealed, and it has to be
/// known for a window that opens with no vault unlocked yet to clear it
/// rather than leave a stale title up from a previous session. See
/// `ui/src/lib/tray.svelte.ts`'s `meetingPref`, where it is stored, and
/// `tray::Tray::set_meeting_enabled`, which does the work.
#[tauri::command]
pub async fn set_tray_meeting(app: tauri::AppHandle, on: bool) -> CommandResult<()> {
    blocking(move || {
        app.state::<Tray>().set_meeting_enabled(&app, on)?;
        Ok(())
    })
    .await
}

// ---- the badge on the application's icon ----------------------------------

/// Choose what the number on the application's icon counts -- tasks, unread
/// mail, the assistant's unseen work, added together -- and show it at once.
/// Nothing chosen takes the badge off.
///
/// A machine preference rather than a vault one, the same as the tray's
/// switches: an icon in this desktop's dock is a fact about this machine, and
/// the choice has to be known before anything is unlocked. See
/// `ui/src/lib/badge.svelte.ts`, where it is stored, and `badge.rs`, which
/// does the counting.
#[tauri::command]
pub async fn set_badge(app: tauri::AppHandle, sources: BadgeSources) -> CommandResult<()> {
    blocking(move || {
        app.state::<Badge>().set_sources(&app, sources);
        Ok(())
    })
    .await
}
