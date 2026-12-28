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
//! The phone app is the other kind of phone. Apple takes an iPhone app's
//! notifications only from its developer, so they go through the project's
//! relay, sealed for the phone like a browser's ([`relay`]); or, for who
//! builds the app themselves, signed with a key of their own ([`apns`]). An
//! Android phone is reached through the relay and Google's FCM. Either app is
//! reachable with a pass for the relay (an iPhone also with that key saved),
//! and for as long as its device is still paired
//! ([`Service::set_device_check`]).
//!
//! How much of a notification each phone shows is its person's choice:
//! [`Preview`].

mod apns;
pub(crate) mod calls;
pub(crate) mod crypto;
pub mod relay;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use jatayu_core::{ConversationId, Vault};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::error::{CommandError, CommandResult, codes};
use crate::service::{Service, blocking};
use crypto::Vapid;

pub(crate) use calls::Calls;
pub use calls::{CallDelivered, RingAction};
pub use relay::collapse_id;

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
/// counts as a way to reach the person: the router reaches them another way
/// while pushes are still tried.
const UNREACHABLE_AFTER: u32 = 3;

/// How long one push service may take to take a push.
const SEND_TIMEOUT: Duration = Duration::from_secs(15);

/// The most a push's text may be, in bytes: push services take 4 KB of
/// sealed payload, and the sealing adds 103 bytes.
const MAX_PAYLOAD_BYTES: usize = 3_000;

/// The longest a notification's body may be, in characters.
const MAX_BODY_CHARS: usize = 500;

/// What a title is cut to before a push that is still too long gives up its
/// body.
const SHORT_TITLE_CHARS: usize = 60;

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

/// What a phone is: a browser with the web app, or the phone app on an
/// iPhone or an Android phone.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum PhoneKind {
    #[default]
    #[serde(rename = "web")]
    Web,
    #[serde(rename = "app")]
    Apple,
    /// An Android phone app, reached through the relay and Google's FCM.
    #[serde(rename = "android")]
    Google,
}

/// Which phone app a registration is from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AppPlatform {
    #[default]
    Apple,
    Google,
}

/// How much of a notification a phone shows, as its person chose there.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Preview {
    /// What it says, whatever it is about.
    Full,
    /// What it says, except where that is private (mail, health, money...):
    /// there the title and a phrase of ours that says nothing of it.
    #[default]
    Careful,
    /// Only that there is something.
    Hidden,
}

/// The phone app's registration, as it sends it.
#[derive(Debug, Clone, Default)]
pub struct AppPhone {
    pub platform: AppPlatform,
    /// The address Apple gave it in hex, or the FCM registration token.
    pub token: String,
    /// The app's bundle id, or its Android package name.
    pub topic: String,
    /// Apple's development environment.
    pub sandbox: bool,
    pub label: String,
    pub preview: Preview,
    /// Its way through the relay, when it has one.
    pub relay: Option<RelayKeys>,
    /// The APNs VoIP token Apple gave it, in lower-case hex.
    pub voip: Option<String>,
}

/// What a phone is reached through the relay with.
#[derive(Debug, Clone)]
pub struct RelayKeys {
    pub pass: String,
    /// The relay's pass for the phone's APNs VoIP token, when it has one.
    pub voip_pass: Option<String>,
    /// The phone's P-256 key and secret, base64url, as a browser's are.
    pub p256dh: String,
    pub auth: String,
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
    /// For the phone app, `endpoint` is its device token in lower-case hex
    /// (or, on Android, its FCM registration token), and `p256dh` and `auth`
    /// are empty unless it has a `pass`.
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
    /// The relay's pass for the phone app.
    #[serde(default)]
    pass: Option<String>,
    /// The relay's pass for the phone's APNs VoIP token.
    #[serde(default)]
    voip_pass: Option<String>,
    /// The APNs VoIP token Apple gave the app, in lower-case hex.
    #[serde(default)]
    voip: Option<String>,
    /// The relay refused that pass: the phone is to get another.
    #[serde(default)]
    pass_refused: bool,
    #[serde(default)]
    preview: Preview,
    /// The reminders it has scheduled to show by itself.
    ///
    /// An iPhone is not pushed these. An Android phone is pushed them all the
    /// same, and says which it has so that it can be told of those no longer
    /// coming ([`Service::withdraw_phone_reminders`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    held: Vec<HeldReminder>,
}

/// A reminder a phone shows by itself when its moment comes, with this
/// computer on or off. An iPhone is not pushed it as well; an Android phone
/// is, and shows whichever comes first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeldReminder {
    /// The key of the notice it is, as this computer would send it.
    pub key: String,
    pub at: Timestamp,
}

impl HeldReminder {
    /// Whether a notice with this key, sent at `now` for a moment nobody
    /// knows, is this one. Shortly after its moment only: the same event's
    /// next reminder, or one moved to another time, is news.
    pub fn just_shown(&self, key: &str, now: Timestamp) -> bool {
        self.key == key && (0..=HELD_SECONDS).contains(&(now.as_second() - self.at.as_second()))
    }
}

/// How long after a held reminder's moment this computer's own is taken for
/// the same: its tick comes once a minute.
const HELD_SECONDS: i64 = 2 * 60;

/// The most reminders a phone holds: iOS keeps 64 for an app.
pub(crate) const MAX_HELD: usize = 48;

/// The most a phone says it holds: those to come, and as many it has shown.
pub const MAX_TOLD: usize = 2 * MAX_HELD;

/// More than any reminder's key: an event's carries its calendar's own id.
const MAX_HELD_KEY_BYTES: usize = 1200;

impl Phone {
    /// Whether it is pushed to through the relay: an Android phone always
    /// is; an iPhone when it is the app the relay is for, with a pass that
    /// works.
    fn relayed(&self) -> bool {
        match self.kind {
            PhoneKind::Apple => {
                self.topic.as_deref() == Some(relay::APP)
                    && self.pass.is_some()
                    && !self.pass_refused
            }
            PhoneKind::Google => self.pass.is_some() && !self.pass_refused,
            PhoneKind::Web => false,
        }
    }

    /// Whether it is one of the phone apps, on an iPhone or an Android phone.
    fn is_app(&self) -> bool {
        matches!(self.kind, PhoneKind::Apple | PhoneKind::Google)
    }

    /// Whether the phone app shows what is tagged `tag` by itself: every
    /// reminder it `stands_for`, or, where that is not known, one whose moment
    /// was just now. Never an Android phone, whatever it has scheduled: it is
    /// pushed everything and shows each once.
    fn holds(&self, tag: &str, stands_for: &[HeldReminder], now: Timestamp) -> bool {
        self.kind == PhoneKind::Apple
            && if stands_for.is_empty() {
                self.held.iter().any(|h| h.just_shown(tag, now))
            } else {
                stands_for.iter().all(|one| self.held.contains(one))
            }
    }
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
    /// also that it has a pass for the relay or Apple's key is saved, and its
    /// device is still paired.
    pub reachable: bool,
    /// Whether it is reached through the relay, so needs no key of Apple's
    /// and gets what nobody on the way can read.
    pub relayed: bool,
    /// The relay refused its pass: the app is to ask for a new one.
    pub new_pass: bool,
    pub preview: Preview,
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
            relayed: p.relayed(),
            new_pass: p.pass_refused,
            preview: p.preview,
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
    /// What it says in full, where `body` leaves that out as private: for a
    /// phone whose person asked to see it, and then only sealed. Never sent
    /// as it is.
    #[serde(skip)]
    pub full: Option<String>,
    /// The reminders it is, each with its moment, where that is known. Of one
    /// reminder's own push the moment is sent, as `at`: an Android phone that
    /// has it scheduled shows it once. Of a [`PayloadKind::Withdraw`], those
    /// no longer coming, which go only through the relay ([`relay::plain`]).
    #[serde(rename = "at", skip_serializing_if = "not_one", serialize_with = "moment")]
    pub stands_for: Vec<HeldReminder>,
}

/// Whether a push is anything but one reminder.
fn not_one(stands_for: &[HeldReminder]) -> bool {
    stands_for.len() != 1
}

/// Its moment, in seconds since 1970.
fn moment<S: serde::Serializer>(stands_for: &[HeldReminder], to: S) -> Result<S::Ok, S::Error> {
    match stands_for.first() {
        Some(one) => to.serialize_i64(one.at.as_second()),
        None => to.serialize_none(),
    }
}

impl Payload {
    /// This notification as a phone with `preview` shows it. `sealed`: nobody
    /// between here and the phone can read it.
    fn shown(&self, preview: Preview, sealed: bool) -> Payload {
        let mut shown = self.clone();
        let full = shown.full.take();
        match preview {
            Preview::Full if sealed => shown.body = full.or(shown.body),
            Preview::Full | Preview::Careful => {}
            // Nothing is shown of it, so there is nothing to hide, and words
            // in it would be shown by an app that does not know the kind.
            Preview::Hidden if self.kind == PayloadKind::Withdraw => {}
            Preview::Hidden => {
                shown.title = HIDDEN_TITLE.into();
                shown.body = Some(hidden_words(self.kind).into());
            }
        }
        shown
    }
}

/// What a notification whose words are hidden is called.
pub const HIDDEN_TITLE: &str = "Jatayu";

fn hidden_words(kind: PayloadKind) -> &'static str {
    match kind {
        PayloadKind::Notice | PayloadKind::Test | PayloadKind::Withdraw => HIDDEN_WORDS,
        PayloadKind::Call => "Incoming call.",
        PayloadKind::MissedCall => "You missed a call.",
    }
}

/// What a notification whose words are hidden says.
pub const HIDDEN_WORDS: &str = "Something new in Jatayu.";

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum PayloadKind {
    Notice,
    Call,
    MissedCall,
    Test,
    /// Reminders an Android phone has scheduled that are no longer coming:
    /// it cancels them and shows nothing.
    Withdraw,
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
    /// Not sent: the phone shows this one by itself.
    Held,
    /// Taken by the other one of Apple's two environments: it is remembered.
    OkOther,
    /// Its push service no longer knows it: forget it.
    Gone,
    /// Its device was unpaired: forget it, quietly.
    Unpaired,
    /// Not sent: the relay no longer takes its pass, and the app gets another
    /// when it is next opened.
    NewPass,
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
    /// A relay to use instead of the built-in one, in tests.
    relay: RwLock<Option<String>>,
    /// The token Apple's pushes are signed in with.
    provider: Mutex<Option<apns::Provider>>,
    /// When the app was last touched on a phone or in a browser: a paired
    /// device's or the web app's `touch`. The router does not push to a phone
    /// whose person is using the app on it.
    touched: Mutex<Option<Timestamp>>,
    /// The calendar's reminders raised lately, by the key of the notification
    /// each went in: which events' it is, and for when.
    raised: Mutex<HashMap<String, Vec<HeldReminder>>>,
    pub(crate) calls: Calls,
}

/// How long what a notification stands for is remembered, in seconds.
const RAISED_SECONDS: i64 = 24 * 60 * 60;

impl Phones {
    /// The notification `key`, about to be raised at `now`, is these
    /// reminders: a phone that shows all of them by itself is not sent it.
    pub(crate) fn raising(&self, key: &str, reminders: Vec<HeldReminder>, now: Timestamp) {
        let mut raised = self.raised.lock().unwrap_or_else(|e| e.into_inner());
        raised
            .retain(|_, of| of.iter().any(|r| now.as_second() - r.at.as_second() < RAISED_SECONDS));
        raised.insert(key.to_string(), reminders);
    }

    /// The reminders the notification `key` stands for, if it was one.
    pub(crate) fn raised(&self, key: &str) -> Vec<HeldReminder> {
        let raised = self.raised.lock().unwrap_or_else(|e| e.into_inner());
        raised.get(key).cloned().unwrap_or_default()
    }

    /// Keep what `phones` come to for this vault. `key`: whether Apple's key
    /// is saved, without which only an app the relay reaches is reachable.
    fn remember(&self, vault: &Arc<Vault>, phones: &[Phone], key: bool) -> Counted {
        let live = |p: &&Phone| p.failures < UNREACHABLE_AFTER;
        let web = phones.iter().filter(|p| p.kind == PhoneKind::Web).filter(live).count();
        let apps = phones
            .iter()
            .filter(|p| match p.kind {
                PhoneKind::Apple => key || self.relayed(p),
                PhoneKind::Google => self.relayed(p),
                PhoneKind::Web => false,
            })
            .filter(live)
            .map(|p| p.device.clone())
            .collect();
        let counted = Counted { vault: Arc::as_ptr(vault) as usize, web, apps };
        *self.count.lock().unwrap_or_else(|e| e.into_inner()) = Some(counted.clone());
        counted
    }

    /// The relay's address, if there is one.
    fn relay(&self) -> Option<String> {
        let other = self.relay.read().unwrap_or_else(|e| e.into_inner()).clone();
        other.or_else(|| relay::url().map(str::to_string))
    }

    /// Whether `p` is pushed to through the relay.
    fn relayed(&self, p: &Phone) -> bool {
        p.relayed() && self.relay().is_some()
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
                PhoneKind::Apple => (key || self.relayed(p)) && self.paired(p.device.as_deref()),
                PhoneKind::Google => self.relayed(p) && self.paired(p.device.as_deref()),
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
/// shorter until it fits, then the title.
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
            // A short line is worth more than the end of a long title.
            _ if payload.title.chars().count() > SHORT_TITLE_CHARS => {
                payload.title = clip(&payload.title, SHORT_TITLE_CHARS);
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

/// Whether these are the keys a browser or the app makes to be sealed for.
fn readable_keys(p256dh: &str, auth: &str) -> bool {
    crypto::decode_b64(p256dh).is_some_and(|k| k.len() == 65 && k[0] == 4)
        && crypto::decode_b64(auth).is_some_and(|a| a.len() == 16)
}

/// An Apple token's shape: hex of 64 to 200 characters, an even number of
/// them.
fn valid_apple_token(token: &str) -> bool {
    (64..=200).contains(&token.len())
        && token.len().is_multiple_of(2)
        && token.bytes().all(|b| b.is_ascii_hexdigit())
}

/// An FCM registration token's shape: 1 to 4096 of `[A-Za-z0-9_:-]`.
fn valid_fcm_token(token: &str) -> bool {
    (1..=4096).contains(&token.len())
        && token.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b':' | b'-'))
}

/// A relay pass's shape.
fn valid_pass(pass: &str) -> bool {
    (1..=relay::MAX_PASS_CHARS).contains(&pass.len()) && pass.bytes().all(|b| b.is_ascii_graphic())
}

/// `payload` sealed for the phone app, as the relay passes it on.
fn sealed(phone: &Phone, payload: &Payload) -> Result<Vec<u8>, String> {
    let text = fit(payload, relay::MAX_PLAIN_BYTES, relay::plain)?;
    let (Some(key), Some(auth)) =
        (crypto::decode_b64(&phone.p256dh), crypto::decode_b64(&phone.auth))
    else {
        return Err("the phone’s notification keys could not be read".into());
    };
    crypto::encrypt(&key, &auth, &text)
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
    /// Whether one did not get it for a reason worth trying again.
    pub later: bool,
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

    /// Whether a phone app, reachable or not, shows these by itself.
    pub(crate) async fn phone_shows(self: &Arc<Self>, reminders: &[HeldReminder]) -> bool {
        let Some(vault) = self.get().filter(|_| !reminders.is_empty()) else { return false };
        let stored = blocking(move || read(&vault)).await.ok().flatten();
        let now = self.now();
        stored.is_some_and(|s| {
            s.phones
                .iter()
                .any(|p| self.phones.paired(p.device.as_deref()) && p.holds("", reminders, now))
        })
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
        if !readable_keys(&p256dh, &auth) {
            return Err(CommandError::new(
                codes::INVALID,
                "That browser’s notification keys could not be read.",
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
                        pass: None,
                        voip_pass: None,
                        voip: None,
                        pass_refused: false,
                        preview: Preview::default(),
                        held: Vec::new(),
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

    /// Keep the phone app's address: Apple's for an iPhone, an FCM
    /// registration token for an Android phone. `device` is the paired
    /// device that asks, if it is one: one device has one app entry, so a
    /// new address from it replaces the old, and the same address again
    /// replaces its entry (keeping its id and when it was added) and starts
    /// its refusals over.
    pub async fn add_app_phone(
        self: &Arc<Self>,
        device: Option<String>,
        app: AppPhone,
    ) -> CommandResult<PushPhone> {
        let AppPhone { platform, token, topic, sandbox, label, preview, relay, voip } = app;
        let topic = topic.trim().to_string();
        if topic.is_empty()
            || topic.len() > 155
            || !topic.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        {
            return Err(CommandError::new(
                codes::INVALID,
                "That is not a name Apple or Android knows an app by.",
            ));
        }
        if let Some(keys) = &relay {
            let voip_pass = keys.voip_pass.as_deref().is_none_or(valid_pass);
            if !valid_pass(&keys.pass) || !voip_pass || !readable_keys(&keys.p256dh, &keys.auth) {
                return Err(CommandError::new(
                    codes::INVALID,
                    "That phone’s notification keys could not be read.",
                ));
            }
        }
        let (kind, token, sandbox, voip) = match platform {
            AppPlatform::Apple => {
                let token = token.trim().to_ascii_lowercase();
                if !valid_apple_token(&token) {
                    return Err(CommandError::new(
                        codes::INVALID,
                        "That is not a notification address Apple gave this phone.",
                    ));
                }
                let voip = voip.map(|v| v.trim().to_ascii_lowercase());
                if voip.as_deref().is_some_and(|v| !valid_apple_token(v)) {
                    return Err(CommandError::new(
                        codes::INVALID,
                        "That is not a call notification address Apple gave this phone.",
                    ));
                }
                (PhoneKind::Apple, token, sandbox, voip)
            }
            AppPlatform::Google => {
                let token = token.trim().to_string();
                if !valid_fcm_token(&token) {
                    return Err(CommandError::new(
                        codes::INVALID,
                        "That is not a notification address Google gave this phone.",
                    ));
                }
                if relay.is_none() {
                    return Err(CommandError::new(
                        codes::INVALID,
                        "An Android phone needs a pass for Jatayu’s notification service.",
                    ));
                }
                (PhoneKind::Google, token, false, None)
            }
        };
        let (pass, voip_pass, p256dh, auth) = match relay {
            Some(keys) => (
                Some(keys.pass),
                if kind == PhoneKind::Apple { keys.voip_pass } else { None },
                keys.p256dh,
                keys.auth,
            ),
            None => (None, None, String::new(), String::new()),
        };
        let vault = self.open_vault()?;
        let (service, now) = (self.clone(), self.now());
        blocking(move || {
            let _writing = service.phones.write.lock().unwrap_or_else(|e| e.into_inner());
            let mut stored = with_key(&vault)?;
            let label = label_of(&label);
            let same_device = |p: &Phone| device.is_some() && p.device == device;
            let at = stored
                .phones
                .iter()
                .position(|p| p.is_app() && (p.endpoint == token || same_device(p)));
            let phone = match at {
                Some(i) => {
                    let phone = &mut stored.phones[i];
                    phone.kind = kind;
                    phone.endpoint = token;
                    phone.topic = Some(topic);
                    phone.sandbox = sandbox;
                    phone.label = label;
                    phone.device = device.clone();
                    phone.failures = 0;
                    // The same refused pass again is still refused: the
                    // answer says so, and the app asks for another.
                    phone.pass_refused =
                        phone.pass_refused && phone.pass == pass && phone.voip_pass == voip_pass;
                    phone.pass = pass;
                    phone.voip_pass = voip_pass;
                    phone.voip = voip;
                    phone.p256dh = p256dh;
                    phone.auth = auth;
                    phone.preview = preview;
                    phone.clone()
                }
                None => {
                    check_room(&stored)?;
                    let phone = Phone {
                        id: uuid::Uuid::new_v4().simple().to_string(),
                        endpoint: token,
                        p256dh,
                        auth,
                        label,
                        added: now,
                        last_ok: None,
                        failures: 0,
                        kind,
                        topic: Some(topic),
                        sandbox,
                        device: device.clone(),
                        pass,
                        voip_pass,
                        voip,
                        pass_refused: false,
                        preview,
                        held: Vec::new(),
                    };
                    stored.phones.push(phone.clone());
                    phone
                }
            };
            // The same device's older entries, kept under another address.
            stored.phones.retain(|p| p.id == phone.id || !p.is_app() || !same_device(p));
            write(&vault, &stored)?;
            service.remember_stored(&vault, &stored);
            Ok(PushPhone::of(&phone, service.phones.reachable(&phone, stored.apple.is_some())))
        })
        .await
    }

    /// Choose how much of a notification a browser with the web app shows.
    /// The phone app's choice is made in the app, which keeps it and says it
    /// again with every registration.
    pub async fn set_push_preview(
        self: &Arc<Self>,
        id: String,
        preview: Preview,
    ) -> CommandResult<()> {
        let vault = self.open_vault()?;
        let service = self.clone();
        blocking(move || {
            let _writing = service.phones.write.lock().unwrap_or_else(|e| e.into_inner());
            let mut stored = read(&vault)?;
            let phone = stored.as_mut().and_then(|s| s.phones.iter_mut().find(|p| p.id == id));
            let Some(phone) = phone else {
                return Err(CommandError::new(codes::NOT_FOUND, "That phone is not listed."));
            };
            if phone.kind != PhoneKind::Web {
                return Err(CommandError::new(
                    codes::INVALID,
                    "That is chosen in the Jatayu app on the phone itself.",
                ));
            }
            phone.preview = preview;
            stored.map_or(Ok(()), |stored| write(&vault, &stored))
        })
        .await
    }

    /// Write down which reminders the phone app at `endpoint` has scheduled,
    /// in place of those it did before. Whether that phone is listed. For an
    /// iPhone they are those not to push; for an Android phone, pushed all the
    /// same, those to withdraw should they stop coming.
    pub async fn hold_phone_reminders(
        self: &Arc<Self>,
        endpoint: String,
        mut held: Vec<HeldReminder>,
    ) -> CommandResult<bool> {
        held.truncate(MAX_TOLD);
        held.retain(|h| h.key.len() <= MAX_HELD_KEY_BYTES);
        let vault = self.open_vault()?;
        let service = self.clone();
        blocking(move || {
            let _writing = service.phones.write.lock().unwrap_or_else(|e| e.into_inner());
            let Some(mut stored) = read(&vault)? else { return Ok(false) };
            let Some(phone) =
                stored.phones.iter_mut().find(|p| p.is_app() && p.endpoint == endpoint)
            else {
                return Ok(false);
            };
            if phone.held != held {
                phone.held = held;
                write(&vault, &stored)?;
            }
            Ok(true)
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
            && chosen.iter().any(|p| p.kind == PhoneKind::Google)
            && self.phones.relay().is_none()
        {
            return Err("The notification service is not set up yet.".into());
        }
        if only.is_some()
            && stored.apple.is_none()
            && chosen.iter().any(|p| p.kind == PhoneKind::Apple && !self.phones.relayed(p))
            && self.phones.relay().is_none()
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
                PhoneKind::Apple | PhoneKind::Google
                    if !self.phones.paired(phone.device.as_deref()) =>
                {
                    Some(Sent::Unpaired)
                }
                PhoneKind::Apple if phone.holds(&payload.tag, &payload.stands_for, now) => {
                    Some(Sent::Held)
                }
                PhoneKind::Apple if self.phones.relayed(&phone) => None,
                PhoneKind::Apple if stored.apple.is_some() => None,
                PhoneKind::Apple if phone.pass_refused => Some(Sent::NewPass),
                PhoneKind::Apple => Some(Sent::Skipped),
                PhoneKind::Google if self.phones.relayed(&phone) => None,
                PhoneKind::Google if phone.pass_refused => Some(Sent::NewPass),
                PhoneKind::Google => Some(Sent::Skipped),
                PhoneKind::Web => None,
            };
            match left_out {
                Some(sent) => results.push((phone, sent)),
                None => sending.push(phone),
            }
        }

        let web = sending.iter().any(|p| p.kind == PhoneKind::Web).then(|| vapid(&stored));
        let keyed = |p: &Phone| p.kind == PhoneKind::Apple && !self.phones.relayed(p);
        let apple = match &stored.apple {
            Some(key) if sending.iter().any(keyed) => {
                Some(self.phones.provider_token(key, now).map(|token| (key, token)))
            }
            _ => None,
        };
        let relay = self.phones.relay();
        let hosts = self.phones.apple.read().unwrap_or_else(|e| e.into_inner()).clone();
        let collapse = collapse_id(&payload.tag);
        let sent = futures::future::join_all(sending.iter().map(|phone| async {
            if phone.kind == PhoneKind::Web {
                let text = encode(&payload.shown(phone.preview, true));
                return match (&web, text) {
                    (Some(Ok(vapid)), Ok(text)) => {
                        send_one(vapid, phone, &text, ttl, urgency, topic, now).await
                    }
                    (Some(Err(why)), _) => Sent::Failed(why.clone()),
                    (_, Err(why)) => Sent::Failed(why),
                    (None, _) => Sent::Skipped,
                };
            }
            if let (Some(relay), Some(pass), true) = (&relay, &phone.pass, phone.relayed()) {
                // A call to an iPhone with a relay pass for its VoIP token
                // goes out as a VoIP push; the relay's platform is part of
                // the pass.
                let relay_pass =
                    if payload.kind == PayloadKind::Call && phone.kind == PhoneKind::Apple {
                        phone.voip_pass.as_deref().unwrap_or(pass.as_str())
                    } else {
                        pass.as_str()
                    };
                return match sealed(phone, &payload.shown(phone.preview, true)) {
                    // Boxed: a future this size in the middle of every
                    // command that can notify is more stack than a worker has.
                    Ok(sealed) => {
                        Box::pin(relay::send(relay, relay_pass, &sealed, &collapse, ttl, urgency))
                            .await
                    }
                    Err(why) => Sent::Failed(why),
                };
            }
            // An iPhone with a VoIP token and its owner's key rings directly
            // through Apple's VoIP service.
            if payload.kind == PayloadKind::Call
                && phone.kind == PhoneKind::Apple
                && phone.voip.is_some()
                && !self.phones.relayed(phone)
            {
                let shown = payload.shown(phone.preview, false);
                let body = fit(&shown, apns::MAX_BODY_BYTES, apns::voip_body);
                return match (&apple, body) {
                    (Some(Ok((key, token))), Ok(body)) => {
                        let push = apns::Push {
                            phones: &self.phones,
                            apple: &hosts,
                            key,
                            token: token.clone(),
                            body,
                            collapse: collapse.clone(),
                            ttl,
                            urgency,
                            now,
                        };
                        apns::send_voip(&push, phone).await
                    }
                    (Some(Err(why)), _) => Sent::Failed(why.clone()),
                    (_, Err(why)) => Sent::Failed(why),
                    (None, _) => Sent::Skipped,
                };
            }
            // Apple reads what goes this way.
            let shown = payload.shown(phone.preview, false);
            let body = fit(&shown, apns::MAX_BODY_BYTES, |p| apns::body(p, urgency));
            match (&apple, body) {
                (Some(Ok((key, token))), Ok(body)) => {
                    let push = apns::Push {
                        phones: &self.phones,
                        apple: &hosts,
                        key,
                        token: token.clone(),
                        body,
                        collapse: collapse.clone(),
                        ttl,
                        urgency,
                        now,
                    };
                    apns::send(&push, phone).await
                }
                (Some(Err(why)), _) => Sent::Failed(why.clone()),
                (_, Err(why)) => Sent::Failed(why),
                (None, _) => Sent::Skipped,
            }
        }))
        .await;
        results.extend(sending.into_iter().zip(sent));

        let mut pushed = Pushed::default();
        let mut reasons = Vec::new();
        let mut waiting = Vec::new();
        for (phone, sent) in &results {
            match sent {
                Sent::Ok | Sent::OkOther | Sent::Held => {
                    pushed.took += 1;
                    pushed.app_took |= phone.is_app();
                }
                Sent::Gone => {
                    reasons.push(format!("{} no longer takes notifications", phone.label))
                }
                Sent::Failed(why) | Sent::Unsent(why) => {
                    pushed.later |= matches!(sent, Sent::Unsent(_));
                    tracing::info!(phone = %phone.label, %why, "a push was not taken");
                    reasons.push(format!("{}: {why}", phone.label));
                }
                Sent::NewPass => reasons.push(format!(
                    "{} gets notifications again once Jatayu is opened there",
                    phone.label
                )),
                Sent::Unpaired => {}
                Sent::Skipped => match phone.kind {
                    PhoneKind::Apple => {
                        waiting.push(format!("{} is waiting for your Apple push key", phone.label));
                    }
                    PhoneKind::Google => {
                        waiting.push(format!(
                            "{} is waiting for the notification service",
                            phone.label
                        ));
                    }
                    PhoneKind::Web => {}
                },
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
                    Sent::NewPass => {
                        if let Some(p) = stored.phones.iter_mut().find(|p| &p.id == id) {
                            p.pass_refused = true;
                        }
                    }
                    Sent::Skipped | Sent::Held | Sent::Unsent(_) => {}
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
        // A withdrawal's caller reads `later`, which an error would lose.
        if pushed.took > 0 || reasons.is_empty() || payload.kind == PayloadKind::Withdraw {
            return Ok(pushed);
        }
        reasons.extend(waiting);
        Err(reasons.join("; "))
    }

    /// Tell each Android phone which of the reminders it has scheduled are no
    /// longer coming -- finished, moved or deleted here while its app was
    /// closed -- and forget them. Those a push could not be got to for now
    /// stay, for the next minute. Nothing while the vault is locked.
    pub(crate) async fn withdraw_phone_reminders(self: &Arc<Self>) {
        let Ok(vault) = self.open_vault() else { return };
        let service = self.clone();
        let found = blocking({
            let vault = vault.clone();
            move || no_longer_coming(&service, &vault)
        })
        .await;
        let found = match found {
            Ok(found) => found,
            Err(e) => {
                tracing::debug!(error = %e.message, "could not look for reminders to withdraw");
                return;
            }
        };
        let now = self.now();
        for (id, mut left) in found {
            let mut done = Vec::new();
            let mut batch = 0;
            while !left.is_empty() {
                // Its own tag each time: one waiting for the phone must not
                // replace another.
                let mut payload = withdrawal(format!("withdraw:{}:{batch}", now.as_nanosecond()));
                batch += 1;
                let taken = fill(&mut payload, &left);
                if taken == 0 {
                    // Too long for any push: it cannot be withdrawn.
                    done.push(left.remove(0));
                    continue;
                }
                left.drain(..taken);
                let latest = payload.stands_for.iter().map(|h| h.at.as_second()).max();
                // Worth delivering until the last of them would have rung.
                let ttl = latest.map_or(60, |at| (at - now.as_second()).max(60)) as u32;
                let sent =
                    Box::pin(self.push(&payload, ttl, Urgency::Quiet, None, Some(&id))).await;
                match sent {
                    Ok(pushed) if !pushed.later => done.append(&mut payload.stands_for),
                    Ok(_) => break,
                    Err(why) => {
                        tracing::debug!(%why, "reminders could not be withdrawn yet");
                        break;
                    }
                }
            }
            if done.is_empty() {
                continue;
            }
            let (service, vault) = (self.clone(), vault.clone());
            let saved = blocking(move || {
                let _writing = service.phones.write.lock().unwrap_or_else(|e| e.into_inner());
                let Some(mut stored) = read(&vault)? else { return Ok(()) };
                let Some(phone) = stored.phones.iter_mut().find(|p| p.id == id) else {
                    return Ok(());
                };
                phone.held.retain(|h| !done.contains(h));
                write(&vault, &stored)
            })
            .await;
            if let Err(e) = saved {
                tracing::debug!(error = %e.message, "withdrawn reminders could not be written down");
            }
        }
    }

    /// Send one phone (or all of them) a notification saying notifications
    /// work, from Settings.
    pub async fn test_push(self: &Arc<Self>, only: Option<String>) -> CommandResult<usize> {
        let payload = Payload {
            kind: PayloadKind::Test,
            title: "Notifications are on".into(),
            body: Some("This is how Jatayu will reach you on this device.".into()),
            tag: "test".into(),
            // Where the test is sent from.
            url: "/?settings=notices&part=devices".into(),
            call: None,
            token: None,
            conversation: None,
            notice: None,
            full: None,
            stands_for: Vec::new(),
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

/// Each paired Android phone, by its id, with the reminders it has scheduled
/// and still to come that are not coming any more.
fn no_longer_coming(
    service: &Service,
    vault: &Vault,
) -> CommandResult<Vec<(String, Vec<HeldReminder>)>> {
    let Some(stored) = read(vault)? else { return Ok(Vec::new()) };
    let now = service.now();
    let phones: Vec<&Phone> = stored
        .phones
        .iter()
        .filter(|p| p.kind == PhoneKind::Google && p.held.iter().any(|h| h.at > now))
        .filter(|p| service.phones.paired(p.device.as_deref()))
        .collect();
    if phones.is_empty() {
        return Ok(Vec::new());
    }
    // Everything allowed: what a phone may not hear it was never given.
    let may = crate::reminders::MayHear { tasks: true, calendars: true, health: true };
    let coming = crate::reminders::for_phone(service, vault, may)?;
    // A full list says nothing of what is past its end.
    let end = match coming.last() {
        Some(last) if coming.len() >= MAX_HELD => last.at.as_second(),
        _ => i64::MAX,
    };
    let gone = |held: &&HeldReminder| {
        let at = held.at.as_second();
        held.at > now
            && at < end
            && !coming.iter().any(|c| c.key == held.key && c.at.as_second() == at)
    };
    Ok(phones
        .into_iter()
        .map(|p| (p.id.clone(), p.held.iter().filter(gone).cloned().collect::<Vec<_>>()))
        .filter(|(_, gone)| !gone.is_empty())
        .collect())
}

/// A push withdrawing reminders, with none in it yet. No words: nobody is
/// shown it.
fn withdrawal(tag: String) -> Payload {
    Payload {
        kind: PayloadKind::Withdraw,
        title: String::new(),
        body: None,
        tag,
        url: "/".into(),
        call: None,
        token: None,
        conversation: None,
        notice: None,
        full: None,
        stands_for: Vec::new(),
    }
}

/// Put as many of `from`, in order, into `payload` as one sealed push takes.
/// How many went in.
fn fill(payload: &mut Payload, from: &[HeldReminder]) -> usize {
    for one in from {
        payload.stands_for.push(one.clone());
        if !relay::plain(payload).is_ok_and(|text| text.len() <= relay::MAX_PLAIN_BYTES) {
            payload.stands_for.pop();
            break;
        }
    }
    payload.stands_for.len()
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

    /// Push through this relay.
    pub(crate) fn set_relay(&self, url: String) {
        *self.phones.relay.write().unwrap_or_else(|e| e.into_inner()) = Some(url);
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
            full: None,
            stands_for: Vec::new(),
        };
        let bytes = encode(&payload).unwrap();
        assert!(bytes.len() <= MAX_PAYLOAD_BYTES);
        let back: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert!(back["body"].as_str().unwrap().ends_with('…'));
        assert_eq!(back["title"].as_str().unwrap().chars().count(), 120);
        assert_eq!(back["kind"], "notice");
    }

    #[test]
    fn a_long_title_is_cut_before_a_short_body_is_given_up() {
        let payload = Payload {
            kind: PayloadKind::Notice,
            title: "é".repeat(120),
            body: Some("Reminder.".into()),
            tag: "k".into(),
            url: "/".into(),
            call: None,
            token: None,
            conversation: None,
            notice: None,
            full: None,
            stands_for: Vec::new(),
        };
        let shortest = Payload { title: clip(&payload.title, 60), ..payload.clone() };
        let limit = serde_json::to_vec(&shortest).unwrap().len();
        let bytes =
            fit(&payload, limit, |p| serde_json::to_vec(p).map_err(|e| e.to_string())).unwrap();
        let back: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(back["body"], "Reminder.");
        assert_eq!(back["title"].as_str().unwrap().chars().count(), 60);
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
            full: None,
            stands_for: Vec::new(),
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
    pub(super) const TOPIC: &str = "app.example.jatayu";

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

    pub(super) fn app(token: &str) -> AppPhone {
        AppPhone {
            token: token.into(),
            topic: TOPIC.into(),
            label: "iPhone".into(),
            ..AppPhone::default()
        }
    }

    pub(super) async fn add_app(
        svc: &Arc<Service>,
        device: Option<&str>,
        token: &str,
    ) -> PushPhone {
        svc.add_app_phone(device.map(str::to_string), app(token)).await.unwrap()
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
            full: None,
            stands_for: Vec::new(),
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
            let e = svc.add_app_phone(None, app(bad)).await.expect_err(bad);
            assert_eq!(e.code, codes::INVALID);
        }
        for bad in ["", "has space", "a/b", &"a".repeat(156)] {
            let e = svc
                .add_app_phone(None, AppPhone { topic: bad.into(), ..app(TOKEN_A) })
                .await
                .expect_err(bad);
            assert_eq!(e.code, codes::INVALID);
        }
        let first = add_app(&svc, Some("dev-1"), &TOKEN_A.to_uppercase()).await;
        // Made lower-case, and a second time replaces it.
        let again = svc
            .add_app_phone(
                Some("dev-1".into()),
                AppPhone {
                    sandbox: true,
                    label: "My iPhone".into(),
                    ..app(&format!(" {TOKEN_A} "))
                },
            )
            .await
            .unwrap();
        assert_eq!((again.id.as_str(), again.added), (first.id.as_str(), first.added));
        assert_eq!(again.label, "My iPhone");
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
        assert_eq!(req.header("apns-collapse-id"), Some(collapse_id("notice-1")));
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
        svc.add_app_phone(None, AppPhone { topic: "com.example.app".into(), ..app(TOKEN_A) })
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

    // ---- through the relay ---------------------------------------------------

    /// A phone app with a pass, and what opens what is sealed for it.
    async fn relayed_app(
        svc: &Arc<Service>,
        pass: &str,
        preview: Preview,
    ) -> (PushPhone, crypto::tests::Receiver) {
        let receiver = crypto::tests::Receiver::new();
        let keys = RelayKeys {
            pass: pass.into(),
            voip_pass: None,
            p256dh: receiver.p256dh(),
            auth: receiver.auth(),
        };
        let phone =
            AppPhone { preview, topic: relay::APP.into(), relay: Some(keys), ..app(TOKEN_A) };
        (svc.add_app_phone(Some("dev-1".into()), phone).await.unwrap(), receiver)
    }

    fn private_mail() -> Payload {
        Payload {
            title: "Dr. Rao".into(),
            body: None,
            tag: "mail:secret-subject".into(),
            full: Some("Your results are in.".into()),
            ..note()
        }
    }

    fn sent_to_relay(seen: &Arc<Mutex<Vec<Seen>>>, at: usize) -> serde_json::Value {
        serde_json::from_str(&seen.lock().unwrap()[at].body).unwrap()
    }

    #[tokio::test]
    async fn the_relay_reaches_the_app_with_no_key_and_is_told_nothing() {
        let (_dir, svc) = test_service();
        let (url, seen) = fake_apple(vec![(200, r#"{"sent":true}"#)]).await;
        svc.set_relay(url);
        let (phone, receiver) = relayed_app(&svc, "pass-1", Preview::Full).await;
        assert!(phone.reachable && phone.relayed && !phone.new_pass);
        assert_eq!(counts(&svc), (1, 1));

        let sent = svc.push_to_phones(&private_mail(), 600, Urgency::High, None, None).await;
        assert_eq!(sent, Ok(1));
        let request = seen.lock().unwrap()[0].clone();
        assert_eq!(request.path, "/v1/push");
        assert_eq!(request.header("authorization").as_deref(), Some("Bearer pass-1"));
        for word in ["Rao", "results", "subject", "mail", TOKEN_A] {
            assert!(!request.body.contains(word), "{word} in {}", request.body);
        }
        let body = sent_to_relay(&seen, 0);
        assert_eq!(body["urgency"], "urgent");
        assert_eq!(body["ttl"], 600);
        assert_eq!(body["collapse"], collapse_id("mail:secret-subject"));
        let opened: serde_json::Value =
            serde_json::from_slice(&receiver.open(body["sealed"].as_str().unwrap())).unwrap();
        assert_eq!(
            opened,
            serde_json::json!({
                "kind": "notice", "title": "Dr. Rao", "body": "Your results are in.",
                "thread": "notice", "tag": "mail:secret-subject", "url": "/?notice=n1",
            })
        );
    }

    #[tokio::test]
    async fn a_phone_shows_as_much_as_its_person_chose() {
        for (preview, title, body) in [
            (Preview::Full, "Dr. Rao", serde_json::json!("Your results are in.")),
            (Preview::Careful, "Dr. Rao", serde_json::Value::Null),
            (Preview::Hidden, HIDDEN_TITLE, serde_json::json!(HIDDEN_WORDS)),
        ] {
            let (_dir, svc) = test_service();
            let (url, seen) = fake_apple(vec![(200, "{}")]).await;
            svc.set_relay(url);
            let (_, receiver) = relayed_app(&svc, "pass-1", preview).await;
            svc.push_to_phones(&private_mail(), 600, Urgency::Normal, None, None).await.unwrap();
            let sealed = sent_to_relay(&seen, 0)["sealed"].as_str().unwrap().to_string();
            let opened: serde_json::Value =
                serde_json::from_slice(&receiver.open(&sealed)).unwrap();
            assert_eq!((opened["title"].as_str(), &opened["body"]), (Some(title), &body));
            assert_eq!(opened["url"], "/?notice=n1", "a tap still opens it");
        }
    }

    #[tokio::test]
    async fn what_apple_could_read_never_has_the_private_words_and_can_be_hidden() {
        for (preview, title) in [(Preview::Full, "Dr. Rao"), (Preview::Hidden, HIDDEN_TITLE)] {
            let (_dir, svc) = test_service();
            let (host, seen) = fake_apple(vec![(200, "{}")]).await;
            svc.set_apple_hosts(host.clone(), host);
            save_key(&svc).await;
            svc.add_app_phone(None, AppPhone { preview, ..app(TOKEN_A) }).await.unwrap();
            svc.push_to_phones(&private_mail(), 600, Urgency::Normal, None, None).await.unwrap();
            let sent = seen.lock().unwrap()[0].body.clone();
            assert!(!sent.contains("results"), "{sent}");
            let sent: serde_json::Value = serde_json::from_str(&sent).unwrap();
            assert_eq!(sent["aps"]["alert"]["title"], title);
        }
    }

    #[tokio::test]
    async fn a_refused_pass_is_not_used_again_until_the_app_brings_another() {
        let (_dir, svc) = test_service();
        let (url, seen) = fake_apple(vec![(401, r#"{"error":"bad_pass"}"#), (200, "{}")]).await;
        svc.set_relay(url);
        relayed_app(&svc, "old", Preview::Careful).await;
        assert!(push_app(&svc).await.unwrap_err().contains("opened there"));
        assert_eq!(counts(&svc), (0, 0), "not reachable meanwhile");
        assert!(push_app(&svc).await.is_err());
        assert_eq!(seen.lock().unwrap().len(), 1, "not asked with it again");
        let (phone, _) = relayed_app(&svc, "old", Preview::Careful).await;
        assert!(phone.new_pass && !phone.reachable, "the app is told to get another");
        let (phone, _) = relayed_app(&svc, "new", Preview::Careful).await;
        assert!(!phone.new_pass && phone.reachable);
        assert_eq!(push_app(&svc).await, Ok(1));
    }

    #[tokio::test]
    async fn a_relay_away_for_a_moment_is_asked_again_and_not_held_against_the_phone() {
        let (_dir, svc) = test_service();
        let down = r#"{"error":"platform_down"}"#;
        let (url, seen) = fake_apple(vec![(503, down), (200, "{}"), (503, down)]).await;
        svc.set_relay(url);
        relayed_app(&svc, "p", Preview::Careful).await;
        assert_eq!(push_app(&svc).await, Ok(1));
        for _ in 0..4 {
            assert!(push_app(&svc).await.is_err());
        }
        assert_eq!(seen.lock().unwrap().len(), 10);
        assert_eq!(counts(&svc), (1, 1), "nothing is wrong with the phone");
    }

    #[tokio::test]
    async fn an_app_the_relay_says_is_gone_is_forgotten() {
        let (_dir, svc) = test_service();
        let (url, _) = fake_apple(vec![(410, r#"{"error":"gone"}"#)]).await;
        svc.set_relay(url);
        relayed_app(&svc, "p", Preview::Careful).await;
        assert!(push_app(&svc).await.is_err());
        assert!(stored(&svc).await.phones.is_empty());
    }

    #[tokio::test]
    async fn a_pass_comes_with_keys_to_seal_for() {
        let (_dir, svc) = test_service();
        let (p256dh, auth) = web_keys();
        for (pass, p256dh, auth) in [
            ("", p256dh.as_str(), auth.as_str()),
            ("a b", &p256dh, &auth),
            ("ok", "short", &auth),
            ("ok", &p256dh, "short"),
        ] {
            let relay = RelayKeys {
                pass: pass.into(),
                voip_pass: None,
                p256dh: p256dh.into(),
                auth: auth.into(),
            };
            let phone = AppPhone { relay: Some(relay), ..app(TOKEN_A) };
            assert_eq!(svc.add_app_phone(None, phone).await.unwrap_err().code, codes::INVALID);
        }
    }

    #[tokio::test]
    async fn a_reminder_the_phone_shows_by_itself_is_not_pushed_to_it() {
        let (_dir, svc) = test_service();
        let (url, seen) = fake_apple(vec![(200, "{}"), (200, "{}")]).await;
        svc.set_relay(url);
        relayed_app(&svc, "pass-1", Preview::Full).await;
        let now = svc.now();
        let reminder = |key: &str, moment: Option<Timestamp>| Payload {
            tag: key.into(),
            stands_for: moment.map(|at| HeldReminder { key: key.into(), at }).into_iter().collect(),
            ..note()
        };
        let held = vec![HeldReminder { key: "reminder:t1".into(), at: now }];
        assert!(svc.hold_phone_reminders(TOKEN_A.into(), held.clone()).await.unwrap());
        assert!(!svc.hold_phone_reminders("nobody".into(), held).await.unwrap());

        let push = async |payload: Payload| {
            svc.push_to_phones(&payload, 60, Urgency::Normal, None, None).await
        };
        assert_eq!(push(reminder("reminder:t1", Some(now))).await, Ok(1), "it counts as told");
        assert_eq!(push(reminder("reminder:t1", None)).await, Ok(1));
        assert!(seen.lock().unwrap().is_empty());
        let moved = now + jiff::SignedDuration::from_mins(5);
        assert_eq!(push(reminder("reminder:t1", Some(moved))).await, Ok(1));
        assert_eq!(push(reminder("reminder:t2", None)).await, Ok(1));
        assert_eq!(seen.lock().unwrap().len(), 2, "another time, and another task, are sent");
    }

    #[tokio::test]
    async fn an_android_phone_is_told_once_of_reminders_no_longer_coming() {
        let (_dir, svc) = test_service();
        let (url, seen) = fake_apple(vec![(200, "{}")]).await;
        svc.set_relay(url);
        let vault = svc.open_vault().unwrap();
        let mut settings = vault.agent_settings().unwrap();
        settings.reminders.yours = jatayu_core::ReminderTo::Both;
        vault.save_agent_settings(&settings).unwrap();
        let now = Timestamp::from_second(svc.now().as_second()).unwrap();
        let soon = now + jiff::SignedDuration::from_hours(2);
        let task = |title: &str| {
            let mut task = jatayu_core::Task::new(title);
            task.created_at = now - jiff::SignedDuration::from_hours(1);
            task.remind_at = Some(soon);
            vault.save_task(&task).unwrap();
            task
        };
        let (mut finished, mut moved, kept) = (task("Done"), task("Moved"), task("Kept"));
        let held: Vec<_> = [&finished, &moved, &kept]
            .map(|t| HeldReminder { key: format!("reminder:{}", t.id), at: soon })
            .into();

        let receiver = crypto::tests::Receiver::new();
        let keys = RelayKeys {
            pass: "pass-1".into(),
            voip_pass: None,
            p256dh: receiver.p256dh(),
            auth: receiver.auth(),
        };
        let pixel = AppPhone {
            platform: AppPlatform::Google,
            token: "fcm-token".into(),
            topic: relay::APP.into(),
            label: "Pixel".into(),
            preview: Preview::Hidden,
            relay: Some(keys),
            ..AppPhone::default()
        };
        svc.add_app_phone(None, pixel).await.unwrap();
        assert!(svc.hold_phone_reminders("fcm-token".into(), held.clone()).await.unwrap());
        assert!(!svc.phone_shows(&held[..1]).await, "it is still pushed everything");
        add_app(&svc, None, TOKEN_A).await;
        svc.hold_phone_reminders(TOKEN_A.into(), held.clone()).await.unwrap();

        svc.withdraw_phone_reminders().await;
        assert!(seen.lock().unwrap().is_empty(), "all still coming");

        finished.status = jatayu_core::TaskStatus::Done;
        vault.save_task(&finished).unwrap();
        moved.remind_at = Some(soon + jiff::SignedDuration::from_hours(1));
        vault.save_task(&moved).unwrap();
        svc.withdraw_phone_reminders().await;
        svc.withdraw_phone_reminders().await;
        assert_eq!(seen.lock().unwrap().len(), 1, "once, and nothing to the iPhone");
        let body = sent_to_relay(&seen, 0);
        assert_eq!(body["urgency"], "quiet");
        let opened: serde_json::Value =
            serde_json::from_slice(&receiver.open(body["sealed"].as_str().unwrap())).unwrap();
        assert_eq!(opened["kind"], "withdraw");
        assert_eq!(opened["title"], "", "nothing to show, whatever the phone hides");
        let of = |one: &HeldReminder| serde_json::json!({ "key": one.key, "at": soon.as_second() });
        assert_eq!(opened["withdraw"], serde_json::json!([of(&held[0]), of(&held[1])]));
        let phones = stored(&svc).await.phones;
        let held_by = |kind: PhoneKind| &phones.iter().find(|p| p.kind == kind).unwrap().held;
        assert_eq!(held_by(PhoneKind::Google), &held[2..]);
        assert_eq!(held_by(PhoneKind::Apple), &held);
    }

    #[test]
    fn one_reminders_push_says_its_moment() {
        let at = Timestamp::from_second(1_800_000_000).unwrap();
        let of = |key: &str| HeldReminder { key: key.into(), at };
        let sent = |stands_for| {
            serde_json::to_value(Payload { stands_for, ..note() }).unwrap()["at"].clone()
        };
        assert_eq!(sent(vec![of("reminder:t1")]), serde_json::json!(1_800_000_000));
        assert_eq!(sent(Vec::new()), serde_json::Value::Null);
        assert_eq!(sent(vec![of("a"), of("b")]), serde_json::Value::Null);
    }

    #[test]
    fn a_held_reminder_stands_for_its_own_moment_alone() {
        let at = Timestamp::from_second(1_800_000_000).unwrap();
        let held = HeldReminder { key: "event-soon:c:u".into(), at };
        let later = |s: i64| Timestamp::from_second(at.as_second() + s).unwrap();
        assert!(held.just_shown("event-soon:c:u", later(59)));
        assert!(!held.just_shown("event-soon:c:u", later(-60)));
        assert!(!held.just_shown("event-soon:c:u", later(24 * 60 * 60)), "tomorrow's is another");
        assert!(!held.just_shown("event-soon:c:other", at));
    }

    #[tokio::test]
    async fn several_events_in_one_notice_are_held_when_the_phone_shows_every_one() {
        let (_dir, svc) = test_service();
        let (url, seen) = fake_apple(vec![(200, "{}")]).await;
        svc.set_relay(url);
        relayed_app(&svc, "pass-1", Preview::Full).await;
        // The computer woke ten minutes late: the moment says it is the same.
        let at = svc.now() - jiff::SignedDuration::from_mins(10);
        let of = |key: &str| HeldReminder { key: key.into(), at };
        let held = vec![of("event-soon:c:a"), of("event-soon:c:b")];
        svc.hold_phone_reminders(TOKEN_A.into(), held.clone()).await.unwrap();
        assert!(svc.phone_shows(&held).await);
        let several =
            |stands_for| Payload { tag: "event-soon:several".into(), stands_for, ..note() };
        let push = async |payload: Payload| {
            svc.push_to_phones(&payload, 60, Urgency::Normal, None, None).await
        };
        assert_eq!(push(several(held.clone())).await, Ok(1));
        assert!(seen.lock().unwrap().is_empty());
        let more = [held, vec![of("event-soon:c:new")]].concat();
        assert!(!svc.phone_shows(&more).await);
        assert_eq!(push(several(more)).await, Ok(1));
        assert_eq!(seen.lock().unwrap().len(), 1, "one of them is news to the phone");
    }

    #[tokio::test]
    async fn an_app_built_under_another_id_is_reached_with_its_own_key() {
        let (_dir, svc) = test_service();
        let (relay, at_relay) = fake_apple(vec![(200, "{}")]).await;
        let (host, at_apple) = fake_apple(vec![(200, "")]).await;
        svc.set_relay(relay);
        svc.set_apple_hosts(host.clone(), host);
        let (p256dh, auth) = web_keys();
        let keys = RelayKeys { pass: "p".into(), voip_pass: None, p256dh, auth };
        let theirs = AppPhone { relay: Some(keys), ..app(TOKEN_A) };
        let phone = svc.add_app_phone(None, theirs).await.unwrap();
        assert!(!phone.reachable && !phone.relayed, "the relay pushes to the project's app");
        save_key(&svc).await;
        assert_eq!(push_app(&svc).await, Ok(1));
        assert!(at_relay.lock().unwrap().is_empty());
        assert_eq!(at_apple.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_browsers_preview_is_chosen_here_and_the_apps_in_the_app() {
        let (_dir, svc) = test_service();
        let (p256dh, auth) = web_keys();
        let web = svc
            .add_phone("https://web.push.apple.com/Q1".into(), p256dh, auth, "Safari".into())
            .await
            .unwrap();
        assert_eq!(web.preview, Preview::Careful, "as it always was");
        svc.set_push_preview(web.id, Preview::Hidden).await.unwrap();
        assert_eq!(svc.list_phones(None).await.unwrap().0[0].preview, Preview::Hidden);
        let phone = add_app(&svc, None, TOKEN_A).await;
        assert!(svc.set_push_preview(phone.id, Preview::Full).await.is_err());
        assert!(svc.set_push_preview("nobody".into(), Preview::Full).await.is_err());
    }

    #[tokio::test]
    async fn an_android_phone_needs_a_pass_and_a_google_token() {
        let (_dir, svc) = test_service();
        let receiver = crypto::tests::Receiver::new();
        let (p256dh, auth) = (receiver.p256dh(), receiver.auth());
        let keys = || RelayKeys {
            pass: "pass-1".into(),
            voip_pass: None,
            p256dh: p256dh.clone(),
            auth: auth.clone(),
        };
        let google = |token: &str, relay: Option<RelayKeys>| AppPhone {
            platform: AppPlatform::Google,
            token: token.into(),
            topic: "app.jatayu.Jatayu".into(),
            sandbox: true,
            label: "Pixel".into(),
            relay,
            ..AppPhone::default()
        };
        for bad in ["", "has space", "bad/slash", &"a".repeat(4097)] {
            let e = svc.add_app_phone(None, google(bad, Some(keys()))).await.expect_err(bad);
            assert_eq!(e.code, codes::INVALID);
        }
        let e = svc.add_app_phone(None, google("fcm-token", None)).await.unwrap_err();
        assert_eq!(e.code, codes::INVALID);
        assert!(e.message.contains("pass"), "{}", e.message);

        let (url, seen) = fake_apple(vec![(200, "{}")]).await;
        svc.set_relay(url);
        let token = "fcm_token:abc-123_X";
        let phone = svc.add_app_phone(None, google(token, Some(keys()))).await.unwrap();
        assert_eq!(phone.kind, PhoneKind::Google);
        assert_eq!(serde_json::to_string(&phone.kind).unwrap(), "\"android\"");
        assert!(phone.reachable && phone.relayed);
        assert_eq!(counts(&svc), (1, 1));
        let kept = stored(&svc).await.phones;
        assert_eq!(kept[0].endpoint, token);
        assert_eq!(kept[0].topic.as_deref(), Some("app.jatayu.Jatayu"));
        assert!(!kept[0].sandbox);

        assert_eq!(push_app(&svc).await, Ok(1));
        let request = seen.lock().unwrap()[0].clone();
        assert_eq!(request.path, "/v1/push");
        assert_eq!(request.header("authorization").as_deref(), Some("Bearer pass-1"));
        let body = sent_to_relay(&seen, 0);
        let opened: serde_json::Value =
            serde_json::from_slice(&receiver.open(body["sealed"].as_str().unwrap())).unwrap();
        assert_eq!(opened["kind"], "notice");
    }

    #[tokio::test]
    async fn a_voip_token_must_be_hex() {
        let (_dir, svc) = test_service();
        for bad in ["".to_string(), "abc".to_string(), "z".repeat(64)] {
            let e = svc
                .add_app_phone(None, AppPhone { voip: Some(bad.clone()), ..app(TOKEN_A) })
                .await
                .expect_err(&bad);
            assert_eq!(e.code, codes::INVALID);
        }
        svc.add_app_phone(None, AppPhone { voip: Some(TOKEN_A.to_uppercase()), ..app(TOKEN_A) })
            .await
            .unwrap();
        assert_eq!(stored(&svc).await.phones[0].voip.as_deref(), Some(TOKEN_A));
    }
}
