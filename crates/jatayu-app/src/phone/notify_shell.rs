//! This phone's notifications: the page's commands, and telling the computer
//! how to reach the phone.
//!
//! The system shows the notifications; this decides whether it may, and on an
//! iPhone keeps the computer able to push to it through Apple. The person's
//! switch is in `phone.json` ([`super::notify::NotifyConfig`]), on until
//! turned off. Nothing here shows the system's question except
//! `set_phone_notify` turning the switch on, and `sync_phone_notify` -- run
//! at start, after pairing and every ten minutes -- never does. Android has
//! no push for a closed app, so there only the permission matters. The rules
//! are in `super::notify`; `docs/plans/phone-notifications.md` is the
//! contract.

use std::sync::Arc;
use std::time::Duration;

use jatayu_phone::{NotifyPermission, PhoneExt};
use jatayu_service::Ctx;
use jatayu_service::error::{CommandError, CommandResult, codes};
use jiff::Timestamp;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use super::native::{NATIVE_LIMIT, ask, native_error};
use super::notify::{PhoneNotify, Registered, clean_url, must_tell};
use super::platform;
use super::status::said;
use super::sync::Shell;
use crate::remote::{Remote, Session};
use crate::state::{AppState, SessionHandle};

/// The event the page hears when a notification is tapped while the app
/// runs; its payload is the address.
const OPENED: &str = "phone://notification-opened";

/// The origin the computer sees these calls come from.
const ORIGIN: &str = "phone-notify";

/// The longest a call to the computer, or to Apple through the plugin, may
/// take.
const CALL_LIMIT: Duration = Duration::from_secs(30);

/// How long telling a computer that this phone has left may take: somebody
/// may be waiting to leave it, and it is tried again later.
const LEAVE_LIMIT: Duration = Duration::from_secs(8);

const NOT_ALLOWED: &str =
    "Notifications are off for Jatayu in this phone's settings. Turn them on there to get them";
const NOT_SUPPORTED: &str = "This phone can't show notifications";
const OLD_COMPUTER: &str = "Update Jatayu on your computer to get notifications on this phone";
const NO_ANSWER: &str = "The computer did not answer in time";

fn ctx() -> Ctx {
    Ctx::window(ORIGIN)
}

/// A closed app can be reached: iPhones, through Apple.
fn pushes() -> bool {
    platform::NAME == "ios"
}

fn remote(app: &AppHandle) -> Option<Arc<Remote>> {
    match app.state::<AppState>().session() {
        SessionHandle::Remote(remote) => Some(remote),
        SessionHandle::Local(_) => None,
    }
}

fn server_of(remote: &Remote) -> String {
    remote.client.connection().id.clone()
}

fn word(permission: NotifyPermission) -> &'static str {
    match permission {
        NotifyPermission::Granted => "granted",
        NotifyPermission::Denied => "denied",
        NotifyPermission::Ask => "ask",
        NotifyPermission::Unsupported => "unsupported",
    }
}

async fn permission(app: &AppHandle) -> NotifyPermission {
    let asked =
        ask(app, Some(NATIVE_LIMIT), |app| async move { app.phone().notify_status().await }).await;
    match asked {
        Ok(status) => status.permission,
        Err(e) => {
            tracing::debug!(error = %e, "phone: no notification status from the native side");
            NotifyPermission::Unsupported
        }
    }
}

/// Whether the system may be asked to show something now: the switch is on
/// and the person allowed it.
pub(crate) async fn may_post(app: &AppHandle) -> bool {
    app.state::<Shell>().snapshot().notify.on && permission(app).await == NotifyPermission::Granted
}

async fn view(app: &AppHandle) -> PhoneNotify {
    let permission = permission(app).await;
    let config = app.state::<Shell>().snapshot().notify;
    let server = remote(app).map(|r| server_of(&r));
    let held = pushes() && server.as_deref().is_some_and(|s| config.registered_on(s));
    PhoneNotify {
        supported: permission != NotifyPermission::Unsupported,
        push: pushes(),
        permission: word(permission),
        on: config.on,
        registered: held,
        phone: config.registered.filter(|_| held).and_then(|r| r.phone),
        problem: Some(config.problem).filter(|p| !p.is_empty()),
    }
}

fn told_wrong(error: &CommandError) -> String {
    if error.code == codes::UNKNOWN_COMMAND { OLD_COMPUTER.to_string() } else { said(error) }
}

/// Call the computer, with a limit.
async fn call(
    session: Session,
    name: &str,
    args: serde_json::Value,
) -> CommandResult<serde_json::Value> {
    match tokio::time::timeout(CALL_LIMIT, session.call(ctx(), name, args)).await {
        Ok(answer) => answer,
        Err(_) => Err(CommandError::new(codes::NETWORK, NO_ANSWER)),
    }
}

/// Take this phone off the list of the computer that held it as `left`,
/// connected or not. Whether that is settled: it was done, or there is nobody
/// to tell any more -- the pairing was forgotten here, or undone there, and
/// a computer drops the phone of an unpaired device by itself.
async fn tell_left(app: &AppHandle, left: &Registered) -> bool {
    let args = json!({ "endpoint": left.token });
    let connected = remote(app).filter(|r| server_of(r) == left.server);
    if connected.is_none() && !crate::remotes::list().iter().any(|c| c.id == left.server) {
        return true;
    }
    let telling = async {
        match connected {
            Some(remote) => Session::Remote(remote).call(ctx(), "remove_push_phone", args).await,
            None => {
                let client = crate::remote::resume(&left.server).await?;
                client.call(&ctx(), "remove_push_phone", args).await
            }
        }
    };
    match tokio::time::timeout(LEAVE_LIMIT, telling).await {
        Ok(Ok(_)) => true,
        Ok(Err(e)) => {
            tracing::debug!(error = %e.message, "phone: not taken off a computer's list yet");
            matches!(e.code.as_str(), "unauthorized" | codes::UNKNOWN_COMMAND)
        }
        Err(_) => false,
    }
}

/// Tell the computers this phone has left that it has: the one on pairing
/// `server`, or every one still to be told. What could not be said is kept
/// for the next pass.
async fn settle_left(app: &AppHandle, server: Option<&str>) {
    let shell = app.state::<Shell>();
    for left in shell.snapshot().notify.leaving {
        if server.is_none_or(|s| s == left.server) && tell_left(app, &left).await {
            shell.change_quietly(|c| c.notify.told(&left));
        }
    }
}

/// Take the phone off the computer it is registered with: at once when that
/// is the one connected, else on a later pass.
async fn withdraw(app: &AppHandle) {
    let shell = app.state::<Shell>();
    shell.change_quietly(|c| c.notify.part());
    if let Some(remote) = remote(app) {
        settle_left(app, Some(&server_of(&remote))).await;
    }
}

/// Make the computer's list of phones, and this phone's registration with
/// Apple, match what is chosen and allowed. Asks the person nothing. An
/// error is a sentence for the settings page. `tell` writes the phone into the
/// computer's list even when it was lately: the list is the computer's, and
/// may have lost the phone since (removed there, a vault restored).
async fn reconcile(app: &AppHandle, tell: bool) -> Result<(), String> {
    let shell = app.state::<Shell>();
    let config = shell.snapshot().notify;
    if !config.on {
        withdraw(app).await;
        return Ok(());
    }
    match permission(app).await {
        NotifyPermission::Granted => {}
        NotifyPermission::Ask => return Ok(()),
        NotifyPermission::Denied => {
            withdraw(app).await;
            return Err(NOT_ALLOWED.to_string());
        }
        NotifyPermission::Unsupported => return Err(NOT_SUPPORTED.to_string()),
    }
    if !pushes() {
        return Ok(());
    }
    let Some(remote) = remote(app) else { return Ok(()) };
    let token = ask(app, Some(CALL_LIMIT), |app| async move { app.phone().register_push().await })
        .await
        .map_err(|e| e.to_string())?;
    let server = server_of(&remote);
    let now = Timestamp::now();
    if !tell && !must_tell(config.registered.as_ref(), &token.token, &server, now) {
        return Ok(());
    }
    let label = shell.device(&shell.snapshot());
    let args = json!({
        "token": token.token,
        "topic": token.topic,
        "sandbox": token.sandbox,
        "label": label,
    });
    let answer =
        call(Session::Remote(remote), "add_app_phone", args).await.map_err(|e| told_wrong(&e))?;
    let phone = answer.get("id").and_then(|id| id.as_str()).map(str::to_string);
    let held = Registered { token: token.token, server: server.clone(), at: now, phone };
    shell.change_quietly(|c| c.notify.hold(held));
    // A token Apple replaced would otherwise stay in this computer's list.
    settle_left(app, Some(&server)).await;
    Ok(())
}

/// [`reconcile`], and keep how it went for the page.
async fn settle(app: &AppHandle, tell: bool) {
    let problem = reconcile(app, tell).await.err();
    if let Some(problem) = &problem {
        tracing::info!(%problem, "phone: notifications are not working");
    }
    app.state::<Shell>().change_quietly(|c| c.notify.problem = problem.unwrap_or_default());
}

/// Keep the registration up to date, from the timer, and tell the computers
/// this phone has left that could not be told before.
pub(crate) async fn keep(app: &AppHandle) {
    let shell = app.state::<Shell>();
    let _gate = shell.hold_notify().await;
    settle(app, false).await;
    settle_left(app, None).await;
}

/// Hear taps on notifications while the app runs, and tell the page.
pub(crate) fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let emitter = app.clone();
        let watching = ask(&app, Some(NATIVE_LIMIT), move |app| async move {
            app.phone()
                .watch_opened(move |url| {
                    let Some(url) = clean_url(&url) else { return };
                    if let Err(e) = emitter.emit(OPENED, url) {
                        tracing::debug!(error = %e, "phone: a tap could not be told to the page");
                    }
                })
                .await
        })
        .await;
        if let Err(e) = watching {
            tracing::warn!(error = %e, "phone: taps on notifications will not be heard live");
        }
    });
}

/// What this phone's notifications are now.
#[tauri::command]
pub async fn phone_notify(app: AppHandle) -> CommandResult<PhoneNotify> {
    Ok(view(&app).await)
}

/// Turn notifications on -- asking the system's question when it was never
/// asked, registering with Apple and telling the computer -- or off, which
/// takes the phone off the computer's list and shows nothing more.
#[tauri::command]
pub async fn set_phone_notify(app: AppHandle, on: bool) -> CommandResult<PhoneNotify> {
    let shell = app.state::<Shell>();
    let _gate = shell.hold_notify().await;
    shell.change(|c| {
        c.notify.on = on;
        c.notify.problem.clear();
    })?;
    if on {
        if permission(&app).await != NotifyPermission::Granted {
            // Answers once the person has; a refusal is the state, not a failure.
            let asked = ask(&app, None, |app| async move { app.phone().notify_ask().await }).await;
            if let Err(e) = asked {
                tracing::debug!(error = %e, "phone: the notification question was not shown");
            }
        }
        settle(&app, true).await;
    } else {
        withdraw(&app).await;
        let stopped =
            ask(&app, Some(NATIVE_LIMIT), |app| async move { app.phone().unregister_push().await })
                .await;
        if let Err(e) = stopped {
            tracing::debug!(error = %e, "phone: Apple was not told to stop");
        }
    }
    Ok(view(&app).await)
}

/// Bring the registration up to date without asking anything: the page runs
/// it at start and after pairing.
#[tauri::command]
pub async fn sync_phone_notify(app: AppHandle) -> CommandResult<PhoneNotify> {
    let shell = app.state::<Shell>();
    let _gate = shell.hold_notify().await;
    settle(&app, true).await;
    Ok(view(&app).await)
}

/// The address of the notification that was tapped last, once. A tap that
/// started the app is here for the page to find.
#[tauri::command]
pub async fn take_opened_notification(app: AppHandle) -> CommandResult<Option<String>> {
    let taken = ask(&app, Some(NATIVE_LIMIT), |app| async move { app.phone().take_opened().await })
        .await
        .map_err(native_error)?;
    Ok(taken.as_deref().and_then(clean_url))
}

/// Take down the notifications the page calls by these keys.
#[tauri::command]
pub async fn clear_notifications(app: AppHandle, keys: Vec<String>) -> CommandResult<()> {
    let ids: Vec<String> = keys.iter().map(|k| jatayu_service::push::collapse_id(k)).collect();
    ask(&app, Some(NATIVE_LIMIT), |app| async move { app.phone().clear_notifications(ids).await })
        .await
        .map_err(native_error)
}

/// Before this phone stops looking at computer `id`, or forgets it: take the
/// phone off that computer's list, so it does not go on pushing to one that no
/// longer shows it. Hold what this answers until the connection is gone: a
/// registration under way would otherwise put the phone back.
pub(crate) async fn leave<'a>(app: &'a AppHandle, id: &str) -> tokio::sync::MutexGuard<'a, ()> {
    let shell = app.state::<Shell>().inner();
    let gate = shell.hold_notify().await;
    if shell.snapshot().notify.registered_on(id) {
        shell.change_quietly(|c| c.notify.part());
    }
    settle_left(app, Some(id)).await;
    gate
}
