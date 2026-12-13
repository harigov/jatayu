//! Notifications on the person's phone from the web app on its home screen:
//! Web Push.
//!
//! A phone (or any browser) that has the web app open over the tailnet can
//! ask for notifications: its browser makes a key pair and a secret, and
//! asks its push service -- Apple's for an iPhone, Google's for Android
//! Chrome -- for an address that reaches it. The page hands those to
//! [`Service::add_phone`], which keeps them, sealed, beside this vault's own
//! signing key ([`crypto::Vapid`]) in one secret
//! (`Vault::push_secret`). To notify the phone, the service seals the
//! message for that browser alone ([`crypto::encrypt`]), signs a token
//! saying it is this vault sending, and posts both to that address. The
//! push service wakes the phone and the web app's service worker
//! (`ui/public/sw.js`) opens the message and shows it.
//!
//! # Decided here
//!
//! - **Outbound only.** The web app itself stays reachable only on the
//!   tailnet; this module only ever *sends*, to a push service on the open
//!   internet ([`crate::http::public_client`]), and only to an address on a
//!   known push service's host ([`endpoint_audience`]) -- a subscription
//!   that named anything else would be a way to make this machine post to
//!   an address of somebody's choosing.
//! - **What the push service sees** is that this server sent that phone a
//!   push, when, and about how big. The words are sealed for the phone; and
//!   what goes on a lock screen follows the notices' rule (no private words:
//!   `notices::channels::may_show_words`).
//! - **The contact** a push service may write to about misuse is the
//!   project's address ([`SUBJECT`]), never the person's.
//! - **No Apple or Google account.** The signing key is made here, the first
//!   time a phone asks for it.
//! - **A phone that is gone** -- the app removed, notifications turned off
//!   -- is answered "gone" (404 or 410) by its push service, and forgotten.
//!
//! Calls ride on the same pushes: see [`calls`].
//!
//! The phone app is the other kind of phone: Apple's push service takes its
//! notifications, signed with a key of the person's own ([`apns`]). The app
//! is reachable only once that key is saved, and for as long as its device
//! is still paired ([`Service::set_device_check`]).

mod apns;
pub(crate) mod calls;
pub(crate) mod crypto;

use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

pub use apns::collapse_id;
use jatayu_core::{ConversationId, Vault};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::error::{CommandError, CommandResult, codes};
use crate::service::{Service, blocking};
use crypto::Vapid;

pub(crate) use calls::Calls;
pub use calls::RingAction;

/// Who a push service may contact about these pushes: the project, which is
/// what every server running it has in common, and nothing of the person's.
pub(crate) const SUBJECT: &str = "https://github.com/harigov/jatayu";

/// The most phones and browsers one vault keeps for pushes. More than a
/// person has; a page that subscribes in a loop does not grow the list
/// without end.
pub(crate) const MAX_PHONES: usize = 20;

/// The longest a phone's name may be, in characters.
const MAX_LABEL_CHARS: usize = 60;

/// Pushes refused in a row (not "gone") after which a phone no longer
/// counts as a way to reach the person: the router goes to the chat
/// instead, while pushes are still tried.
const UNREACHABLE_AFTER: u32 = 3;

/// How long one push service may take to take a push.
const SEND_TIMEOUT: Duration = Duration::from_secs(15);

/// The most a push's text may be, in bytes: push services take 4 KB of
/// sealed payload, and the sealing adds 103 bytes.
const MAX_PAYLOAD_BYTES: usize = 3_000;

/// The longest a notification's body may be, in characters.
const MAX_BODY_CHARS: usize = 500;

/// Push services a phone's push address may be on. Apple's for Safari on an
/// iPhone, an iPad or a Mac; Google's for Chrome, Android's browsers and
/// Edge on Android; Mozilla's for Firefox; Microsoft's for Edge on Windows.
const PUSH_SERVICES: &[&str] = &[
    "fcm.googleapis.com",
    "android.googleapis.com",
    ".push.apple.com",
    ".push.services.mozilla.com",
    ".notify.windows.com",
];

/// What the vault keeps: the signing key and the phones.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    /// The VAPID key, as a PKCS#8 document in base64url.
    key: String,
    #[serde(default)]
    phones: Vec<Phone>,
    /// The person's own Apple key, for the phone app's pushes.
    #[serde(default)]
    apple: Option<AppleKey>,
}

/// The key Apple's push service is signed in with.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppleKey {
    key_id: String,
    team_id: String,
    /// The `.p8` file's PKCS#8 document, base64url.
    key: String,
}

impl std::fmt::Debug for AppleKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppleKey")
            .field("key_id", &self.key_id)
            .field("team_id", &self.team_id)
            .finish_non_exhaustive()
    }
}

/// Which Apple key is kept, as Settings shows it: never the key.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ApplePushKey {
    pub key_id: String,
    pub team_id: String,
}

impl From<&AppleKey> for ApplePushKey {
    fn from(key: &AppleKey) -> Self {
        Self { key_id: key.key_id.clone(), team_id: key.team_id.clone() }
    }
}

/// What a phone is: a browser with the web app, or the phone app.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum PhoneKind {
    #[default]
    #[serde(rename = "web")]
    Web,
    #[serde(rename = "app")]
    Apple,
}

/// One phone or browser that asked for notifications.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Phone {
    id: String,
    /// Where its push service takes pushes for it.
    endpoint: String,
    /// Its browser's P-256 key, base64url.
    p256dh: String,
    /// Its browser's authentication secret, base64url.
    auth: String,
    label: String,
    added: Timestamp,
    #[serde(default)]
    last_ok: Option<Timestamp>,
    /// Pushes refused in a row (not "gone": those forget it at once).
    #[serde(default)]
    failures: u32,
    /// For the phone app, `endpoint` is its device token in lower-case hex,
    /// and `p256dh` and `auth` are empty.
    #[serde(default)]
    kind: PhoneKind,
    /// The phone app's bundle id: Apple's name for which app it is.
    #[serde(default)]
    topic: Option<String>,
    /// Whether Apple's development environment knows the token.
    #[serde(default)]
    sandbox: bool,
    /// The paired device that registered it: unpaired, it gets nothing more.
    #[serde(default)]
    device: Option<String>,
}

/// A phone, as Settings shows it: never its address or keys.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PushPhone {
    pub id: String,
    pub label: String,
    pub added: Timestamp,
    pub last_ok: Option<Timestamp>,
    pub kind: PhoneKind,
    /// Whether a push to it is tried and not being refused: for the app,
    /// also that Apple's key is saved and its device is still paired.
    pub reachable: bool,
}

impl PushPhone {
    fn of(p: &Phone, reachable: bool) -> Self {
        Self {
            id: p.id.clone(),
            label: p.label.clone(),
            added: p.added,
            last_ok: p.last_ok,
            kind: p.kind,
            reachable,
        }
    }
}

/// What a push says, as the service worker reads it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Payload {
    pub kind: PayloadKind,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// A newer notification with the same tag replaces the older one on the
    /// phone: a notice's key, or a call's id.
    pub tag: String,
    /// Where the app opens when the notification is tapped.
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call: Option<String>,
    /// A ringing call's secret, for the service worker's "Decline" and for
    /// the page opening on it while its person signs in -- see
    /// [`calls`]. Only ever inside the sealed push.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversation: Option<ConversationId>,
    /// The notice it is, for a tap to open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice: Option<jatayu_core::NoticeId>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum PayloadKind {
    Notice,
    Call,
    MissedCall,
    Test,
}

/// How hard the push service should try to wake the phone now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Urgency {
    /// The phone app only, without a sound or lighting the screen: quiet
    /// hours. A browser's push cannot be silent, so it is sent none.
    Quiet,
    Normal,
    High,
}

impl Urgency {
    fn header(self) -> &'static str {
        match self {
            Urgency::Quiet | Urgency::Normal => "normal",
            Urgency::High => "high",
        }
    }
}

/// How a push to one phone went.
#[derive(Debug)]
enum Sent {
    Ok,
    /// Taken by the other one of Apple's two environments: it is remembered.
    OkOther,
    /// Its push service no longer knows it: forget it.
    Gone,
    /// Its device was unpaired: forget it, quietly.
    Unpaired,
    /// Not sent: nothing about it is wrong.
    Skipped,
    /// Not sent, and not for anything about the phone: its push service was
    /// not reached, or is in trouble.
    Unsent(String),
    Failed(String),
}

/// Whether a phone's device is still paired.
pub(crate) type DeviceCheck = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// What was counted for a vault: the browsers that are reachable, and the
/// devices of the phone apps that are, so a device unpaired since is not
/// counted ([`Phones::paired`]).
#[derive(Clone)]
struct Counted {
    /// The vault it was counted for, by address.
    vault: usize,
    web: usize,
    apps: Vec<Option<String>>,
}

/// The service's side of pushes: one writer at a time to the stored list,
/// and the count of phones, kept so the router need not unseal the list on
/// every pass.
#[derive(Default)]
pub(crate) struct Phones {
    write: Mutex<()>,
    count: Mutex<Option<Counted>>,
    /// Asks whether a paired device still is.
    device_check: RwLock<Option<DeviceCheck>>,
    /// Where Apple's push service is.
    apple: RwLock<apns::Apple>,
    /// The token Apple's pushes are signed in with.
    provider: Mutex<Option<apns::Provider>>,
    /// When the app was last touched on a phone or in a browser: a paired
    /// device's or the web app's `touch`. The router does not push to a phone
    /// whose person is using the app on it.
    touched: Mutex<Option<Timestamp>>,
    pub(crate) calls: Calls,
}

impl Phones {
    /// Keep what `phones` come to for this vault. `key`: whether Apple's key
    /// is saved, without which no app is reachable.
    fn remember(&self, vault: &Arc<Vault>, phones: &[Phone], key: bool) -> Counted {
        let live = |p: &&Phone| p.failures < UNREACHABLE_AFTER;
        let web = phones.iter().filter(|p| p.kind == PhoneKind::Web).filter(live).count();
        let apps = if key {
            phones
                .iter()
                .filter(|p| p.kind == PhoneKind::Apple)
                .filter(live)
                .map(|p| p.device.clone())
                .collect()
        } else {
            Vec::new()
        };
        let counted = Counted { vault: Arc::as_ptr(vault) as usize, web, apps };
        *self.count.lock().unwrap_or_else(|e| e.into_inner()) = Some(counted.clone());
        counted
    }

    /// How many of these phone apps' devices are still paired.
    fn paired_count(&self, apps: &[Option<String>]) -> usize {
        apps.iter().filter(|device| self.paired(device.as_deref())).count()
    }

    /// Whether `device` is still paired. A phone that was not registered by
    /// a paired device, or with no check installed, counts as paired.
    fn paired(&self, device: Option<&str>) -> bool {
        let Some(device) = device else { return true };
        let check = self.device_check.read().unwrap_or_else(|e| e.into_inner()).clone();
        check.is_none_or(|check| check(device))
    }

    /// Whether a push to `p` is tried and goes unrefused.
    fn reachable(&self, p: &Phone, key: bool) -> bool {
        p.failures < UNREACHABLE_AFTER
            && match p.kind {
                PhoneKind::Web => true,
                PhoneKind::Apple => key && self.paired(p.device.as_deref()),
            }
    }

    /// The app was used on a phone or in a browser just now.
    pub(crate) fn touched_at(&self, at: Timestamp) {
        *self.touched.lock().unwrap_or_else(|e| e.into_inner()) = Some(at);
    }

    /// When the app was last used on a phone or in a browser.
    pub(crate) fn last_touched(&self) -> Option<Timestamp> {
        *self.touched.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The push service's origin, for a phone's push address: the token's
/// audience. Refuses an address that is not https on one of
/// [`PUSH_SERVICES`], or that carries a name, a password or a port.
pub(crate) fn endpoint_audience(endpoint: &str) -> Result<String, String> {
    let refused = || "That is not a push service this app sends to.".to_string();
    let url = reqwest::Url::parse(endpoint).map_err(|_| refused())?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return Err(refused());
    }
    if url.port().is_some_and(|p| p != 443) {
        return Err(refused());
    }
    let host = url.host_str().ok_or_else(refused)?.to_ascii_lowercase();
    let known = PUSH_SERVICES.iter().any(|service| match service.strip_prefix('.') {
        Some(domain) => host.ends_with(service) && host.len() > domain.len() + 1,
        None => host == *service,
    });
    if !known {
        return Err(refused());
    }
    Ok(format!("https://{host}"))
}

fn read(vault: &Vault) -> CommandResult<Option<Stored>> {
    let Some(bytes) = vault.push_secret()? else { return Ok(None) };
    serde_json::from_slice(&bytes).map(Some).map_err(|e| {
        CommandError::new(codes::INTERNAL, format!("the push settings could not be read: {e}"))
    })
}

fn write(vault: &Vault, stored: &Stored) -> CommandResult<()> {
    let bytes = serde_json::to_vec(stored)
        .map_err(|e| CommandError::new(codes::INTERNAL, e.to_string()))?;
    vault.save_push_secret(&bytes)?;
    Ok(())
}

/// The stored state with a key, made now if there was none.
fn with_key(vault: &Vault) -> CommandResult<Stored> {
    if let Some(stored) = read(vault)? {
        return Ok(stored);
    }
    let pkcs8 = Vapid::generate().map_err(|e| CommandError::new(codes::INTERNAL, e))?;
    let stored = Stored { key: crypto::encode_b64(&pkcs8), phones: Vec::new(), apple: None };
    write(vault, &stored)?;
    Ok(stored)
}

fn vapid(stored: &Stored) -> Result<Vapid, String> {
    let pkcs8 = crypto::decode_b64(&stored.key)
        .ok_or_else(|| "the key for push notifications could not be read".to_string())?;
    Vapid::from_pkcs8(&pkcs8)
}

/// `text` cut to at most `max` characters, on a character boundary, with
/// an ellipsis when anything was cut.
pub(crate) fn clip(text: &str, max: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// The push's text, kept under what a push service takes: the body is cut
/// shorter until it fits.
fn encode(payload: &Payload) -> Result<Vec<u8>, String> {
    fit(payload, MAX_PAYLOAD_BYTES, |p| serde_json::to_vec(p).map_err(|e| e.to_string()))
}

/// `payload` as `write` makes it, cut until the whole of it is at most
/// `limit` bytes.
fn fit(
    payload: &Payload,
    limit: usize,
    write: impl Fn(&Payload) -> Result<Vec<u8>, String>,
) -> Result<Vec<u8>, String> {
    let mut payload = payload.clone();
    payload.body = payload.body.map(|b| clip(&b, MAX_BODY_CHARS));
    payload.title = clip(&payload.title, 120);
    loop {
        let bytes = write(&payload)?;
        if bytes.len() <= limit {
            return Ok(bytes);
        }
        match payload.body.as_deref() {
            Some(body) if body.chars().count() > 20 => {
                let shorter = body.chars().count() / 2;
                payload.body = Some(clip(body, shorter));
            }
            _ => {
                payload.body = None;
                let bytes = write(&payload)?;
                return if bytes.len() <= limit {
                    Ok(bytes)
                } else {
                    Err("the notification is too long to send".into())
                };
            }
        }
    }
}

/// Post one sealed push to one phone.
async fn send_one(
    vapid: &Vapid,
    phone: &Phone,
    text: &[u8],
    ttl: u32,
    urgency: Urgency,
    topic: Option<&str>,
    now: Timestamp,
) -> Sent {
    let audience = match endpoint_audience(&phone.endpoint) {
        Ok(audience) => audience,
        // Kept from before a rule changed: never sent to.
        Err(_) => return Sent::Gone,
    };
    let (Some(ua_public), Some(auth)) =
        (crypto::decode_b64(&phone.p256dh), crypto::decode_b64(&phone.auth))
    else {
        return Sent::Gone;
    };
    let body = match crypto::encrypt(&ua_public, &auth, text) {
        Ok(body) => body,
        Err(why) => return Sent::Failed(why),
    };
    let authorization = match vapid.authorization(&audience, SUBJECT, now) {
        Ok(a) => a,
        Err(why) => return Sent::Failed(why),
    };
    let client = match crate::http::public_client() {
        Ok(client) => client,
        Err(e) => return Sent::Failed(e.message),
    };
    let mut request = client
        .post(&phone.endpoint)
        .timeout(SEND_TIMEOUT)
        .header("TTL", ttl.to_string())
        .header("Urgency", urgency.header())
        .header("Content-Encoding", "aes128gcm")
        .header("Content-Type", "application/octet-stream")
        .header("Authorization", authorization)
        .body(body);
    if let Some(topic) = topic {
        request = request.header("Topic", topic);
    }
    match request.send().await {
        Ok(response) => match response.status().as_u16() {
            200..=299 => Sent::Ok,
            404 | 410 => Sent::Gone,
            status => {
                let reason = response.text().await.unwrap_or_default();
                Sent::Failed(format!("its push service answered {status}: {}", clip(&reason, 200)))
            }
        },
        Err(e) => Sent::Failed(format!("its push service could not be reached: {e}")),
    }
}

/// Settings' name for a phone, from what the page says it is.
fn label_of(label: &str) -> String {
    let label: String = label.chars().filter(|c| !c.is_control()).collect();
    let label = clip(&label, MAX_LABEL_CHARS);
    if label.is_empty() { "A phone or browser".to_string() } else { label }
}

/// What a push came to.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Pushed {
    /// How many phones took it.
    pub took: usize,
    /// Whether one of them is the phone app.
    pub app_took: bool,
}

impl Service {
    /// Ask `check` whether a device is still paired, before the phone app
    /// registered from it is counted or pushed to. It is called with no lock
    /// of this module held.
    pub fn set_device_check(&self, check: DeviceCheck) {
        *self.phones.device_check.write().unwrap_or_else(|e| e.into_inner()) = Some(check);
    }

    /// What is counted for `vault`: read the first time for each vault, then
    /// answered from memory. A read that fails -- the vault locking in the
    /// middle -- is not remembered.
    fn counts(&self, vault: &Arc<Vault>) -> Option<Counted> {
        let here = Arc::as_ptr(vault) as usize;
        let kept = self.phones.count.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(counted) = kept.filter(|c| c.vault == here) {
            return Some(counted);
        }
        match read(vault) {
            Ok(stored) => {
                let key = stored.as_ref().is_some_and(|s| s.apple.is_some());
                let phones = stored.map(|s| s.phones).unwrap_or_default();
                Some(self.phones.remember(vault, &phones, key))
            }
            Err(e) => {
                tracing::debug!(error = %e.message, "the push settings could not be read");
                None
            }
        }
    }

    /// How many phones the person can be reached on by a push: browsers
    /// whose pushes are not being refused ([`UNREACHABLE_AFTER`]), and phone
    /// apps that are reachable ([`Service::phone_app_count`]). Reads the vault
    /// the first time for each vault, then answers from memory: run it on a
    /// blocking thread ([`blocking`]). A read that fails is answered 0.
    pub(crate) fn phone_count(&self, vault: &Arc<Vault>) -> usize {
        self.counts(vault).map_or(0, |c| c.web + self.phones.paired_count(&c.apps))
    }

    /// Whether any phone gets this vault's pushes, read on a blocking
    /// thread.
    pub(crate) async fn has_phone(self: &Arc<Self>) -> bool {
        let Some(vault) = self.get().filter(|v| v.is_unlocked()) else { return false };
        let service = self.clone();
        blocking(move || Ok(service.phone_count(&vault))).await.is_ok_and(|n| n > 0)
    }

    /// How many phones with the Jatayu app the person can be reached on: an
    /// Apple key is saved, the app's device is still paired, and Apple is not
    /// refusing its pushes. Read as [`Service::phone_count`] is.
    pub(crate) fn phone_app_count(&self, vault: &Arc<Vault>) -> usize {
        self.counts(vault).map_or(0, |c| self.phones.paired_count(&c.apps))
    }

    /// Whether a phone with the Jatayu app gets this vault's pushes, read on
    /// a blocking thread. See `docs/plans/phone-notifications.md`.
    pub(crate) async fn has_phone_app(self: &Arc<Self>) -> bool {
        let Some(vault) = self.get().filter(|v| v.is_unlocked()) else { return false };
        let service = self.clone();
        blocking(move || Ok(service.phone_app_count(&vault))).await.is_ok_and(|n| n > 0)
    }

    fn open_vault(&self) -> CommandResult<Arc<Vault>> {
        self.get()
            .filter(|v| v.is_unlocked())
            .ok_or_else(|| CommandError::new(codes::LOCKED, "the vault is locked"))
    }

    /// The public key a browser subscribes with, made the first time it is
    /// asked for.
    pub async fn push_public_key(self: &Arc<Self>) -> CommandResult<String> {
        let vault = self.open_vault()?;
        let service = self.clone();
        blocking(move || {
            let _writing = service.phones.write.lock().unwrap_or_else(|e| e.into_inner());
            let stored = with_key(&vault)?;
            vapid(&stored)
                .map(|v| v.public_key())
                .map_err(|e| CommandError::new(codes::INTERNAL, e))
        })
        .await
    }

    /// Keep a browser's subscription. The same address again (the page
    /// subscribing once more after an update) replaces its keys and name
    /// rather than adding a second phone.
    pub async fn add_phone(
        self: &Arc<Self>,
        endpoint: String,
        p256dh: String,
        auth: String,
        label: String,
    ) -> CommandResult<PushPhone> {
        endpoint_audience(&endpoint).map_err(|why| CommandError::new(codes::INVALID, why))?;
        let key = crypto::decode_b64(&p256dh).filter(|k| k.len() == 65 && k[0] == 4);
        let secret = crypto::decode_b64(&auth).filter(|a| a.len() == 16);
        if key.is_none() || secret.is_none() {
            return Err(CommandError::new(
                codes::INVALID,
                "That browser's notification keys could not be read.",
            ));
        }
        let vault = self.open_vault()?;
        let (service, now) = (self.clone(), self.now());
        blocking(move || {
            let _writing = service.phones.write.lock().unwrap_or_else(|e| e.into_inner());
            let mut stored = with_key(&vault)?;
            let label = label_of(&label);
            let existing = stored
                .phones
                .iter_mut()
                .find(|p| p.kind == PhoneKind::Web && p.endpoint == endpoint);
            let phone = match existing {
                Some(phone) => {
                    phone.p256dh = p256dh;
                    phone.auth = auth;
                    phone.label = label;
                    phone.failures = 0;
                    phone.clone()
                }
                None => {
                    check_room(&stored)?;
                    let phone = Phone {
                        id: uuid::Uuid::new_v4().simple().to_string(),
                        endpoint,
                        p256dh,
                        auth,
                        label,
                        added: now,
                        last_ok: None,
                        failures: 0,
                        kind: PhoneKind::Web,
                        topic: None,
                        sandbox: false,
                        device: None,
                    };
                    stored.phones.push(phone.clone());
                    phone
                }
            };
            write(&vault, &stored)?;
            service.remember_stored(&vault, &stored);
            Ok(PushPhone::of(&phone, service.phones.reachable(&phone, false)))
        })
        .await
    }

    /// Keep the phone app's address with Apple. `device` is the paired
    /// device that asks, if it is one: one device has one app entry, so a
    /// new address from it replaces the old, and the same address again
    /// replaces its entry (keeping its id and when it was added) and starts
    /// its refusals over.
    pub async fn add_app_phone(
        self: &Arc<Self>,
        device: Option<String>,
        token: String,
        topic: String,
        sandbox: bool,
        label: String,
    ) -> CommandResult<PushPhone> {
        let token = token.trim().to_ascii_lowercase();
        if !(64..=200).contains(&token.len())
            || !token.len().is_multiple_of(2)
            || !token.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(CommandError::new(
                codes::INVALID,
                "That is not a notification address Apple gave this phone.",
            ));
        }
        let topic = topic.trim().to_string();
        if topic.is_empty()
            || topic.len() > 155
            || !topic.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        {
            return Err(CommandError::new(
                codes::INVALID,
                "That is not a name Apple knows an app by.",
            ));
        }
        let vault = self.open_vault()?;
        let (service, now) = (self.clone(), self.now());
        blocking(move || {
            let _writing = service.phones.write.lock().unwrap_or_else(|e| e.into_inner());
            let mut stored = with_key(&vault)?;
            let label = label_of(&label);
            let same_device = |p: &Phone| device.is_some() && p.device == device;
            let at = stored.phones.iter().position(|p| {
                p.kind == PhoneKind::Apple && (p.endpoint == token || same_device(p))
            });
            let phone = match at {
                Some(i) => {
                    let phone = &mut stored.phones[i];
                    phone.endpoint = token;
                    phone.topic = Some(topic);
                    phone.sandbox = sandbox;
                    phone.label = label;
                    phone.device = device.clone();
                    phone.failures = 0;
                    phone.clone()
                }
                None => {
                    check_room(&stored)?;
                    let phone = Phone {
                        id: uuid::Uuid::new_v4().simple().to_string(),
                        endpoint: token,
                        p256dh: String::new(),
                        auth: String::new(),
                        label,
                        added: now,
                        last_ok: None,
                        failures: 0,
                        kind: PhoneKind::Apple,
                        topic: Some(topic),
                        sandbox,
                        device: device.clone(),
                    };
                    stored.phones.push(phone.clone());
                    phone
                }
            };
            // The same device's older entries, kept under another address.
            stored
                .phones
                .retain(|p| p.id == phone.id || p.kind != PhoneKind::Apple || !same_device(p));
            write(&vault, &stored)?;
            service.remember_stored(&vault, &stored);
            Ok(PushPhone::of(&phone, service.phones.reachable(&phone, stored.apple.is_some())))
        })
        .await
    }

    /// Stop pushing to a phone, by its id or by its push address (a page
    /// turning its own notifications off knows only that; the phone app, its
    /// device token). Whether there was one.
    pub async fn remove_phone(
        self: &Arc<Self>,
        id: Option<String>,
        endpoint: Option<String>,
    ) -> CommandResult<bool> {
        let vault = self.open_vault()?;
        let service = self.clone();
        blocking(move || {
            let _writing = service.phones.write.lock().unwrap_or_else(|e| e.into_inner());
            let Some(mut stored) = read(&vault)? else { return Ok(false) };
            let before = stored.phones.len();
            stored.phones.retain(|p| {
                id.as_deref() != Some(p.id.as_str()) && endpoint.as_deref() != Some(&p.endpoint)
            });
            let removed = stored.phones.len() != before;
            if removed {
                write(&vault, &stored)?;
            }
            service.remember_stored(&vault, &stored);
            Ok(removed)
        })
        .await
    }

    /// The phones that get pushes, oldest first. `mine` is the push address
    /// of the browser (or the device token of the app) asking, so Settings
    /// can say which one is this.
    pub async fn list_phones(
        self: &Arc<Self>,
        mine: Option<String>,
    ) -> CommandResult<(Vec<PushPhone>, Option<String>)> {
        let vault = self.open_vault()?;
        let service = self.clone();
        blocking(move || {
            let stored = read(&vault)?;
            let key = stored.as_ref().is_some_and(|s| s.apple.is_some());
            let phones = stored.map(|s| s.phones).unwrap_or_default();
            service.phones.remember(&vault, &phones, key);
            let this =
                mine.and_then(|m| phones.iter().find(|p| p.endpoint == m).map(|p| p.id.clone()));
            let listed =
                phones.iter().map(|p| PushPhone::of(p, service.phones.reachable(p, key))).collect();
            Ok((listed, this))
        })
        .await
    }

    /// Which Apple key is saved, if any. Never the key.
    pub async fn apple_push_key(self: &Arc<Self>) -> CommandResult<Option<ApplePushKey>> {
        let vault = self.open_vault()?;
        blocking(move || Ok(read(&vault)?.and_then(|s| s.apple).as_ref().map(ApplePushKey::from)))
            .await
    }

    /// Keep the person's Apple key: the `.p8` file's text, and the key id
    /// and team id Apple shows beside it. The phone apps then count as
    /// reachable again, whatever was refused before. The key is never logged
    /// or answered.
    pub async fn save_apple_push_key(
        self: &Arc<Self>,
        key: String,
        key_id: String,
        team_id: String,
    ) -> CommandResult<ApplePushKey> {
        let invalid = |why: String| CommandError::new(codes::INVALID, why);
        let key_id = apns::apple_id(&key_id, "key id").map_err(invalid)?;
        let team_id = apns::apple_id(&team_id, "team id").map_err(invalid)?;
        let der = apns::read_key_file(&key).map_err(invalid)?;
        let apple = AppleKey { key_id, team_id, key: crypto::encode_b64(&der) };
        let vault = self.open_vault()?;
        let service = self.clone();
        blocking(move || {
            let _writing = service.phones.write.lock().unwrap_or_else(|e| e.into_inner());
            let mut stored = with_key(&vault)?;
            for phone in stored.phones.iter_mut().filter(|p| p.kind == PhoneKind::Apple) {
                phone.failures = 0;
            }
            let shown = ApplePushKey::from(&apple);
            stored.apple = Some(apple);
            write(&vault, &stored)?;
            service.phones.forget_provider();
            service.remember_stored(&vault, &stored);
            Ok(shown)
        })
        .await
    }

    /// Forget the Apple key. The phone apps stay listed, waiting for one.
    pub async fn clear_apple_push_key(self: &Arc<Self>) -> CommandResult<()> {
        let vault = self.open_vault()?;
        let service = self.clone();
        blocking(move || {
            let _writing = service.phones.write.lock().unwrap_or_else(|e| e.into_inner());
            let Some(mut stored) = read(&vault)? else { return Ok(()) };
            if stored.apple.take().is_some() {
                write(&vault, &stored)?;
            }
            service.phones.forget_provider();
            service.remember_stored(&vault, &stored);
            Ok(())
        })
        .await
    }

    fn remember_stored(&self, vault: &Arc<Vault>, stored: &Stored) {
        self.phones.remember(vault, &stored.phones, stored.apple.is_some());
    }

    /// Push `payload` to every phone, or to the one with `only`, at once and
    /// side by side. How many took it; `Err` with the reasons when none did
    /// (and `Ok(0)` when there is no phone to push to, or every one was left
    /// out: a browser for a [`Urgency::Quiet`] push, a phone app with no key
    /// saved yet). A phone its push service says is gone is forgotten.
    pub(crate) async fn push_to_phones(
        self: &Arc<Self>,
        payload: &Payload,
        ttl: u32,
        urgency: Urgency,
        topic: Option<&str>,
        only: Option<&str>,
    ) -> Result<usize, String> {
        self.push(payload, ttl, urgency, topic, only).await.map(|pushed| pushed.took)
    }

    /// [`Service::push_to_phones`], saying whether the phone app took it.
    pub(crate) async fn push(
        self: &Arc<Self>,
        payload: &Payload,
        ttl: u32,
        urgency: Urgency,
        topic: Option<&str>,
        only: Option<&str>,
    ) -> Result<Pushed, String> {
        let vault = self.open_vault().map_err(|e| e.message)?;
        let stored = {
            let vault = vault.clone();
            blocking(move || read(&vault)).await.map_err(|e| e.message)?
        };
        let Some(stored) = stored else { return Ok(Pushed::default()) };
        let chosen: Vec<Phone> =
            stored.phones.iter().filter(|p| only.is_none_or(|id| p.id == id)).cloned().collect();
        if chosen.is_empty() {
            return Ok(Pushed::default());
        }
        if only.is_some()
            && stored.apple.is_none()
            && chosen.iter().any(|p| p.kind == PhoneKind::Apple)
        {
            return Err("Add your Apple push key first.".into());
        }
        let now = self.now();

        // Those with nothing to send, and those to send to.
        let mut results: Vec<(Phone, Sent)> = Vec::new();
        let mut sending: Vec<Phone> = Vec::new();
        for phone in chosen {
            let left_out = match phone.kind {
                PhoneKind::Web if urgency == Urgency::Quiet => Some(Sent::Skipped),
                PhoneKind::Apple if !self.phones.paired(phone.device.as_deref()) => {
                    Some(Sent::Unpaired)
                }
                PhoneKind::Apple if stored.apple.is_none() => Some(Sent::Skipped),
                _ => None,
            };
            match left_out {
                Some(sent) => results.push((phone, sent)),
                None => sending.push(phone),
            }
        }

        let web = sending
            .iter()
            .any(|p| p.kind == PhoneKind::Web)
            .then(|| vapid(&stored).and_then(|v| encode(payload).map(|text| (v, text))));
        let apple = match &stored.apple {
            Some(key) if sending.iter().any(|p| p.kind == PhoneKind::Apple) => {
                Some(self.phones.provider_token(key, now).and_then(|token| {
                    fit(payload, apns::MAX_BODY_BYTES, |p| apns::body(p, urgency))
                        .map(|body| (token, Arc::new(body)))
                }))
            }
            _ => None,
        };
        let hosts = self.phones.apple.read().unwrap_or_else(|e| e.into_inner()).clone();
        let collapse = apns::collapse_id(&payload.tag);
        let sent = futures::future::join_all(sending.iter().map(|phone| async {
            match (phone.kind, &web, &apple, &stored.apple) {
                (PhoneKind::Web, Some(Ok((vapid, text))), ..) => {
                    send_one(vapid, phone, text, ttl, urgency, topic, now).await
                }
                (PhoneKind::Web, Some(Err(why)), ..) => Sent::Failed(why.clone()),
                (PhoneKind::Apple, _, Some(Ok((token, body))), Some(key)) => {
                    let push = apns::Push {
                        phones: &self.phones,
                        apple: &hosts,
                        key,
                        token: token.clone(),
                        body: body.clone(),
                        collapse: collapse.clone(),
                        ttl,
                        urgency,
                        now,
                    };
                    apns::send(&push, phone).await
                }
                (PhoneKind::Apple, _, Some(Err(why)), _) => Sent::Failed(why.clone()),
                _ => Sent::Skipped,
            }
        }))
        .await;
        results.extend(sending.into_iter().zip(sent));

        let mut pushed = Pushed::default();
        let mut reasons = Vec::new();
        let mut waiting = Vec::new();
        for (phone, sent) in &results {
            match sent {
                Sent::Ok | Sent::OkOther => {
                    pushed.took += 1;
                    pushed.app_took |= phone.kind == PhoneKind::Apple;
                }
                Sent::Gone => {
                    reasons.push(format!("{} no longer takes notifications", phone.label))
                }
                Sent::Failed(why) | Sent::Unsent(why) => {
                    tracing::info!(phone = %phone.label, %why, "a push was not taken");
                    reasons.push(format!("{}: {why}", phone.label));
                }
                Sent::Unpaired => {}
                Sent::Skipped => {
                    if phone.kind == PhoneKind::Apple {
                        waiting.push(format!("{} is waiting for your Apple push key", phone.label));
                    }
                }
            }
        }
        let outcome: Vec<(String, Sent)> =
            results.into_iter().map(|(phone, sent)| (phone.id, sent)).collect();
        let service = self.clone();
        let saved = blocking(move || {
            let _writing = service.phones.write.lock().unwrap_or_else(|e| e.into_inner());
            let Some(mut stored) = read(&vault)? else { return Ok(()) };
            for (id, sent) in &outcome {
                match sent {
                    Sent::Gone | Sent::Unpaired => stored.phones.retain(|p| &p.id != id),
                    Sent::Ok | Sent::OkOther => {
                        if let Some(p) = stored.phones.iter_mut().find(|p| &p.id == id) {
                            p.last_ok = Some(now);
                            p.failures = 0;
                            if matches!(sent, Sent::OkOther) {
                                p.sandbox = !p.sandbox;
                            }
                        }
                    }
                    Sent::Failed(_) => {
                        if let Some(p) = stored.phones.iter_mut().find(|p| &p.id == id) {
                            p.failures = p.failures.saturating_add(1);
                        }
                    }
                    Sent::Skipped | Sent::Unsent(_) => {}
                }
            }
            if vault.is_writable() {
                write(&vault, &stored)?;
            }
            service.remember_stored(&vault, &stored);
            Ok(())
        })
        .await;
        if let Err(e) = saved {
            tracing::debug!(error = %e.message, "what came of a push could not be written down");
        }
        if pushed.took > 0 || reasons.is_empty() {
            return Ok(pushed);
        }
        reasons.extend(waiting);
        Err(reasons.join("; "))
    }

    /// Send one phone (or all of them) a notification saying notifications
    /// work, from Settings.
    pub async fn test_push(self: &Arc<Self>, only: Option<String>) -> CommandResult<usize> {
        let payload = Payload {
            kind: PayloadKind::Test,
            title: "Notifications are on".into(),
            body: Some("This is how Jatayu will reach you on this device.".into()),
            tag: "test".into(),
            url: "/".into(),
            call: None,
            token: None,
            conversation: None,
            notice: None,
        };
        match self.push_to_phones(&payload, 300, Urgency::Normal, None, only.as_deref()).await {
            Ok(0) => Err(CommandError::new(
                codes::NOT_FOUND,
                "No phone or browser has notifications turned on.",
            )),
            Ok(n) => Ok(n),
            Err(why) => Err(CommandError::new(codes::NETWORK, why)),
        }
    }
}

/// Room for one more phone, or the refusal saying so.
fn check_room(stored: &Stored) -> CommandResult<()> {
    if stored.phones.len() >= MAX_PHONES {
        return Err(CommandError::new(
            codes::INVALID,
            format!(
                "{MAX_PHONES} phones and browsers already get notifications. Remove one first."
            ),
        ));
    }
    Ok(())
}

/// What the tests of everything that reaches the person's phone stand on.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// The notifications Apple's stand-in was sent.
    pub(crate) struct AtApple(Arc<Mutex<Vec<tests::Seen>>>);

    impl AtApple {
        /// Each one, oldest first, as Apple reads it.
        pub(crate) fn sent(&self) -> Vec<serde_json::Value> {
            let seen = self.0.lock().unwrap();
            seen.iter().map(|s| serde_json::from_str(&s.body).unwrap()).collect()
        }

        /// The title of each one, oldest first.
        pub(crate) fn titles(&self) -> Vec<String> {
            let title = |sent: &serde_json::Value| sent["aps"]["alert"]["title"].clone();
            self.sent().iter().map(|s| title(s).as_str().unwrap().to_string()).collect()
        }
    }

    /// Make the phone app reachable on `service`, whose vault is open: an
    /// iPhone registered, an Apple key saved, and a stand-in for Apple that
    /// answers every push with `status`.
    pub(crate) async fn phone_app(service: &Arc<Service>, status: u16) -> AtApple {
        let (host, seen) = tests::fake_apple(vec![(status, "{}")]).await;
        service.set_apple_hosts(host.clone(), host);
        tests::save_key(service).await;
        tests::add_app(service, None, tests::TOKEN_A).await;
        AtApple(seen)
    }
}

#[cfg(test)]
impl Service {
    /// Send Apple pushes to these hosts instead.
    pub(crate) fn set_apple_hosts(&self, production: String, sandbox: String) {
        *self.phones.apple.write().unwrap_or_else(|e| e.into_inner()) =
            apns::Apple { production, sandbox };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_known_push_services_https_address_is_taken() {
        assert_eq!(
            endpoint_audience("https://web.push.apple.com/QAbc123").unwrap(),
            "https://web.push.apple.com"
        );
        assert_eq!(
            endpoint_audience("https://fcm.googleapis.com/fcm/send/abc:def").unwrap(),
            "https://fcm.googleapis.com"
        );
        assert!(endpoint_audience("https://updates.push.services.mozilla.com/wpush/v2/x").is_ok());
        assert!(endpoint_audience("http://fcm.googleapis.com/fcm/send/x").is_err(), "plain http");
        assert!(endpoint_audience("https://evil.example/fcm.googleapis.com").is_err());
        assert!(endpoint_audience("https://fcm.googleapis.com.evil.example/x").is_err());
        assert!(endpoint_audience("https://push.apple.com/x").is_err(), "the bare domain");
        assert!(endpoint_audience("https://notpush.apple.com/x").is_err());
        assert!(endpoint_audience("https://fcm.googleapis.com:8443/x").is_err(), "another port");
        assert!(endpoint_audience("https://me:pw@fcm.googleapis.com/x").is_err());
        assert!(endpoint_audience("https://192.168.1.1/x").is_err());
        assert!(endpoint_audience("not a url").is_err());
    }

    #[test]
    fn a_long_notification_is_cut_to_fit_a_push() {
        let payload = Payload {
            kind: PayloadKind::Notice,
            title: "t".repeat(400),
            body: Some("é".repeat(5_000)),
            tag: "k".into(),
            url: "/".into(),
            call: None,
            token: None,
            conversation: None,
            notice: None,
        };
        let bytes = encode(&payload).unwrap();
        assert!(bytes.len() <= MAX_PAYLOAD_BYTES);
        let back: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert!(back["body"].as_str().unwrap().ends_with('…'));
        assert_eq!(back["title"].as_str().unwrap().chars().count(), 120);
        assert_eq!(back["kind"], "notice");
    }

    #[test]
    fn a_phones_name_is_kept_short_and_plain() {
        assert_eq!(label_of("  iPhone · Safari "), "iPhone · Safari");
        assert_eq!(label_of("a\u{7}b"), "ab");
        assert_eq!(label_of(""), "A phone or browser");
        assert_eq!(label_of(&"x".repeat(100)).chars().count(), MAX_LABEL_CHARS);
    }

    #[test]
    fn a_whole_apple_push_is_cut_to_what_apple_takes() {
        let payload = Payload {
            kind: PayloadKind::Notice,
            title: "t".repeat(400),
            body: Some("é".repeat(5_000)),
            tag: "k".into(),
            url: "/".into(),
            call: None,
            token: None,
            conversation: None,
            notice: None,
        };
        let bytes =
            fit(&payload, apns::MAX_BODY_BYTES, |p| apns::body(p, Urgency::Normal)).unwrap();
        assert!(bytes.len() <= apns::MAX_BODY_BYTES, "{}", bytes.len());
        let back: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert!(back["aps"]["alert"]["body"].as_str().unwrap().ends_with('…'));
    }

    // ---- with a fake Apple ---------------------------------------------------

    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// One request Apple's stand-in took.
    #[derive(Debug, Clone)]
    pub(super) struct Seen {
        pub path: String,
        /// The request line and every header, as sent.
        pub head: String,
        pub body: String,
    }

    impl Seen {
        pub(super) fn header(&self, name: &str) -> Option<String> {
            self.head
                .lines()
                .filter_map(|l| l.split_once(": "))
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.to_string())
        }
    }

    /// A stand-in for one of Apple's hosts: answers each request with the
    /// next of `answers` (the last again and again), as `(status, body)`.
    /// Its address, and what it was asked.
    pub(super) async fn fake_apple(
        answers: Vec<(u16, &'static str)>,
    ) -> (String, Arc<Mutex<Vec<Seen>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (log, next) = (seen.clone(), Arc::new(AtomicUsize::new(0)));
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let (log, next, answers) = (log.clone(), next.clone(), answers.clone());
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    loop {
                        let mut chunk = [0u8; 4096];
                        let Ok(n) = socket.read(&mut chunk).await else { return };
                        if n == 0 {
                            return;
                        }
                        buf.extend_from_slice(&chunk[..n]);
                        let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") else {
                            continue;
                        };
                        let head = String::from_utf8_lossy(&buf[..end]).to_string();
                        let length = head
                            .lines()
                            .filter_map(|l| l.split_once(": "))
                            .find(|(n, _)| n.eq_ignore_ascii_case("content-length"))
                            .and_then(|(_, v)| v.parse::<usize>().ok())
                            .unwrap_or(0);
                        if buf.len() < end + 4 + length {
                            continue;
                        }
                        let body =
                            String::from_utf8_lossy(&buf[end + 4..end + 4 + length]).to_string();
                        buf.drain(..end + 4 + length);
                        let path = head.split_whitespace().nth(1).unwrap_or_default().to_string();
                        log.lock().unwrap().push(Seen { path, head, body });
                        let i = next.fetch_add(1, Ordering::SeqCst).min(answers.len() - 1);
                        let (status, answer) = answers[i];
                        let reply = format!(
                            "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{answer}",
                            answer.len()
                        );
                        if socket.write_all(reply.as_bytes()).await.is_err() {
                            return;
                        }
                    }
                });
            }
        });
        (base, seen)
    }

    pub(super) const TOKEN_A: &str =
        "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";
    pub(super) const TOPIC: &str = "ai.hari.jatayu";

    pub(super) fn test_service() -> (tempfile::TempDir, Arc<Service>) {
        let dir = tempfile::tempdir().unwrap();
        let cfg = jatayu_core::VaultConfig {
            password: Some("correct horse battery".into()),
            kdf: jatayu_core::crypto::KdfParams::insecure_fast(),
            ..Default::default()
        };
        let vault = jatayu_vault::create(dir.path(), cfg).unwrap();
        let svc = Arc::new(Service::new());
        svc.set(vault);
        (dir, svc)
    }

    pub(super) async fn save_key(svc: &Arc<Service>) {
        svc.save_apple_push_key(
            apns::tests::TEST_P8.into(),
            "abc123defg".into(),
            "team123456".into(),
        )
        .await
        .unwrap();
    }

    pub(super) async fn add_app(
        svc: &Arc<Service>,
        device: Option<&str>,
        token: &str,
    ) -> PushPhone {
        svc.add_app_phone(
            device.map(str::to_string),
            token.into(),
            TOPIC.into(),
            false,
            "iPhone".into(),
        )
        .await
        .unwrap()
    }

    async fn stored(svc: &Arc<Service>) -> Stored {
        let vault = svc.open_vault().unwrap();
        blocking(move || Ok(read(&vault)?.unwrap())).await.unwrap()
    }

    fn counts(svc: &Arc<Service>) -> (usize, usize) {
        let vault = svc.open_vault().unwrap();
        (svc.phone_count(&vault), svc.phone_app_count(&vault))
    }

    fn note() -> Payload {
        Payload {
            kind: PayloadKind::Notice,
            title: "Evening review".into(),
            body: Some("Ready when you are.".into()),
            tag: "notice-1".into(),
            url: "/?notice=n1".into(),
            call: None,
            token: None,
            conversation: None,
            notice: None,
        }
    }

    async fn push_app(svc: &Arc<Service>) -> Result<usize, String> {
        svc.push_to_phones(&note(), 600, Urgency::Normal, None, None).await
    }

    fn web_keys() -> (String, String) {
        (
            "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4".into(),
            "BTBZMqHH6r4Tts7J_aSIgg".into(),
        )
    }

    #[tokio::test]
    async fn an_app_is_reachable_with_a_key_and_while_its_device_is_paired() {
        let (_dir, svc) = test_service();
        assert_eq!(counts(&svc), (0, 0));
        let phone = add_app(&svc, Some("dev-1"), TOKEN_A).await;
        assert_eq!(phone.kind, PhoneKind::Apple);
        assert!(!phone.reachable, "no key yet");
        assert_eq!(counts(&svc), (0, 0), "waiting for the key");

        save_key(&svc).await;
        assert_eq!(counts(&svc), (1, 1));
        assert!(svc.list_phones(None).await.unwrap().0[0].reachable);

        // A browser counts as a phone and not as an app.
        let (p256dh, auth) = web_keys();
        let web = svc
            .add_phone("https://web.push.apple.com/Q1".into(), p256dh, auth, "Safari".into())
            .await
            .unwrap();
        assert!(web.reachable);
        assert_eq!(web.kind, PhoneKind::Web);
        assert_eq!(counts(&svc), (2, 1));

        // The device is unpaired: not reachable at the very next count, with
        // the cached numbers as they were.
        let paired = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let still = paired.clone();
        svc.set_device_check(Arc::new(move |id| id != "dev-1" || still.load(Ordering::SeqCst)));
        assert_eq!(counts(&svc), (2, 1));
        paired.store(false, Ordering::SeqCst);
        assert_eq!(counts(&svc), (1, 0));
        assert!(!svc.list_phones(None).await.unwrap().0[0].reachable);

        // The key is cleared: nothing is reachable as an app, and the phone
        // stays listed. Saved again, it is back -- once its device is.
        paired.store(true, Ordering::SeqCst);
        assert_eq!(counts(&svc), (2, 1));
        svc.clear_apple_push_key().await.unwrap();
        assert_eq!(counts(&svc), (1, 0));
        assert_eq!(svc.apple_push_key().await.unwrap(), None);
        assert_eq!(svc.list_phones(None).await.unwrap().0.len(), 2);
        save_key(&svc).await;
        assert_eq!(counts(&svc), (2, 1));

        // Removing it.
        assert!(svc.remove_phone(None, Some(TOKEN_A.into())).await.unwrap());
        assert_eq!(counts(&svc), (1, 0));
    }

    #[tokio::test]
    async fn the_key_is_checked_kept_sealed_and_never_given_back() {
        let (_dir, svc) = test_service();
        for (key, key_id, team_id) in [
            (apns::tests::TEST_P8, "short", "TEAM123456"),
            (apns::tests::TEST_P8, "ABC123DEFG", "TEAM 23456"),
            ("not a key", "ABC123DEFG", "TEAM123456"),
        ] {
            let e = svc
                .save_apple_push_key(key.into(), key_id.into(), team_id.into())
                .await
                .expect_err("refused");
            assert_eq!(e.code, codes::INVALID);
            assert!(!e.message.contains("not a key"), "{}", e.message);
        }
        assert_eq!(svc.apple_push_key().await.unwrap(), None);
        // Windows line endings, as a pasted file may come.
        let crlf = apns::tests::TEST_P8.replace('\n', "\r\n");
        let shown = svc
            .save_apple_push_key(crlf, " abc123defg ".into(), "team123456".into())
            .await
            .unwrap();
        assert_eq!(
            shown,
            ApplePushKey { key_id: "ABC123DEFG".into(), team_id: "TEAM123456".into() }
        );
        let shown = serde_json::to_string(&svc.apple_push_key().await.unwrap()).unwrap();
        assert!(!shown.contains("MIGH") && !shown.contains("PRIVATE"), "{shown}");
        let kept = stored(&svc).await;
        let secret = kept.apple.as_ref().unwrap().key.clone();
        assert!(!format!("{kept:?}").contains(&secret), "not in a debug print");
    }

    #[tokio::test]
    async fn a_phone_app_registers_once_per_address_and_per_device() {
        let (_dir, svc) = test_service();
        for bad in ["", "zz", &TOKEN_A[..62], &TOKEN_A[..63], &"a".repeat(202)] {
            let e = svc
                .add_app_phone(None, bad.into(), TOPIC.into(), false, String::new())
                .await
                .expect_err(bad);
            assert_eq!(e.code, codes::INVALID);
        }
        for bad in ["", "has space", "a/b", &"a".repeat(156)] {
            let e = svc
                .add_app_phone(None, TOKEN_A.into(), bad.into(), false, String::new())
                .await
                .expect_err(bad);
            assert_eq!(e.code, codes::INVALID);
        }
        let first = add_app(&svc, Some("dev-1"), &TOKEN_A.to_uppercase()).await;
        // Made lower-case, and a second time replaces it.
        let again = svc
            .add_app_phone(
                Some("dev-1".into()),
                format!(" {TOKEN_A} "),
                TOPIC.into(),
                true,
                "Hari's iPhone".into(),
            )
            .await
            .unwrap();
        assert_eq!((again.id.as_str(), again.added), (first.id.as_str(), first.added));
        assert_eq!(again.label, "Hari's iPhone");
        let all = stored(&svc).await.phones;
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].endpoint, TOKEN_A);
        assert!(all[0].sandbox);
        // A new address from the same device replaces the entry.
        let token_b = TOKEN_A.replace('a', "b");
        let moved = add_app(&svc, Some("dev-1"), &token_b).await;
        assert_eq!(moved.id, first.id);
        assert_eq!(stored(&svc).await.phones.len(), 1);
        assert_eq!(stored(&svc).await.phones[0].endpoint, token_b);
        // Another device is another phone; a caller that is no device too.
        add_app(&svc, Some("dev-2"), TOKEN_A).await;
        add_app(&svc, None, &TOKEN_A.replace('a', "c")).await;
        assert_eq!(stored(&svc).await.phones.len(), 3);
        // Refusals reset on registering again.
        let mut s = stored(&svc).await;
        s.phones[0].failures = 5;
        let vault = svc.open_vault().unwrap();
        blocking(move || write(&vault, &s)).await.unwrap();
        add_app(&svc, Some("dev-1"), &token_b).await;
        assert_eq!(stored(&svc).await.phones[0].failures, 0);
    }

    /// A service with Apple's key saved, one phone app on a paired device,
    /// and Apple's two hosts standing in as `production` and `sandbox`
    /// answer.
    async fn app_service(
        production: Vec<(u16, &'static str)>,
        sandbox: Vec<(u16, &'static str)>,
    ) -> (tempfile::TempDir, Arc<Service>, Arc<Mutex<Vec<Seen>>>, Arc<Mutex<Vec<Seen>>>) {
        let (dir, svc) = test_service();
        let (production, asked) = fake_apple(production).await;
        let (sandbox, asked_sandbox) = fake_apple(sandbox).await;
        svc.set_apple_hosts(production, sandbox);
        save_key(&svc).await;
        add_app(&svc, Some("dev-1"), TOKEN_A).await;
        (dir, svc, asked, asked_sandbox)
    }

    #[tokio::test]
    async fn a_push_reaches_the_app_as_apple_asks() {
        let (_dir, svc, asked, _) = app_service(vec![(200, "")], vec![(200, "")]).await;
        let before = jiff::Timestamp::now().as_second();

        assert_eq!(push_app(&svc).await, Ok(1));
        let seen = asked.lock().unwrap().clone();
        assert_eq!(seen.len(), 1);
        let req = &seen[0];
        assert_eq!(req.path, format!("/3/device/{TOKEN_A}"));
        assert_eq!(req.header("apns-topic").as_deref(), Some(TOPIC));
        assert_eq!(req.header("apns-push-type").as_deref(), Some("alert"));
        assert_eq!(req.header("apns-priority").as_deref(), Some("10"));
        assert_eq!(req.header("apns-collapse-id").as_deref(), Some("notice-1"));
        let expires: i64 = req.header("apns-expiration").unwrap().parse().unwrap();
        assert!((before + 600..=before + 610).contains(&expires), "{expires}");
        let auth = req.header("authorization").unwrap();
        let jwt = auth.strip_prefix("bearer ").unwrap();
        let claims = jwt.split('.').nth(1).unwrap();
        let claims: serde_json::Value =
            serde_json::from_slice(&crypto::decode_b64(claims).unwrap()).unwrap();
        assert_eq!(claims["iss"], "TEAM123456");
        let body: serde_json::Value = serde_json::from_str(&req.body).unwrap();
        assert_eq!(body["aps"]["alert"]["title"], "Evening review");
        assert_eq!(body["jatayu"]["url"], "/?notice=n1");
        assert!(stored(&svc).await.phones[0].last_ok.is_some());

        // Quiet: told without a sound, at the low priority. The JWT is the
        // one already made.
        assert_eq!(svc.push_to_phones(&note(), 60, Urgency::Quiet, None, None).await, Ok(1));
        let seen = asked.lock().unwrap().clone();
        assert_eq!(seen[1].header("apns-priority").as_deref(), Some("5"));
        let body: serde_json::Value = serde_json::from_str(&seen[1].body).unwrap();
        assert_eq!(body["aps"]["interruption-level"], "passive");
        assert_eq!(seen[1].header("authorization"), seen[0].header("authorization"));
    }

    #[tokio::test]
    async fn an_app_that_apple_says_is_gone_is_forgotten() {
        let (_dir, svc, ..) =
            app_service(vec![(410, r#"{"reason":"Unregistered"}"#)], vec![(200, "")]).await;
        let why = push_app(&svc).await.unwrap_err();
        assert!(why.contains("no longer takes notifications"), "{why}");
        assert!(stored(&svc).await.phones.is_empty());
        assert_eq!(counts(&svc), (0, 0));

        // A token neither environment knows is as good as gone.
        let bad = r#"{"reason":"BadDeviceToken"}"#;
        let (_dir, svc, asked, asked_sandbox) =
            app_service(vec![(400, bad)], vec![(400, bad)]).await;
        assert!(push_app(&svc).await.is_err());
        assert!(stored(&svc).await.phones.is_empty());
        assert_eq!((asked.lock().unwrap().len(), asked_sandbox.lock().unwrap().len()), (1, 1));
    }

    #[tokio::test]
    async fn the_other_environment_is_tried_once_and_remembered() {
        let wrong = r#"{"reason":"BadEnvironmentKeyInToken"}"#;
        let (_dir, svc, asked, asked_sandbox) =
            app_service(vec![(400, wrong)], vec![(200, "")]).await;
        assert_eq!(push_app(&svc).await, Ok(1));
        assert_eq!((asked.lock().unwrap().len(), asked_sandbox.lock().unwrap().len()), (1, 1));
        assert!(stored(&svc).await.phones[0].sandbox, "now sent to the sandbox first");
        assert_eq!(push_app(&svc).await, Ok(1));
        assert_eq!((asked.lock().unwrap().len(), asked_sandbox.lock().unwrap().len()), (1, 2));
    }

    #[tokio::test]
    async fn an_expired_provider_token_is_made_again_once() {
        let expired = r#"{"reason":"ExpiredProviderToken"}"#;
        let (_dir, svc, asked, _) =
            app_service(vec![(403, expired), (200, "")], vec![(200, "")]).await;
        assert_eq!(push_app(&svc).await, Ok(1));
        let seen = asked.lock().unwrap().clone();
        assert_eq!(seen.len(), 2);
        assert_ne!(seen[0].header("authorization"), seen[1].header("authorization"));
        // Again expired: given up, not asked for a third time.
        let (_dir, svc, asked, _) = app_service(vec![(403, expired)], vec![(200, "")]).await;
        assert!(push_app(&svc).await.is_err());
        assert_eq!(asked.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn refusals_count_until_the_app_is_not_a_way_to_reach_the_person() {
        let (_dir, svc, ..) =
            app_service(vec![(403, r#"{"reason":"InvalidProviderToken"}"#)], vec![(200, "")]).await;
        for tried in 1..=UNREACHABLE_AFTER {
            let why = push_app(&svc).await.unwrap_err();
            assert!(why.contains("did not accept the push key"), "{why}");
            assert_eq!(stored(&svc).await.phones[0].failures, tried);
        }
        assert_eq!(counts(&svc), (0, 0), "not reachable after {UNREACHABLE_AFTER} refusals");
        assert!(!svc.list_phones(None).await.unwrap().0[0].reachable);
        // Saving the key again forgives them.
        save_key(&svc).await;
        assert_eq!(counts(&svc), (1, 1));
    }

    #[tokio::test]
    async fn apple_in_trouble_or_out_of_reach_is_not_held_against_the_phone() {
        let (_dir, svc, ..) = app_service(vec![(503, "{}")], vec![(200, "")]).await;
        for _ in 0..=UNREACHABLE_AFTER {
            assert!(push_app(&svc).await.unwrap_err().contains("503"));
        }
        // Nobody listens there: the internet is gone.
        let gone = "http://127.0.0.1:9".to_string();
        svc.set_apple_hosts(gone.clone(), gone);
        for _ in 0..=UNREACHABLE_AFTER {
            let why = push_app(&svc).await.unwrap_err();
            assert!(why.contains("could not be reached") && !why.contains(TOKEN_A), "{why}");
        }
        assert_eq!(stored(&svc).await.phones[0].failures, 0);
        assert_eq!(counts(&svc), (1, 1), "still the way to reach them");
    }

    #[tokio::test]
    async fn a_key_for_one_environment_never_has_the_phone_forgotten() {
        let (unknown, not_here) =
            (r#"{"reason":"BadDeviceToken"}"#, r#"{"reason":"BadEnvironmentKeyInToken"}"#);
        // Registered as production. The key works in the sandbox alone, which
        // does not know a TestFlight build's phone; and the other way about.
        for (production, sandbox) in [
            ((403, not_here), (400, unknown)),
            ((400, unknown), (403, not_here)),
            ((403, not_here), (403, not_here)),
        ] {
            let (_dir, svc, ..) = app_service(vec![production], vec![sandbox]).await;
            let why = push_app(&svc).await.unwrap_err();
            assert!(why.contains("both Sandbox and Production"), "{why}");
            assert_eq!(stored(&svc).await.phones.len(), 1);
        }
        // The other environment takes it: that is where it is.
        let (_dir, svc, ..) = app_service(vec![(403, not_here)], vec![(200, "")]).await;
        assert_eq!(push_app(&svc).await, Ok(1));
        assert!(stored(&svc).await.phones[0].sandbox);
    }

    /// Asks Apple itself, with a key it does not know: that it is reached,
    /// over HTTP/2, and that what it is sent makes sense to it.
    /// `cargo test -p jatayu-service --lib apple_itself -- --ignored`.
    #[tokio::test]
    #[ignore = "needs the internet"]
    async fn apple_itself_reads_the_push_and_refuses_only_the_key() {
        let (_dir, svc) = test_service();
        save_key(&svc).await;
        svc.add_app_phone(None, TOKEN_A.into(), "com.example.app".into(), false, "Test".into())
            .await
            .unwrap();
        let why = push_app(&svc).await.unwrap_err();
        assert!(why.contains("did not accept the push key"), "{why}");
    }

    #[tokio::test]
    async fn an_app_without_a_key_is_left_out_quietly_and_named_when_asked_for() {
        let (_dir, svc) = test_service();
        let app = add_app(&svc, Some("dev-1"), TOKEN_A).await;
        assert_eq!(push_app(&svc).await, Ok(0));
        assert_eq!(stored(&svc).await.phones[0].failures, 0, "not a failure");
        let why = svc
            .push_to_phones(&note(), 60, Urgency::Normal, None, Some(&app.id))
            .await
            .unwrap_err();
        assert_eq!(why, "Add your Apple push key first.");
        let e = svc.test_push(Some(app.id)).await.unwrap_err();
        assert_eq!(e.message, "Add your Apple push key first.");
    }

    #[tokio::test]
    async fn quiet_goes_to_the_app_alone_and_an_unpaired_device_gets_nothing() {
        let (_dir, svc, asked, _) = app_service(vec![(200, "")], vec![(200, "")]).await;
        let (p256dh, auth) = web_keys();
        svc.add_phone("https://web.push.apple.com/Q1".into(), p256dh, auth, "Safari".into())
            .await
            .unwrap();
        // The browser's push service is not reached for a quiet push (it
        // would be the real one: the test would fail rather than send).
        assert_eq!(svc.push_to_phones(&note(), 60, Urgency::Quiet, None, None).await, Ok(1));
        assert_eq!(asked.lock().unwrap().len(), 1);
        assert_eq!(stored(&svc).await.phones.iter().filter(|p| p.failures > 0).count(), 0);

        svc.set_device_check(Arc::new(|id| id != "dev-1"));
        assert_eq!(svc.push_to_phones(&note(), 60, Urgency::Quiet, None, None).await, Ok(0));
        assert_eq!(asked.lock().unwrap().len(), 1, "nothing more to an unpaired device");
        let phones = stored(&svc).await.phones;
        assert_eq!(phones.len(), 1, "forgotten: only the browser is left");
        assert_eq!(phones[0].kind, PhoneKind::Web);
    }

    #[tokio::test]
    async fn a_test_push_works_for_the_app() {
        let (_dir, svc, asked, _) = app_service(vec![(200, "")], vec![(200, "")]).await;
        let id = stored(&svc).await.phones[0].id.clone();
        assert_eq!(svc.test_push(Some(id)).await.unwrap(), 1);
        let body: serde_json::Value = serde_json::from_str(&asked.lock().unwrap()[0].body).unwrap();
        assert_eq!(body["aps"]["alert"]["title"], "Notifications are on");
    }
}
