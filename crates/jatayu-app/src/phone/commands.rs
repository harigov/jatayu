//! The settings page's way in: the `phone_*` shell commands.
//!
//! Registered in `mobile.rs` alone -- a desktop has no phone half -- and
//! so declared by `build.rs` as the phone's own, granted in
//! `capabilities/default.json` and listed in `PHONE_SHELL_COMMANDS` in
//! `ui/src/lib/api/transport.ts`. Each answers the [`Status`] afterwards, so the page
//! redraws from one answer.
//!
//! A call that asks the person something -- a permission, Apple's app picker
//! -- answers once they are back in the app, which may be minutes; that is
//! what an async command is for.

use jatayu_phone::{GuardConfig, NativeStatus, Permission, PhoneExt};
use jatayu_service::error::{CommandError, CommandResult, codes};
use tauri::{AppHandle, Manager};

use super::config::{Feature, clean_device};
use super::keyboard::KeyboardStatus;
use super::native::{NATIVE_LIMIT, ask, native_error};
use super::platform;
use super::status::{FeatureStatus, GuardStatus, HealthStatus, PhoneStatus};
use super::sync::{self, Shell};

/// What every command answers: `PhoneStatus` in `ui/src/lib/types.ts`.
pub type Status = PhoneStatus<Permission>;

/// What the phone can do, has been allowed to and was asked to, and how its
/// last sync went.
#[tauri::command]
pub async fn phone_status(app: AppHandle) -> CommandResult<Status> {
    Ok(status(&app).await)
}

/// Turn one of the three on or off.
///
/// Turning one on asks for what it needs when the phone does not have it
/// yet -- for the guard, only the first thing missing, since each is a trip
/// to a page of the system's settings and the page offers the rest as
/// buttons -- and then syncs, so the page shows at once whether it worked.
/// It is turned on even when the person said no: that is what they asked
/// for, and the page shows what is still missing beside the switch. Turning
/// Health on binds a source on the computer first -- resuming it there if
/// it was paused -- and is refused when that cannot be done. Turning one off
/// stops it; nothing already sent is deleted, and the Health source stays on
/// the computer with its data, paused there when the computer can be told.
#[tauri::command]
pub async fn phone_enable(app: AppHandle, feature: Feature, on: bool) -> CommandResult<Status> {
    let shell = app.state::<Shell>();
    match (feature, on) {
        (Feature::Usage, true) => {
            let native = native_status(&app).await?;
            if !native.usage_available {
                return Err(unavailable(platform::USAGE_UNAVAILABLE));
            }
            if !native.usage_permitted {
                request(&app, platform::USAGE_PERMISSION).await?;
            }
            shell.change(|c| c.set_enabled(feature, true))?;
            sync::sync(&app).await;
        }
        (Feature::Guard, true) => {
            let native = native_status(&app).await?;
            if !native.guard_available {
                return Err(unavailable(platform::GUARD_UNAVAILABLE));
            }
            if let Some(first) = native.guard_missing.iter().copied().find(|p| needed(*p)) {
                request(&app, first).await?;
            }
            shell.change(|c| c.set_enabled(feature, true))?;
            // Hands the guard the limits; it starts on them.
            sync::sync(&app).await;
        }
        (Feature::Guard, false) => {
            // The switch and the native side's copy of it change together,
            // so that a sync that read the switch on before this cannot hand
            // the guard its limits after it was told to stop.
            let _switch = shell.hold_guard_switch().await;
            shell.change(|c| c.set_enabled(feature, false))?;
            ask(&app, Some(NATIVE_LIMIT), |app| async move {
                app.phone().set_guard(&GuardConfig::default()).await
            })
            .await
            .map_err(native_error)?;
        }
        (Feature::Health, true) => {
            let native = native_status(&app).await?;
            if !native.health_available {
                return Err(unavailable(
                    native.health_note.as_deref().unwrap_or(platform::HEALTH_UNAVAILABLE),
                ));
            }
            if !native.health_permitted {
                request(&app, Permission::Health).await?;
            }
            sync::connect_now(&app).await?;
            // A sentence about how the last sending ended -- the source gone,
            // paused -- is about before this; the sync below says how it
            // goes now.
            shell.change(|c| {
                c.set_enabled(feature, true);
                c.last.health.error.clear();
                // `connect_phone_health` resumed the source if it was paused.
                c.health_paused = false;
            })?;
            sync::sync(&app).await;
        }
        (Feature::Health, false) => {
            // Turned off by hand, any failure of the last sync is moot: it
            // is not left on the page under a switch that is off. (The sync
            // turning Health off itself, its source deleted on the computer,
            // keeps its sentence: that is how the person learns of it.)
            let source = shell.change(|c| {
                c.set_enabled(feature, false);
                c.last.health.error.clear();
                c.health_source.clone()
            })?;
            if let Some(source) = source {
                sync::pause_source(&app, &source).await;
            }
        }
        (Feature::Usage, false) => {
            shell.change(|c| c.set_enabled(feature, false))?;
        }
    }
    super::background::reschedule(&app).await;
    Ok(status(&app).await)
}

/// Ask the system for `kind`: its dialog, or the page of its settings where
/// the person grants it. Answers once they are back in the app.
#[tauri::command]
pub async fn phone_permission(app: AppHandle, kind: Permission) -> CommandResult<Status> {
    request(&app, kind).await?;
    Ok(status(&app).await)
}

/// Sync now -- the interface asks whenever it comes back to the front -- and
/// answer once a sync that began after this was asked has finished.
///
/// Somebody asked, so Health is tried even when the computer last said its
/// source was paused: this is how a source resumed there is noticed, while
/// the timer's syncs leave a paused source alone.
#[tauri::command]
pub async fn phone_sync(app: AppHandle) -> CommandResult<Status> {
    app.state::<Shell>().change(|c| c.health_paused = false)?;
    sync::sync(&app).await;
    Ok(status(&app).await)
}

/// Send one kind of Health data again without forgetting permissions:
/// `medications` clears the dose anchor and the unmatched-dose count, then
/// syncs. `routes` re-reads routes from the route window.
#[tauri::command]
pub async fn phone_health_reset(app: AppHandle, kind: String) -> CommandResult<Status> {
    if kind != "medications" && kind != "routes" {
        return Err(CommandError::new(codes::INVALID, "that isn’t a kind of health data"));
    }
    sync::reset_health_kind(&app, &kind).await?;
    sync::sync(&app).await;
    Ok(status(&app).await)
}

/// iPhone: let the person choose, with Apple's picker, which apps,
/// categories and websites limit `limit_id` covers on this iPhone. With the
/// guard on, the limits are handed over again so the choice is enforced at
/// once. Android answers `unsupported`: there a limit names its apps itself.
#[tauri::command]
pub async fn phone_pick_apps(
    app: AppHandle,
    limit_id: String,
    name: String,
) -> CommandResult<Status> {
    let limit_id = clean_limit_id(&limit_id)?;
    let name: String = name.trim().chars().take(jatayu_core::screentime::MAX_NAME).collect();
    ask(&app, None, move |app| async move { app.phone().pick_apps(&limit_id, &name).await })
        .await
        .map_err(native_error)?;
    if app.state::<Shell>().snapshot().enabled(Feature::Guard) {
        sync::sync(&app).await;
    }
    Ok(status(&app).await)
}

/// The name this phone's app usage is filed under in Screen time from now
/// on; empty or blank, the phone's own name again. What was sent under the
/// old name stays under it, and none of it is sent again under the new one.
#[tauri::command]
pub async fn phone_set_device(app: AppHandle, device: String) -> CommandResult<Status> {
    let device = if device.trim().is_empty() { String::new() } else { clean_device(&device)? };
    let shell = app.state::<Shell>();
    let own = shell.own_name().to_string();
    shell.change(|c| c.rename(device, &own))?;
    Ok(status(&app).await)
}

/// The status, from the native side's answer now and the settings. Never a
/// failure: a native side that cannot be asked is a phone that can do
/// nothing for the moment, with the reason as the note, and the page still
/// draws.
async fn status(app: &AppHandle) -> Status {
    let native = native_status(app)
        .await
        .unwrap_or_else(|e| NativeStatus { note: Some(e.message), ..NativeStatus::default() });
    let shell = app.state::<Shell>();
    let config = shell.snapshot();
    let last = &config.last;
    let guard_permitted = !native.guard_missing.iter().copied().any(needed);
    PhoneStatus {
        platform: platform::NAME,
        device: shell.device(&config),
        usage: FeatureStatus::new(
            config.usage,
            native.usage_available,
            native.usage_permitted,
            &last.usage,
        ),
        guard: GuardStatus {
            feature: FeatureStatus::new(
                config.guard,
                native.guard_available,
                guard_permitted,
                &last.guard,
            ),
            missing: native.guard_missing,
            running: native.guard_running,
            limits: native.guard_limits,
            picked: native.picked,
        },
        health: HealthStatus {
            feature: FeatureStatus::new(
                config.health,
                native.health_available,
                native.health_permitted,
                &last.health,
            ),
            source_id: config.health_source.clone(),
            medications_available: native.health_medications_available,
            medications_permitted: native.health_medications_permitted,
            unmatched_doses: config.health_unmatched_doses,
            note: native.health_note,
        },
        note: native.note,
    }
}

/// What the native side says the phone can do and is allowed to, now.
async fn native_status(app: &AppHandle) -> CommandResult<NativeStatus> {
    ask(app, Some(NATIVE_LIMIT), |app| async move { app.phone().status().await })
        .await
        .map_err(native_error)
}

/// Ask the system for `permission`, waiting for the person to come back.
async fn request(app: &AppHandle, permission: Permission) -> CommandResult<NativeStatus> {
    ask(app, None, move |app| async move { app.phone().request(permission).await })
        .await
        .map_err(native_error)
}

/// Whether the guard cannot enforce without `permission`. Leaving the app out
/// of battery optimisation helps the guard's service stay running on phones
/// that stop services hard, but it enforces without it, so its absence does
/// not make the guard "not permitted" and is never asked for unbidden.
fn needed(permission: Permission) -> bool {
    permission != Permission::Battery
}

fn unavailable(why: &str) -> CommandError {
    CommandError::new(codes::UNSUPPORTED, why)
}

/// A limit's id as the vault makes them (`[A-Za-z0-9_-]`, at most 64), so
/// nothing else is written into the iPhone's shared settings under its name.
fn clean_limit_id(raw: &str) -> CommandResult<String> {
    let id = raw.trim();
    let valid = !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if valid {
        Ok(id.to_string())
    } else {
        Err(CommandError::new(codes::INVALID, "that isn’t a limit’s id"))
    }
}

// ---- the custom keyboard ------------------------------------------------------

/// Whether the phone's keyboard is on, connected and able to hear.
#[tauri::command]
pub async fn keyboard_status(app: AppHandle) -> CommandResult<KeyboardStatus> {
    super::keyboard::status(&app).await
}

/// Connect the keyboard to the paired computer, and ask for the microphone it
/// dictates with. The keyboard's token goes straight from Rust into the
/// native keychain or private file and never reaches the page.
#[tauri::command]
pub async fn keyboard_setup(app: AppHandle) -> CommandResult<KeyboardStatus> {
    super::keyboard::set_up(&app).await
}

/// Forget the keyboard's saved connection and token on the phone, and best
/// effort revoke its child token on the paired computer.
#[tauri::command]
pub async fn keyboard_clear(app: AppHandle) -> CommandResult<()> {
    super::keyboard::forget(&app).await
}

/// Draw the status bar and the system's other parts `light` or `dark`, or, with
/// no scheme, as the system is set. The page calls this as its theme changes.
#[tauri::command]
pub async fn phone_set_appearance(app: AppHandle, scheme: Option<String>) -> CommandResult<()> {
    app.phone().set_appearance(scheme.as_deref()).await.map_err(native_error)
}

/// What the camera view says while it looks. Android's scanner shows its own.
const SCAN_PROMPT: &str = "Point the camera at the code on your computer’s screen";

/// Read the QR code another computer shows -- a pairing or invitation link --
/// with the camera, for the connect screen to use as if it had been pasted.
/// `None` when the person backed out. Waits on the person, so no limit.
#[tauri::command]
pub async fn phone_scan_code(app: AppHandle) -> CommandResult<Option<String>> {
    ask(&app, None, |app| async move { app.phone().scan_code(SCAN_PROMPT).await })
        .await
        .map_err(native_error)
}

/// Show the system's folder picker, for backups kept in a folder on this
/// phone (Android): Google Drive, a USB stick, the phone's storage. The app
/// keeps its permission to the folder. `{}` when the person backed out. Waits
/// on the person, so no limit. See `phone::folders`.
#[tauri::command]
pub async fn phone_pick_folder(app: AppHandle) -> CommandResult<jatayu_phone::PickedFolder> {
    ask(&app, None, |app| async move { app.phone().folder_pick().await })
        .await
        .map_err(native_error)
}

/// Whether the page may record: an iPhone asks the person if it has not yet.
/// Waits on the person, so no limit.
#[tauri::command]
pub async fn phone_microphone(app: AppHandle) -> CommandResult<bool> {
    ask(&app, None, |app| async move { app.phone().microphone_permission().await })
        .await
        .map_err(native_error)
}

/// Whether new episodes download over mobile data too.
#[tauri::command]
pub async fn phone_mobile_downloads(app: AppHandle) -> CommandResult<bool> {
    Ok(app.state::<Shell>().snapshot().download_on_mobile_data)
}

/// Let new episodes download over mobile data, or have them wait.
#[tauri::command]
pub async fn set_phone_mobile_downloads(app: AppHandle, on: bool) -> CommandResult<()> {
    app.state::<Shell>().change(|config| config.download_on_mobile_data = on)
}

/// Open this app's page in the phone's settings, where the keyboard and iOS
/// Full Access are enabled.
#[tauri::command]
pub async fn keyboard_open_settings(app: AppHandle) -> CommandResult<()> {
    app.phone().keyboard_open_settings().await.map_err(native_error)
}

/// Open this app's own page in the phone's settings, for a permission that was
/// refused: contacts, calendars.
#[tauri::command]
pub async fn open_app_settings(app: AppHandle) -> CommandResult<()> {
    app.phone().open_app_settings().await.map_err(native_error)
}
