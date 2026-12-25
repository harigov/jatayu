//! This phone's notifications: the page's commands, and telling the computer
//! how to reach the phone.
//!
//! The system shows the notifications; this decides whether it may, and keeps
//! the computer able to push to the phone through Apple on an iPhone or through
//! Google's FCM on Android (both through the project's relay, or on an iPhone
//! with the person's own Apple key). The person's switch is in `phone.json`
//! ([`super::notify::NotifyConfig`]), on until turned off. Nothing here shows
//! the system's question except `set_phone_notify` turning the switch on, and
//! `sync_phone_notify` -- run at start, after pairing and every ten minutes --
//! never does. The rules are in `super::notify`;
//! `docs/plans/phone-notifications.md` is the contract.

use std::sync::Arc;
use std::time::Duration;

use jatayu_phone::{Later, NotifyPermission, PhoneExt, Post, PushKeys, PushToken, VoipToken};
use jatayu_service::Ctx;
use jatayu_service::arrivals::{FRESH_INDIVIDUAL_CAP, SEVERAL_SOON};
use jatayu_service::error::{CommandError, CommandResult, codes};
use jatayu_service::push::{HIDDEN_TITLE, HIDDEN_WORDS, HeldReminder, Preview, collapse_id, relay};
use jiff::Timestamp;
use serde::Deserialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use super::native::{NATIVE_LIMIT, ask, native_error};
use super::notify::{
    KeptPass, NotifyConfig, PhoneNotify, Registered, clean_url, holding, must_tell,
};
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
    "Notifications are off for Jatayu in this phone’s settings. Turn them on there to get them";
const NOT_SUPPORTED: &str = "This phone can’t show notifications";
const OLD_COMPUTER: &str = "Update Jatayu on your computer to get notifications on this phone";
const NO_ANSWER: &str = "The computer didn’t answer in time";
const NO_ANDROID_SERVICE: &str = "Android needs Jatayu’s notification service, and this build \
     has no address for it. Update Jatayu on your computer, or use the web app on this phone";

/// The relay's name for each kind of push.
const APPLE: &str = "ios";
const APPLE_VOIP: &str = "ios-voip";
const GOOGLE: &str = "android";

fn ctx() -> Ctx {
    Ctx::window(ORIGIN)
}

/// A closed app can be reached: an iPhone through Apple, an Android through
/// Google's FCM.
fn pushes() -> bool {
    matches!(platform::NAME, "ios" | "android")
}

/// Reminders and events can be scheduled on the phone itself: an iPhone's
/// notifications, which the system keeps while the app is closed. Android's
/// are posted by the app while it runs.
fn schedules() -> bool {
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

pub(super) async fn permission(app: &AppHandle) -> NotifyPermission {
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

/// `title` and `body` as this phone shows them: themselves, the title alone
/// where the words are `private` and its person asked for care, or only that
/// there is something, when that is what they chose. Android, which has no
/// choice between the first two, shows the words.
pub(crate) fn shown(app: &AppHandle, title: &str, body: &str, private: bool) -> (String, String) {
    match app.state::<Shell>().snapshot().notify.preview {
        Preview::Hidden => (HIDDEN_TITLE.into(), HIDDEN_WORDS.into()),
        Preview::Careful if private && schedules() => (title.into(), String::new()),
        Preview::Full | Preview::Careful => (title.into(), body.into()),
    }
}

/// Whether the notification the page calls `key` is a reminder this phone is
/// showing by itself just now.
pub(crate) fn holds(app: &AppHandle, key: &str) -> bool {
    let now = Timestamp::now();
    let held = app.state::<Shell>().snapshot().notify.held;
    if key == SEVERAL_SOON {
        // The computer's one line for many events at once: each is up here.
        return held.iter().filter(|h| h.just_shown(&h.key, now)).count() > FRESH_INDIVIDUAL_CAP;
    }
    held.iter().any(|h| h.just_shown(key, now))
}

/// A reminder as the computer gives it (`jatayu_service::reminders::PhoneReminder`).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Coming {
    key: String,
    at: Timestamp,
    title: String,
    body: Option<String>,
    url: String,
    private: bool,
    quiet: bool,
}

/// Schedule what is coming up, and tell the computer which so that it does not
/// push those too. With no answer from the computer, what was scheduled before
/// stands: that is what it is for.
async fn schedule(app: &AppHandle) {
    let shell = app.state::<Shell>();
    let config = shell.snapshot().notify;
    let Some(remote) = remote(app) else { return };
    let Some(registered) = config.registered.clone().filter(|r| r.server == server_of(&remote))
    else {
        return;
    };
    let mut coming: Vec<Coming> = Vec::new();
    if config.reminders {
        let answer = call(Session::Remote(remote.clone()), "phone_reminders", json!({})).await;
        let listed = answer
            .map_err(|e| e.message)
            .and_then(|a| serde_json::from_value(a).map_err(|e| e.to_string()));
        match listed {
            Ok(listed) => coming = listed,
            Err(error) => {
                tracing::debug!(%error, "phone: the computer did not say what is coming up");
                return;
            }
        }
    }
    let next: Vec<HeldReminder> =
        coming.iter().map(|c| HeldReminder { key: c.key.clone(), at: c.at }).collect();
    let items = later(app, coming);
    let tell = async |held: &[HeldReminder]| {
        let args = json!({ "endpoint": registered.token, "held": held });
        let told = call(Session::Remote(remote.clone()), "hold_phone_reminders", args).await;
        if let Err(e) = &told {
            tracing::debug!(error = %e.message, "phone: the computer was not told what is scheduled");
        }
        told.is_ok()
    };
    let holding = holding(&config.held, &next, Timestamp::now());
    // Before this phone lets go of one, the computer is to know that it is the
    // computer's again: told only after, and the telling lost, nobody would
    // say it. Until it can be told, what is scheduled stands.
    if let Some(first) = &holding.first
        && !tell(first).await
    {
        return;
    }
    if put_up(app, items, holding.after.clone()).await {
        tell(&holding.after).await;
    }
}

/// What is coming up, as the system's scheduled notifications.
fn later(app: &AppHandle, coming: Vec<Coming>) -> Vec<Later> {
    coming
        .into_iter()
        .map(|c| {
            let body = c.body.unwrap_or_default();
            let (title, body) = shown(app, &c.title, &body, c.private);
            let post = Post {
                // An event can have several, each its own. Cleared by what is
                // before the dash.
                id: format!("{}-{}", collapse_id(&c.key), c.at.as_second()),
                title,
                body: Some(body).filter(|b| !b.is_empty()),
                url: clean_url(&c.url),
                quiet: c.quiet,
            };
            Later { post, at: c.at.as_second(), private: c.private }
        })
        .collect()
}

/// [`schedule`] for a vault this phone keeps itself
/// (`docs/plans/phone-own-vault.md`): its own service says what is coming up,
/// on iPhones and Android alike, and there is no computer to tell. What is
/// scheduled is still kept as held, so that the service's own notice of the
/// same reminder, raised when the app next runs, is not shown a second time
/// ([`holds`]). Called on the timer, when the app goes behind, and after a
/// background pass.
pub(crate) async fn schedule_here(app: &AppHandle) {
    let config = app.state::<Shell>().snapshot().notify;
    let Some(service) = app.state::<AppState>().local_service() else { return };
    if service.get().is_none_or(|vault| !vault.is_unlocked()) {
        return;
    }
    let mut coming: Vec<Coming> = Vec::new();
    if config.reminders {
        let answer = call(Session::Local(service), "phone_reminders", json!({})).await;
        let listed = answer
            .map_err(|e| e.message)
            .and_then(|a| serde_json::from_value(a).map_err(|e| e.to_string()));
        match listed {
            Ok(listed) => coming = listed,
            Err(error) => {
                tracing::debug!(%error, "phone: this vault did not say what is coming up");
                return;
            }
        }
    }
    let held: Vec<HeldReminder> =
        coming.iter().map(|c| HeldReminder { key: c.key.clone(), at: c.at }).collect();
    put_up(app, later(app, coming), held).await;
}

/// Have the system show `items` in place of what was scheduled before, and
/// keep that they are `held`. Whether it did.
async fn put_up(app: &AppHandle, items: Vec<Later>, held: Vec<HeldReminder>) -> bool {
    let done = ask(app, Some(NATIVE_LIMIT), |app| async move {
        app.phone().schedule_notifications(items).await
    })
    .await;
    match done {
        Ok(()) => {
            app.state::<Shell>().change_quietly(|c| c.notify.held = held);
            true
        }
        Err(e) => {
            tracing::warn!(error = %e, "phone: reminders could not be scheduled");
            false
        }
    }
}

/// Show nothing by itself any more: the switch is off, or the computer these
/// came from has been left. Whatever system put them up -- an iPhone for a
/// computer's vault, either for the phone's own ([`schedule_here`]) -- is
/// what holds some.
async fn unschedule(app: &AppHandle) {
    if !app.state::<Shell>().snapshot().notify.held.is_empty() {
        put_up(app, Vec::new(), Vec::new()).await;
    }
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
        preview: config.preview,
        reminders: config.reminders,
        relayed: match config.registered.as_ref().filter(|_| held) {
            Some(registered) => registered.relayed,
            None => pushes() && relay::url().is_some(),
        },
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
    unschedule(app).await;
    shell.change_quietly(|c| c.notify.part());
    if let Some(remote) = remote(app) {
        settle_left(app, Some(&server_of(&remote))).await;
    }
}

/// Which of the phone's pushes a relay pass is kept for.
#[derive(Clone, Copy)]
enum PassSlot {
    /// Ordinary notifications: the phone's alert token, or its FCM token.
    Alert,
    /// Calls on an iPhone: the PushKit VoIP token.
    Voip,
}

fn kept_pass(config: &NotifyConfig, slot: PassSlot) -> Option<&KeptPass> {
    match slot {
        PassSlot::Alert => config.pass.as_ref(),
        PassSlot::Voip => config.voip_pass.as_ref(),
    }
}

fn put_pass(config: &mut NotifyConfig, slot: PassSlot, kept: Option<KeptPass>) {
    match slot {
        PassSlot::Alert => config.pass = kept,
        PassSlot::Voip => config.voip_pass = kept,
    }
}

/// The keys to seal this phone's pushes with, or none in a build that cannot
/// open what is sealed.
async fn push_keys(app: &AppHandle) -> Result<Option<PushKeys>, String> {
    ask(app, Some(NATIVE_LIMIT), |app| async move { app.phone().push_keys().await })
        .await
        .map_err(|e| e.to_string())
}

/// The relay's pass for `token` on `platform`, kept or new.
async fn relay_pass(
    app: &AppHandle,
    relay_url: &str,
    platform: &str,
    token: &str,
    sandbox: bool,
    slot: PassSlot,
) -> Result<relay::Pass, String> {
    let shell = app.state::<Shell>();
    let now = Timestamp::now();
    let config = shell.snapshot().notify;
    let kept = kept_pass(&config, slot)
        .filter(|k| k.works(relay_url, platform, token, sandbox, now))
        .cloned();
    if let Some(kept) = kept.as_ref().filter(|k| !k.ending(now)) {
        return Ok(kept.pass.clone());
    }
    let pass = match (relay::register(relay_url, platform, token, sandbox).await, kept) {
        (Ok(pass), _) => pass,
        // Due to be replaced, and good until it is.
        (Err(_), Some(kept)) => return Ok(kept.pass),
        (Err(e), None) => return Err(e),
    };
    let kept = KeptPass {
        relay: relay_url.into(),
        platform: platform.into(),
        token: token.into(),
        sandbox,
        pass: pass.clone(),
    };
    shell.change_quietly(|c| put_pass(&mut c.notify, slot, Some(kept)));
    Ok(pass)
}

/// What `tell` got back: the computer's answer, why the phone may still be
/// out of reach, and the VoIP token actually given to it (none when a VoIP
/// trouble left it out).
struct Told {
    answer: serde_json::Value,
    out_of_reach: Option<String>,
    voip: Option<String>,
}

/// Write this phone into the computer's list, as it is to be reached now. With
/// no pass to be had it is written without one, for a computer that has a key
/// of the person's own, and the reason is answered too where that leaves the
/// phone out of reach: the reminders it shows by itself need no relay. An
/// Android phone has no key of its own to fall back on, so it needs the relay
/// and the keys to seal with.
async fn tell(
    app: &AppHandle,
    remote: &Arc<Remote>,
    platform: &str,
    token: &PushToken,
    voip: Option<&VoipToken>,
) -> Result<Told, String> {
    let shell = app.state::<Shell>();
    let android = platform == "android";
    let relay_url = relay::url().filter(|_| token.topic == relay::APP);
    if android && relay_url.is_none() {
        return Err(NO_ANDROID_SERVICE.to_string());
    }
    let keys = match relay_url {
        Some(_) => push_keys(app).await?,
        None => None,
    };
    if android && keys.is_none() {
        return Err(NO_ANDROID_SERVICE.to_string());
    }
    let has_keys = keys.is_some();
    let (relayed, no_pass) = match (relay_url, keys) {
        (Some(relay_url), Some(keys)) => {
            let pass_platform = if android { GOOGLE } else { APPLE };
            match relay_pass(
                app,
                relay_url,
                pass_platform,
                &token.token,
                token.sandbox,
                PassSlot::Alert,
            )
            .await
            {
                Ok(pass) => (Some((pass.pass, keys)), None),
                Err(e) if android => return Err(e),
                Err(e) => (None, Some(e)),
            }
        }
        _ => (None, None),
    };
    let mut voip_sent = None;
    let mut voip_pass = None;
    if let Some(voip) = voip.filter(|_| !android) {
        if let (Some(relay_url), true) = (relay_url, has_keys) {
            match relay_pass(app, relay_url, APPLE_VOIP, &voip.token, token.sandbox, PassSlot::Voip)
                .await
            {
                Ok(pass) => {
                    voip_pass = Some(pass.pass);
                    voip_sent = Some(voip.token.clone());
                }
                // Ordinary notifications still go to the computer; VoIP is
                // tried again on the next pass.
                Err(e) => {
                    tracing::info!(error = %e, "phone: the VoIP token was not registered with the relay");
                }
            }
        } else {
            voip_sent = Some(voip.token.clone());
        }
    }
    let config = shell.snapshot();
    let mut args = json!({
        "token": token.token,
        "topic": token.topic,
        "sandbox": token.sandbox,
        "platform": platform,
        "label": shell.device(&config),
        "preview": config.notify.preview,
    });
    if let Some((pass, keys)) = relayed {
        args["pass"] = pass.into();
        args["p256dh"] = keys.p256dh.into();
        args["auth"] = keys.auth.into();
    }
    if let Some(voip) = &voip_sent {
        args["voip"] = voip.clone().into();
        if let Some(pass) = voip_pass {
            args["voipPass"] = pass.into();
        }
    }
    let answer = call(Session::Remote(remote.clone()), "add_app_phone", args)
        .await
        .map_err(|e| told_wrong(&e))?;
    let out_of_reach = no_pass.filter(|_| answer["reachable"] != true);
    Ok(Told { answer, out_of_reach, voip: voip_sent })
}

/// Make the computer's list of phones, and this phone's registration with
/// Apple or Google, match what is chosen and allowed. Asks the person nothing.
/// An error is a sentence for the settings page. `again` writes the phone into
/// the computer's list even when it was lately: the list is the computer's,
/// and may have lost the phone since (removed there, a vault restored).
async fn reconcile(app: &AppHandle, again: bool) -> Result<(), String> {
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
    let platform_name = platform::NAME;
    if platform_name == "android" && relay::url().is_none() {
        return Err(NO_ANDROID_SERVICE.to_string());
    }
    let token = ask(app, Some(CALL_LIMIT), |app| async move { app.phone().register_push().await })
        .await
        .map_err(|e| e.to_string())?;
    let voip = if platform_name == "ios" {
        match ask(app, Some(CALL_LIMIT), |app| async move { app.phone().register_voip().await })
            .await
        {
            Ok(voip) => Some(voip),
            Err(e) => {
                tracing::info!(error = %e, "phone: no VoIP token; calls will not ring the call screen");
                // A VoIP trouble must not keep ordinary notifications from
                // settling: keep the token told before, if there was one.
                config
                    .registered
                    .as_ref()
                    .and_then(|r| r.voip.clone())
                    .map(|token| VoipToken { token })
            }
        }
    } else {
        None
    };
    let server = server_of(&remote);
    let now = Timestamp::now();
    let voip_token = voip.as_ref().map(|v| v.token.as_str());
    if !again && !must_tell(config.registered.as_ref(), &token.token, voip_token, &server, now) {
        return Ok(());
    }
    let mut told = tell(app, &remote, platform_name, &token, voip.as_ref()).await?;
    if told.answer["newPass"] == true {
        // The relay would not take the pass the computer had.
        shell.change_quietly(|c| {
            c.notify.pass = None;
            c.notify.voip_pass = None;
        });
        told = tell(app, &remote, platform_name, &token, voip.as_ref()).await?;
    }
    let phone = told.answer.get("id").and_then(|id| id.as_str()).map(str::to_string);
    // Or will be, once the relay answers: no key is wanted meanwhile.
    let relayed = told.answer["relayed"] == true || told.out_of_reach.is_some();
    // Out of reach for now, it is told again on the next pass.
    let at = if told.out_of_reach.is_some() { Timestamp::UNIX_EPOCH } else { now };
    let held = Registered {
        token: token.token,
        voip: told.voip,
        server: server.clone(),
        at,
        phone,
        relayed,
    };
    shell.change_quietly(|c| c.notify.hold(held));
    // A token Apple replaced would otherwise stay in this computer's list.
    settle_left(app, Some(&server)).await;
    told.out_of_reach.map_or(Ok(()), Err)
}

/// [`reconcile`], and keep how it went for the page.
async fn settle(app: &AppHandle, tell: bool) {
    let problem = reconcile(app, tell).await.err();
    if let Some(problem) = &problem {
        tracing::info!(%problem, "phone: notifications are not working");
    }
    app.state::<Shell>().change_quietly(|c| c.notify.problem = problem.unwrap_or_default());
    // A vault on this phone schedules its own reminders, on either system;
    // one on a computer has them scheduled here on an iPhone, which keeps
    // them while the app is closed (an Android posts them while it runs).
    if remote(app).is_none() {
        schedule_here(app).await;
    } else if schedules() {
        schedule(app).await;
    }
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
    super::calls::start(app);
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
/// asked, registering with Apple or Google and telling the computer -- or off,
/// which takes the phone off the computer's list and shows nothing more.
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
            tracing::debug!(error = %e, "phone: the push service was not told to stop");
        }
    }
    Ok(view(&app).await)
}

/// Choose how much of a notification this phone shows. What the phone itself
/// decides changes at once, reminders it has scheduled among it; a computer that cannot be told now is told on a
/// later pass, and the page says so meanwhile.
#[tauri::command]
pub async fn set_phone_preview(app: AppHandle, preview: Preview) -> CommandResult<PhoneNotify> {
    let shell = app.state::<Shell>();
    let _gate = shell.hold_notify().await;
    ask(&app, Some(NATIVE_LIMIT), move |app| async move {
        let hidden = (preview == Preview::Hidden).then_some((HIDDEN_TITLE, HIDDEN_WORDS));
        app.phone().show_words(hidden, preview == Preview::Careful).await
    })
    .await
    .map_err(native_error)?;
    shell.change(|c| {
        c.notify.preview = preview;
        // Until the computer has been told, its note of this phone is old.
        c.notify.registered.iter_mut().for_each(|r| r.at = Timestamp::UNIX_EPOCH);
    })?;
    settle(&app, true).await;
    // The session on the lock screen says as much as was chosen, at once.
    super::sitting::show(&app).await;
    Ok(view(&app).await)
}

/// Choose whether this phone shows reminders and events by itself. Those it has
/// scheduled go once the computer knows they are its own again.
#[tauri::command]
pub async fn set_phone_reminders(app: AppHandle, on: bool) -> CommandResult<PhoneNotify> {
    let shell = app.state::<Shell>();
    let _gate = shell.hold_notify().await;
    shell.change(|c| c.notify.reminders = on)?;
    settle(&app, true).await;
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
    let ids: Vec<String> = keys.iter().map(|k| collapse_id(k)).collect();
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
        unschedule(app).await;
        shell.change_quietly(|c| c.notify.part());
    }
    settle_left(app, Some(id)).await;
    gate
}
