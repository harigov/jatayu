//! The device's half of an OAuth sign-in: catching the provider's answer on
//! this device's own loopback address, whether the vault is in this process
//! or on a server far away.
//!
//! A sign-in whose return address is `http://127.0.0.1:<port>/callback` only
//! works where that port is the person's own. So the page asks the shell for
//! one ([`oauth_catch_begin`]), hands its address to the service as the
//! sign-in's `redirect`, opens the provider's page ([`oauth_open`]), and
//! waits ([`oauth_catch_wait`]); the code it gets is given to the service
//! (`deliver_oauth_code`), which finishes the sign-in wherever the vault is.
//!
//! The browser differs by device. A desktop opens the system browser. An
//! iPhone shows the page in the system's sign-in sheet and an Android phone
//! in a Custom Tab with a short foreground notification, because both
//! systems stop an app that is sent away to the browser before the person has
//! finished (`jatayu-phone`'s `auth` module). Either way the provider's
//! redirect reaches the loopback from the sheet's own browser, and the phone
//! is brought back to the app when the wait ends.

use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

use jatayu_mail::oauth::{Loopback, LoopbackError};
use jatayu_service::error::{CommandError, CommandResult, codes};
use serde::Serialize;
use tauri::{AppHandle, Url};
use tokio::sync::watch;

/// How long a sign-in may take the person: the provider's page, its
/// consent, their second factor.
const WAIT: Duration = Duration::from_secs(10 * 60);

/// How many sign-ins may be waiting at once. A page that begins more drops the
/// oldest, so a handle nobody came back for cannot keep a port open for ever.
const MOST: usize = 4;

/// One bound loopback, until a wait takes it.
struct Catch {
    /// Taken by [`oauth_catch_wait`]; none while it is waiting.
    loopback: Option<Loopback>,
    /// Turns true to end the wait.
    cancel: watch::Sender<bool>,
}

/// The live ones, oldest first.
#[derive(Default)]
struct Catches {
    order: Vec<String>,
    by_id: HashMap<String, Catch>,
}

fn catches() -> std::sync::MutexGuard<'static, Catches> {
    static CATCHES: OnceLock<Mutex<Catches>> = OnceLock::new();
    CATCHES.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

impl Catches {
    fn add(&mut self, id: String, catch: Catch) {
        while self.order.len() >= MOST {
            let oldest = self.order.remove(0);
            self.end(&oldest);
        }
        self.order.push(id.clone());
        self.by_id.insert(id, catch);
    }

    /// Forget `id` and end its wait, if there is one.
    fn end(&mut self, id: &str) {
        self.order.retain(|other| other != id);
        if let Some(catch) = self.by_id.remove(id) {
            let _ = catch.cancel.send(true);
        }
    }

    /// Forget `id` without ending anything: its wait has ended already.
    fn forget(&mut self, id: &str) {
        self.order.retain(|other| other != id);
        self.by_id.remove(id);
    }
}

/// An unguessable-enough handle for something this process hands its own
/// page: not a secret (the page that holds it is trusted), only never reused.
fn new_id() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u64(COUNT.fetch_add(1, Ordering::Relaxed));
    format!("catch-{:016x}", hasher.finish())
}

/// `{ catchId, redirect }`: the handle for the next commands, and the address
/// the provider is to send the browser back to.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Begun {
    catch_id: String,
    redirect: String,
}

/// `{ code, state }`, as the provider sent them.
#[derive(Debug, Serialize)]
pub struct Caught {
    code: String,
    state: String,
}

/// Bind a port on this device's loopback.
#[tauri::command]
pub async fn oauth_catch_begin() -> CommandResult<Begun> {
    let loopback = Loopback::bind().await.map_err(|e| {
        CommandError::new(
            codes::IO,
            format!("Could not listen for the sign-in on this device: {e}"),
        )
    })?;
    let redirect = loopback.redirect_uri().to_string();
    let (cancel, _) = watch::channel(false);
    let catch_id = new_id();
    catches().add(catch_id.clone(), Catch { loopback: Some(loopback), cancel });
    Ok(Begun { catch_id, redirect })
}

/// Show the provider's page where this device does it best. Whether it was
/// shown; the page falls back to asking for the address pasted when not.
#[tauri::command]
pub async fn oauth_open(app: AppHandle, catch_id: String, url: String) -> CommandResult<bool> {
    if !catches().by_id.contains_key(&catch_id) {
        return Err(CommandError::new(codes::NOT_FOUND, "That sign-in is no longer waiting"));
    }
    let parsed = Url::parse(&url)
        .ok()
        .filter(|u| u.scheme() == "https" && u.host_str().is_some())
        .ok_or_else(|| {
            CommandError::new(codes::INVALID, "A sign-in page is a web address starting https://")
        })?;
    Ok(show(&app, parsed.as_str()).await)
}

#[cfg(desktop)]
async fn show(app: &AppHandle, url: &str) -> bool {
    use tauri_plugin_opener::OpenerExt;
    match app.opener().open_url(url, None::<&str>) {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!(error = %e, "oauth: could not hand the sign-in page to the system browser");
            false
        }
    }
}

#[cfg(mobile)]
async fn show(app: &AppHandle, url: &str) -> bool {
    use jatayu_phone::PhoneExt;

    use crate::phone::native::{NATIVE_LIMIT, ask};
    let url = url.to_string();
    let shown = ask(app, Some(NATIVE_LIMIT), move |app| async move {
        app.phone().auth_session_open(&url).await
    })
    .await;
    shown.unwrap_or_else(|e| {
        tracing::warn!(error = %e, "oauth: the phone could not show the sign-in page");
        false
    })
}

/// Close the phone's sheet or notification and bring the app to the front.
/// Nothing on a desktop, whose page the person closes.
#[cfg(desktop)]
async fn back_to_the_app(_app: &AppHandle) {}

#[cfg(mobile)]
async fn back_to_the_app(app: &AppHandle) {
    use jatayu_phone::PhoneExt;

    use crate::phone::native::{NATIVE_LIMIT, ask};
    let closed =
        ask(app, Some(NATIVE_LIMIT), |app| async move { app.phone().auth_session_close().await })
            .await;
    if let Err(e) = closed {
        tracing::warn!(error = %e, "oauth: the phone did not close the sign-in page");
    }
}

/// Wait for the provider's redirect to reach the loopback `catch_id` bound,
/// for at most ten minutes. `auth_url` is the page [`oauth_open`] was given:
/// its `state` is what the redirect must carry, so another page's request to
/// the port is not taken for the answer.
#[tauri::command]
pub async fn oauth_catch_wait(
    app: AppHandle,
    catch_id: String,
    auth_url: String,
) -> CommandResult<Caught> {
    let state = state_of(&auth_url)?;
    let (loopback, cancel) = {
        let mut all = catches();
        match all.by_id.get_mut(&catch_id) {
            Some(catch) => match catch.loopback.take() {
                Some(loopback) => (loopback, catch.cancel.subscribe()),
                None => {
                    return Err(CommandError::new(codes::BUSY, "That sign-in is already waiting"));
                }
            },
            // Cancelled, or dropped as the oldest, before anything waited.
            None => return Err(CommandError::new(codes::CANCELLED, "The sign-in was cancelled")),
        }
    };
    let outcome = loopback.wait(&state, WAIT, cancel).await;
    catches().forget(&catch_id);
    back_to_the_app(&app).await;
    match outcome {
        Ok(code) => Ok(Caught { code, state }),
        Err(e) => Err(failure(e)),
    }
}

/// Give up on a sign-in the person walked away from.
#[tauri::command]
pub async fn oauth_catch_cancel(app: AppHandle, catch_id: String) -> CommandResult<()> {
    catches().end(&catch_id);
    back_to_the_app(&app).await;
    Ok(())
}

/// The `state` a sign-in page carries; one without is refused, since nothing
/// could then tell the provider's answer from anyone's.
fn state_of(auth_url: &str) -> CommandResult<String> {
    Url::parse(auth_url)
        .ok()
        .and_then(|u| u.query_pairs().find(|(k, _)| k == "state").map(|(_, v)| v.into_owned()))
        .filter(|state| !state.is_empty())
        .ok_or_else(|| CommandError::new(codes::INVALID, "The sign-in address has no state"))
}

fn failure(e: LoopbackError) -> CommandError {
    match e {
        LoopbackError::Cancelled => {
            CommandError::new(codes::CANCELLED, "The sign-in was cancelled")
        }
        LoopbackError::TimedOut => {
            CommandError::new("timeout", "The sign-in was not finished in ten minutes")
        }
        LoopbackError::Provider { description, code } => {
            let why = if description.trim().is_empty() { code } else { description };
            CommandError::new(codes::INVALID, why)
        }
        LoopbackError::StateMismatch | LoopbackError::NoCode => {
            CommandError::new(codes::INVALID, e.to_string())
        }
        LoopbackError::Io(e) => CommandError::new(codes::IO, e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_state_is_read_from_the_page() {
        let url = "https://accounts.example/auth?client_id=x&state=abc%20d&scope=y";
        assert_eq!(state_of(url).unwrap(), "abc d");
        assert_eq!(
            state_of("https://accounts.example/auth?client_id=x").unwrap_err().code,
            codes::INVALID
        );
        assert!(state_of("not a url").is_err());
    }

    #[test]
    fn endings_become_the_apps_codes() {
        assert_eq!(failure(LoopbackError::Cancelled).code, codes::CANCELLED);
        assert_eq!(failure(LoopbackError::TimedOut).code, "timeout");
        let declined = failure(LoopbackError::Provider {
            code: "access_denied".into(),
            description: "The person said no".into(),
        });
        assert_eq!(
            (declined.code.as_str(), declined.message.as_str()),
            ("invalid", "The person said no")
        );
    }

    #[test]
    fn only_four_are_kept_and_the_oldest_is_ended() {
        let mut all = Catches::default();
        let mut first = None;
        for i in 0..=MOST {
            let (cancel, rx) = watch::channel(false);
            if i == 0 {
                first = Some(rx);
            }
            all.add(format!("c{i}"), Catch { loopback: None, cancel });
        }
        assert_eq!(all.order.len(), MOST);
        assert!(!all.by_id.contains_key("c0"));
        assert!(*first.unwrap().borrow());
    }
}
